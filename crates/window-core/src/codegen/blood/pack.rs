//! `pack.blood`: the pack's fonts and sprites, and the enum of everything players can do in its windows.

use std::collections::BTreeMap;

use crate::authoring::art::is_inline;
use crate::manifest::{FontMetricsEntry, HoverGlyphsEntry, Manifest, SpriteEntry};

use super::{BloodWriter, pascal, string};

/// Characters in a row that a font draws equally: the first, the last, and `(advance, ink width, cell)`.
type Span = (u32, u32, (u32, u32, u32));

pub(super) fn generate(manifest: &Manifest, namespace: &str) -> String {
    let mut w = BloodWriter::file(namespace);
    let tables = Tables::new(manifest);
    for (index, spans) in tables.spans.iter().enumerate() {
        w.blank();
        w.open(format_args!("priv const FONT_{index}: [window.Span; {}] = [", spans.len()));
        for (from, to, (advance, width, cell)) in spans {
            let cell = if *cell == 0 { String::new() } else { format!(", cell: {cell}") };
            w.line(format_args!("window.Span {{ from: {from}, to: {to}, advance: {advance}, width: {width}{cell} }},"));
        }
        w.close("]");
    }
    let mut spacers: Vec<(i32, u32)> = manifest.spacers.iter().map(|(c, advance)| (*advance, *c)).collect();
    spacers.sort_by_key(|(advance, _)| std::cmp::Reverse(advance.abs()));
    let spacers: Vec<String> = spacers.iter().map(|(advance, c)| format!("({advance}, {c:#x})")).collect();
    w.blank();
    w.line(format_args!("priv const SPACERS: [(i32, u32); {}] = [{}]", spacers.len(), spacers.join(", ")));

    let hover = manifest.hover_fonts.as_ref();
    let default_hover = format!("{}:hover/default", manifest.namespace);
    let string_fn = |w: &mut BloodWriter, name: &str, value: &str| {
        w.line(format_args!("fn {name}(_p: Pack) -> str {{ {} }}", string(value)));
    };
    w.blank();
    w.doc("What the runtime has to know about the resource pack.");
    w.line("@derive(Copy)");
    w.line("pub struct Pack {}");
    w.blank();
    w.open("impl window.Pack for Pack {");
    string_fn(&mut w, "font", &manifest.font);
    w.line("fn space(_p: Pack, by: i32) -> str { window.space(SPACERS[..], by) }");
    string_fn(&mut w, "hitbox", &format!("{}:gui/hitbox", manifest.namespace));
    tables.lookups(&mut w);
    string_fn(&mut w, "hover_style", &format!("{}:hover", manifest.namespace));
    match hover {
        Some(hover) => {
            let own: Vec<String> = hover.fonts.keys().map(|font| string(font)).collect();
            w.open("fn hover_font(_p: Pack, font: str) -> str {");
            w.line(format_args!(
                "match font {{ {} => font.clone(), _ => {} }}",
                own.join(" | "),
                string(&default_hover)
            ));
            w.close("}");
        }
        None => w.line("fn hover_font(_p: Pack, font: str) -> str { font.clone() }"),
    }
    string_fn(&mut w, "hover_box", hover.map_or("", |hover| &hover.box_font));
    let [left, right] = hover.map_or([0, 0], |hover| hover.box_edges);
    w.line(format_args!("fn hover_edges(_p: Pack) -> (i32, i32) {{ ({left}, {right}) }}"));
    w.line(format_args!("fn hover_tinted(_p: Pack) -> bool {{ {} }}", hover.is_some_and(|hover| hover.box_tinted)));
    w.close("}");

    let sprites: Vec<_> = manifest.sprites.iter().filter(|(name, _)| !is_inline(name)).collect();
    if !sprites.is_empty() {
        w.blank();
        w.doc("The sprites of the pack.");
        w.line("@derive(Copy, Eq)");
        w.open("pub enum Sprite {");
        for (name, _) in &sprites {
            w.line(pascal(name));
        }
        w.close("}");
        w.blank();
        w.open("fn Sprite.glyph(s: Sprite) -> window.Sprite {");
        w.open("match s {");
        for (name, sprite) in &sprites {
            w.line(format_args!(".{} => {},", pascal(name), glyph(sprite)));
        }
        w.close("}");
        w.close("}");
    }

    if !manifest.windows.is_empty() {
        w.blank();
        w.doc("Everything players can do in the windows of the pack.");
        w.line("@derive(Eq)");
        w.open("pub enum Act {");
        for name in manifest.windows.keys() {
            w.line(format_args!("{0}({0}Act)", pascal(name)));
        }
        w.close("}");
        w.blank();
        w.open("impl window.Act for Act {");
        w.open("fn read(window: str, action: str, at: u32, text: str) -> Option<Act> {");
        w.open("match window {");
        for name in manifest.windows.keys() {
            let ty = pascal(name);
            w.line(format_args!("{} => .Some(.{ty}({ty}Act.read(action, at, text)?)),", string(name)));
        }
        w.line("_ => .None,");
        w.close("}");
        w.close("}");
        w.close("}");
    }
    w.finish()
}

/// `sprite` as the runtime's `window.Sprite`.
pub(super) fn glyph(sprite: &SpriteEntry) -> String {
    format!(
        "window.Sprite {{ glyph: {}, ink: {}, width: {}, advance: {} }}",
        string(&sprite.glyph),
        sprite.x_offset,
        sprite.glyph_width,
        sprite.advance
    )
}

