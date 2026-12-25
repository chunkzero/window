//! The fonts of hovers: glyphs the runtime places one by one with spacers, and the copy of the vanilla tooltip box that
//! covers a hover under its tooltip.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::compose::Texture;
use crate::manifest::{HoverFontsEntry, HoverGlyphsEntry};
use crate::size::Part;
use crate::text_font::{CELL_HEIGHT, TextFont};
use crate::{Error, Result, vanilla};

use super::fonts::to_json;
use super::{CompileContext, OutputFile};

/// The font of the tooltip box copy, whose spacers every other hover font has too.
const BOX_FONT: &str = "hover/box";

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

/// The first glyph of the tooltip box font.
const BOX_GLYPHS: u32 = 0xe000;
/// Each row of box glyphs holds the left edge, the right edge, and middles of 1 to 64 px.
const BOX_COLUMNS: u32 = 9;
const BOX_CELL_WIDTH: u32 = 64;
const BOX_EDGE: u32 = 4;
/// Vanilla's tooltip background and, in white to be tinted, its 1px frame.
const BOX_BACKGROUND: [u8; 4] = [16, 0, 16, 240];
const BOX_FRAME: [u8; 4] = [255, 255, 255, 80];

/// The part of the tooltip box around one of its lines.
struct BoxLine {
    name: &'static str,
    height: u32,
    ascent: i32,
    top: bool,
    bottom: bool,
}

/// By place in the tooltip: its only line, its first, one between, and its last. The title is followed by 2 px of
/// space, and the box extends 4 px past the text.
const BOX_LINES: [BoxLine; 4] = [
    BoxLine { name: "single", height: 16, ascent: 11, top: true, bottom: true },
    BoxLine { name: "first", height: 16, ascent: 11, top: true, bottom: false },
    BoxLine { name: "middle", height: 10, ascent: 7, top: false, bottom: false },
    BoxLine { name: "last", height: 12, ascent: 7, top: false, bottom: true },
];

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
    pub(super) fn emit_hover_fonts(&mut self) -> Result<(HoverFontsEntry, Vec<(f32, f32)>)> {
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

        let box_advances = self.emit_tooltip_box()?;
        Ok((HoverFontsEntry { box_font: format!("{namespace}:{BOX_FONT}"), box_advances, fonts }, cells))
    }

    /// Emits the font drawing vanilla's tooltip box one line at a time, and returns the advance of each of its glyphs
    /// that draws anything. Glyph `(line * 2 + layer) * BOX_COLUMNS + column` is the background or frame around a
    /// [`BOX_LINES`] line.
    fn emit_tooltip_box(&mut self) -> Result<BTreeMap<char, u32>> {
        let mut advances = BTreeMap::new();
        let mut providers = vec![spacers()];
        for (index, line) in (0..).zip(&BOX_LINES) {
            let mut sheet = Texture::transparent(BOX_COLUMNS * BOX_CELL_WIDTH, 2 * line.height);
            let mut chars = Vec::new();
            for layer in 0..2 {
                let mut row = String::new();
                for column in 0..BOX_COLUMNS {
                    let glyph = char::from_u32(BOX_GLYPHS + (index * 2 + layer) * BOX_COLUMNS + column)
                        .expect("a private-use character");
                    let width = if column < 2 { BOX_EDGE } else { 1 << (column - 2) };
                    let mut ink = 0;
                    for (x, y) in (0..line.height).flat_map(|y| (0..width).map(move |x| (x, y))) {
                        // Distance from the outer edge of the box, or none in a middle.
                        let from_side = match column {
                            0 => Some(x),
                            1 => Some(BOX_EDGE - 1 - x),
                            _ => None,
                        };
                        if let Some(pixel) = line.pixel(layer == 1, from_side, y) {
                            sheet.blend(column * BOX_CELL_WIDTH + x, layer * line.height + y, pixel);
                            ink = ink.max(x + 1);
                        }
                    }
                    if ink > 0 {
                        advances.insert(glyph, ink + 1);
                    }
                    row.push(glyph);
                }
                chars.push(row);
            }
            let file = format!("{BOX_FONT}_{}", line.name);
            providers.push(json!({
                "type": "bitmap",
                "file": format!("{}:font/{file}.png", self.namespace),
                "height": line.height,
                "ascent": line.ascent,
                "chars": chars,
            }));
            let path = format!("assets/{}/textures/font/{file}.png", self.namespace);
            self.push(Part::Hover, OutputFile::binary(path, sheet.encode_png()?));
        }
        self.push_font(BOX_FONT, providers)?;
        Ok(advances)
    }

    fn push_font(&mut self, name: &str, providers: Vec<Value>) -> Result<()> {
        let document = to_json(&json!({ "providers": providers }))?;
        self.push(Part::Hover, OutputFile::text(format!("assets/{}/font/{name}.json", self.namespace), document));
        Ok(())
    }
}

impl BoxLine {
    /// The background or `frame` pixel `from_side` px from the side of the box, in row `y` of this line.
    fn pixel(&self, frame: bool, from_side: Option<u32>, y: u32) -> Option<[u8; 4]> {
        let at_side = |distance| from_side == Some(distance);
        let from_top = self.top.then_some(y);
        let from_bottom = self.bottom.then_some(self.height - 1 - y);
        let from_end = [from_top, from_bottom].into_iter().flatten().min();
        if !frame {
            // Vanilla leaves out the corner pixels.
            return (!(at_side(0) && from_end == Some(0))).then_some(BOX_BACKGROUND);
        }
        let inside = !at_side(0) && from_end != Some(0);
        (inside && (at_side(1) || from_end == Some(1))).then_some(BOX_FRAME)
    }
}

fn spacers() -> Value {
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
