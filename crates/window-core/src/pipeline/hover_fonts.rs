//! The fonts of hovers: glyphs the runtime places one by one with spacers.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::manifest::{HoverFontsEntry, HoverGlyphsEntry};
use crate::size::Part;
use crate::text_font::{CELL_HEIGHT, TextFont};
use crate::{Error, Result, vanilla};

use super::fonts::to_json;
use super::{CompileContext, OutputFile};

/// The font of the tooltip box copy, whose spacers every other hover font has too.
pub(super) const BOX_FONT: &str = "hover/box";

/// The hover font drawing `minecraft:default`.
const DEFAULT_FONT: &str = "hover/default";

/// Spacers of `1 << i` px from here, for `i` below [`SPACER_BITS`].
const SPACER_FORWARD: u32 = 0xf800;
/// Spacers of `-(1 << i)` px from here.
const SPACER_BACK: u32 = 0xf820;
const SPACER_BITS: u32 = 24;
/// Spacers of `4095 * w` px from here, for `w` up to [`MAX_STEP`]. After a glyph that advances `w` px, one moves on to
/// where the shader draws the next glyph `w` px further right.
const SPACER_STEP: u32 = 0xf840;
const MAX_STEP: u32 = 32;

/// The size index of hover text has 4 bits.
const MAX_CELLS: usize = 16;

/// The id of the hover font drawing text font `font`, or vanilla glyphs.
pub(super) fn hover_font(namespace: &str, font: Option<&str>) -> String {
    format!("{namespace}:{}", hover_font_path(font))
}

fn hover_font_path(font: Option<&str>) -> String {
    font.map_or_else(|| DEFAULT_FONT.into(), |font| format!("hover/text/{font}"))
}

fn cell_size(font: &TextFont) -> (f32, f32) {
    let columns = font.chars.first().map_or(1, |row| row.chars().count()) as u32;
    ((font.texture.width / columns) as f32, CELL_HEIGHT as f32)
}

impl CompileContext<'_> {
    /// Emits the hover fonts and returns what the runtime needs to place their glyphs, with the glyph cell sizes the
    /// shader draws text with.
    pub(super) fn emit_hover_fonts(
        &mut self,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(HoverFontsEntry, Vec<(f32, f32)>)> {
        let namespace = self.namespace;
        let mut cells = vanilla::GLYPH_CELLS.to_vec();
        let default = vanilla::glyph_groups().into_iter().map(|group| HoverGlyphsEntry {
            cell: group.cell as u32,
            advance: group.advance,
            chars: group.chars,
            ranges: group.ranges.into_iter().map(|(first, last)| [first, last]).collect(),
        });
        let mut fonts = BTreeMap::from([(hover_font(namespace, None), default.collect::<Vec<_>>())]);
        let vanilla_font = json!({ "type": "reference", "id": "minecraft:default" });
        self.push_font(DEFAULT_FONT, vec![spacers(), vanilla_font.clone()])?;

        for name in std::mem::take(&mut self.hover_text_fonts) {
            let font = &self.text_fonts[name];
            let size = cell_size(font);
            let cell = cells.iter().position(|known| *known == size).unwrap_or_else(|| {
                cells.push(size);
                cells.len() - 1
            });
            let mut groups: BTreeMap<u32, String> = BTreeMap::new();
            for c in font.chars.iter().flat_map(|row| row.chars()).filter(|c| *c != '\0' && *c != ' ') {
                if (SPACER_FORWARD..=SPACER_STEP + MAX_STEP).contains(&u32::from(c)) {
                    return Err(Error::Validation(format!(
                        "font `{name}` draws text in a hover, whose spacers use U+{SPACER_FORWARD:04X} to U+{:04X}, but \
                         the font maps U+{:04X}; move that glyph to another character",
                        SPACER_STEP + MAX_STEP,
                        u32::from(c)
                    )));
                }
                groups.entry(font.advance(c).expect("a sheet character has an advance")).or_default().push(c);
            }
            let groups = groups.into_iter().map(|(advance, chars)| HoverGlyphsEntry {
                cell: cell as u32,
                advance,
                chars,
                ranges: Vec::new(),
            });
            let sheet = json!({
                "type": "bitmap",
                "file": format!("{namespace}:font/text/{name}.png"),
                "height": CELL_HEIGHT,
                "ascent": 7,
                "chars": font.chars,
            });
            fonts.insert(hover_font(namespace, Some(name)), groups.collect());
            self.push_font(&hover_font_path(Some(name)), vec![spacers(), sheet, vanilla_font.clone()])?;
        }
        if cells.len() > MAX_CELLS {
            return Err(Error::Validation(format!(
                "hover text uses fonts with {} different glyph sizes, and it supports {}; give the fonts equally wide \
                 cells",
                cells.len() - vanilla::GLYPH_CELLS.len(),
                MAX_CELLS - vanilla::GLYPH_CELLS.len()
            )));
        }

        let tooltip_box = self.emit_tooltip_box(files)?;
        let entry = HoverFontsEntry {
            box_font: format!("{namespace}:{BOX_FONT}"),
            box_edges: tooltip_box.edges,
            box_tinted: tooltip_box.tinted,
            box_advances: tooltip_box.advances,
            fonts,
        };
        Ok((entry, cells))
    }

    pub(super) fn push_font(&mut self, name: &str, providers: Vec<Value>) -> Result<()> {
        let document = to_json(&json!({ "providers": providers }))?;
        self.push(Part::Hover, OutputFile::text(format!("assets/{}/font/{name}.json", self.namespace), document));
        Ok(())
    }
}

pub(super) fn spacers() -> Value {
    let mut advances = Map::new();
    let mut add = |codepoint: u32, advance: i64| {
        let spacer = char::from_u32(codepoint).expect("a private-use character");
        advances.insert(spacer.to_string(), json!(advance));
    };
    for i in 0..SPACER_BITS {
        add(SPACER_FORWARD + i, 1 << i);
        add(SPACER_BACK + i, -(1 << i));
    }
    for width in 1..=MAX_STEP {
        add(SPACER_STEP + width, 4095 * i64::from(width));
    }
    json!({ "type": "space", "advances": advances })
}