/// The metrics of every font; fonts that measure alike share a table.
struct Tables {
    spans: Vec<Vec<Span>>,
    /// The table of each font other than the default's, which is table 0.
    fonts: BTreeMap<String, usize>,
    /// Hover fonts fall back to this table for characters they lack.
    hover: Option<usize>,
    /// The tables that fall back to it.
    falling_back: Vec<usize>,
}

impl Tables {
    fn new(manifest: &Manifest) -> Self {
        let mut tables = Self { spans: Vec::new(), fonts: BTreeMap::new(), hover: None, falling_back: Vec::new() };
        let legacy = FontMetricsEntry {
            advances: manifest.text_advances.clone(),
            glyph_widths: manifest.text_glyph_widths.clone(),
            bold_advance: crate::vanilla::BOLD_ADVANCE,
        };
        const VANILLA: &str = "minecraft:default";
        let default_hover = format!("{}:hover/default", manifest.namespace);
        let hovers = manifest.hover_fonts.as_ref().map(|hover| &hover.fonts);
        // With hovers, their default font lists more of vanilla's characters than the metrics do.
        match hovers.and_then(|fonts| fonts.get(&default_hover)) {
            Some(groups) => {
                let mut spans = hover_spans(groups);
                spans.retain(|(from, to, _)| !(*from..=*to).contains(&0x20) && !(*from..=*to).contains(&0x200c));
                spans.extend([(0x20, 0x20, (4, 0, 0)), (0x200c, 0x200c, (0, 0, 0))]);
                spans.sort_unstable();
                tables.spans.push(spans);
                tables.hover = Some(0);
            }
            None => tables.spans.push(spans(manifest.font_metrics.get(VANILLA).unwrap_or(&legacy))),
        }
        for (font, metrics) in &manifest.font_metrics {
            if font != VANILLA {
                let table = tables.table(spans(metrics));
                tables.fonts.insert(font.clone(), table);
            }
        }
        for (font, groups) in hovers.into_iter().flatten() {
            if *font != default_hover {
                // Not shared with other fonts, since only these fall back.
                tables.spans.push(hover_spans(groups));
                tables.falling_back.push(tables.spans.len() - 1);
                tables.fonts.insert(font.clone(), tables.spans.len() - 1);
            }
        }
        if let Some(hover) = &manifest.hover_fonts {
            let glyphs = hover.box_advances.iter().map(|(c, advance)| (*c as u32, (*advance, *advance, 0)));
            let table = tables.table(merge(glyphs));
            tables.fonts.insert(hover.box_font.clone(), table);
        }
        tables
    }

    fn table(&mut self, spans: Vec<Span>) -> usize {
        self.spans.iter().position(|known| *known == spans).unwrap_or_else(|| {
            self.spans.push(spans);
            self.spans.len() - 1
        })
    }

    fn lookups(&self, w: &mut BloodWriter) {
        w.open("fn table(_p: Pack, font: str) -> u32 {");
        let mut fonts: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for (font, table) in self.fonts.iter().filter(|(_, table)| **table != 0) {
            fonts.entry(*table).or_default().push(string(font));
        }
        if fonts.is_empty() {
            w.line("0");
        } else {
            w.open("match font {");
            for (table, fonts) in &fonts {
                w.line(format_args!("{} => {table},", fonts.join(" | ")));
            }
            w.line("_ => 0,");
            w.close("}");
        }
        w.close("}");
        w.open("fn glyph(_p: Pack, table: u32, c: u32) -> Option<window.Span> {");
        w.open("match table {");
        for table in 1..self.spans.len() {
            match self.hover.filter(|_| self.falling_back.contains(&table)) {
                Some(hover) => w.line(format_args!(
                    "{table} => match window.find(FONT_{table}[..], c) {{ .Some(s) => .Some(s), .None => window.find(FONT_{hover}[..], c) }},"
                )),
                None => w.line(format_args!("{table} => window.find(FONT_{table}[..], c),")),
            }
        }
        w.line("_ => window.find(FONT_0[..], c),");
        w.close("}");
        w.close("}");
    }
}

fn spans(metrics: &FontMetricsEntry) -> Vec<Span> {
    merge(metrics.advances.iter().map(|(c, advance)| {
        let inferred = if *c == ' ' { 0 } else { advance.saturating_sub(1) };
        (*c as u32, (*advance, metrics.glyph_widths.get(c).copied().unwrap_or(inferred), 0))
    }))
}

/// Characters listed one by one win over ranges, and earlier ranges over later ones.
fn hover_spans(groups: &[HoverGlyphsEntry]) -> Vec<Span> {
    let mut glyphs = BTreeMap::new();
    for group in groups {
        let glyph = (group.advance, group.advance.saturating_sub(1).max(1), group.cell);
        for range in &group.ranges {
            for c in range[0]..=range[1] {
                glyphs.entry(c).or_insert(glyph);
            }
        }
    }
    for group in groups {
        let glyph = (group.advance, group.advance.saturating_sub(1).max(1), group.cell);
        glyphs.extend(group.chars.chars().map(|c| (c as u32, glyph)));
    }
    merge(glyphs)
}

/// Joins neighbors of equal metrics. `glyphs` are in the order of their characters.
fn merge(glyphs: impl IntoIterator<Item = (u32, (u32, u32, u32))>) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    for (c, glyph) in glyphs {
        match out.last_mut() {
            Some((_, to, last)) if *to + 1 == c && *last == glyph => *to = c,
            _ => out.push((c, c, glyph)),
        }
    }
    out
}
