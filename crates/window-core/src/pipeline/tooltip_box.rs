//! The copy of the tooltip box that covers a hover under its tooltip, drawn with glyphs around one line at a time.
//!
//! The box looks as the client draws it: with the pack's own `minecraft:tooltip` sprites, or else like vanilla's.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::json;

use crate::compose::Texture;
use crate::size::Part;
use crate::{Error, Result};

use super::hover_fonts::{BOX_FONT, spacers};
use super::{CompileContext, OutputFile};

/// The first glyph of the tooltip box font.
const GLYPHS: u32 = 0xe000;
/// Each row of glyphs holds the left edge, the right edge, and middles of 1 to 64 px.
const COLUMNS: u32 = 9;
const CELL_WIDTH: u32 = 64;
/// The client stretches the tooltip sprites over the text and this many pixels around it.
const OUTSET: u32 = 12;
/// How far vanilla's box is inside of its sprites.
const VANILLA_MARGIN: u32 = 8;
/// Vanilla's tooltip background and, in white to be tinted, its 1px frame.
const VANILLA_BACKGROUND: [u8; 4] = [16, 0, 16, 240];
const VANILLA_FRAME: [u8; 4] = [255, 255, 255, 80];

/// The part of the tooltip box around one of its lines.
struct Line {
    name: &'static str,
    height: u32,
    ascent: i32,
    top: bool,
    bottom: bool,
}

/// By place in the tooltip: its only line, its first, one between, and its last. The title is followed by 2 px of
/// space, and the box extends [`OUTSET`] past the text.
const LINES: [Line; 4] = [
    Line { name: "single", height: 32, ascent: 19, top: true, bottom: true },
    Line { name: "first", height: 24, ascent: 19, top: true, bottom: false },
    Line { name: "middle", height: 10, ascent: 7, top: false, bottom: false },
    Line { name: "last", height: 20, ascent: 7, top: false, bottom: true },
];

/// What the runtime has to know to draw the box.
pub(super) struct TooltipBox {
    /// The widths of the left and right edges.
    pub(super) edges: [u32; 2],
    /// Whether the frame is vanilla's, in white to be tinted.
    pub(super) tinted: bool,
    /// The advance of each glyph that draws anything.
    pub(super) advances: BTreeMap<char, u32>,
}

/// How the client draws one of the two layers of the box.
enum Layer<'a> {
    VanillaBackground,
    VanillaFrame,
    Sprite(Sprite<'a>),
}

/// A nine-slice GUI sprite: its corners keep their size, and what is between them repeats.
struct Sprite<'a> {
    texture: &'a Texture,
    width: u32,
    height: u32,
    border: Border,
}

#[derive(Clone, Copy, Default, Deserialize)]
struct Border {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum BorderDto {
    All(u32),
    Each(Border),
}

/// The `gui.scaling` of a sprite's `.mcmeta` file.
#[derive(Deserialize)]
struct Metadata {
    gui: Option<Gui>,
}

#[derive(Deserialize)]
struct Gui {
    scaling: Option<Scaling>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Scaling {
    NineSlice {
        width: u32,
        height: u32,
        border: BorderDto,
    },
    #[serde(other)]
    Other,
}

impl CompileContext<'_> {
    /// Emits the font of the tooltip box. Glyph `(line * 2 + layer) * COLUMNS + column` is the background or frame around
    /// one of [`LINES`]. `files` may hold the sprites the pack has instead of vanilla's.
    pub(super) fn emit_tooltip_box(&mut self, files: &BTreeMap<String, Vec<u8>>) -> Result<TooltipBox> {
        let background = self.tooltip_sprite("background", files)?;
        let frame = self.tooltip_sprite("frame", files)?;
        let tinted = frame.is_none();
        let layers = [
            background.map_or(Layer::VanillaBackground, Layer::Sprite),
            frame.map_or(Layer::VanillaFrame, Layer::Sprite),
        ];
        let edge = |border: fn(&Border) -> u32| {
            let widest = layers.iter().map(|layer| match layer {
                Layer::Sprite(sprite) => border(&sprite.border),
                _ => 0,
            });
            widest.max().unwrap_or(0).clamp(OUTSET, CELL_WIDTH)
        };
        let edges = [edge(|border| border.left), edge(|border| border.right)];

        let mut advances = BTreeMap::new();
        let mut providers = vec![spacers()];
        for (index, line) in (0..).zip(&LINES) {
            let mut sheet = Texture::transparent(COLUMNS * CELL_WIDTH, 2 * line.height);
            let mut chars = Vec::new();
            for (row, layer) in (0..).zip(&layers) {
                let mut glyphs = String::new();
                for column in 0..COLUMNS {
                    let glyph =
                        char::from_u32(GLYPHS + (index * 2 + row) * COLUMNS + column).expect("a private-use character");
                    let width = edges.get(column as usize).copied().unwrap_or_else(|| 1 << (column - 2));
                    let mut ink = 0;
                    for (x, y) in (0..line.height).flat_map(|y| (0..width).map(move |x| (x, y))) {
                        let from_left = (column == 0).then_some(x);
                        let from_right = (column == 1).then(|| width - 1 - x);
                        let pixel = layer.pixel(from_left, from_right, line, y);
                        if pixel[3] > 0 {
                            sheet.blend(column * CELL_WIDTH + x, row * line.height + y, pixel);
                            ink = ink.max(x + 1);
                        }
                    }
                    if ink > 0 {
                        advances.insert(glyph, ink + 1);
                    }
                    glyphs.push(glyph);
                }
                chars.push(glyphs);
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
        Ok(TooltipBox { edges, tinted, advances })
    }
}

impl<'a> CompileContext<'a> {
    /// The pack's own sprite for the background or frame of tooltips.
    fn tooltip_sprite(&self, name: &str, files: &BTreeMap<String, Vec<u8>>) -> Result<Option<Sprite<'a>>> {
        let path = format!("assets/minecraft/textures/gui/sprites/tooltip/{name}.png");
        let Some(texture) = self.textures.get(&path) else { return Ok(None) };
        let (mut width, mut height, mut border) = (texture.width, texture.height, Border::default());
        let path = format!("{path}.mcmeta");
        if let Some(bytes) = files.get(&path) {
            let metadata: Metadata =
                serde_json::from_slice(bytes).map_err(|error| Error::Validation(format!("`{path}`: {error}")))?;
            if let Some(Scaling::NineSlice { width: w, height: h, border: b }) =
                metadata.gui.and_then(|gui| gui.scaling)
            {
                (width, height) = (w, h);
                border = match b {
                    BorderDto::All(all) => Border { left: all, top: all, right: all, bottom: all },
                    BorderDto::Each(border) => border,
                };
            }
        }
        if width <= border.left + border.right || height <= border.top + border.bottom {
            return Err(Error::Validation(format!("`{path}`: the nine-slice borders leave no middle")));
        }
        Ok(Some(Sprite { texture, width, height, border }))
    }
}

impl Layer<'_> {
    /// The pixel in row `y` of `line`, `from_left` or `from_right` px from the side of the box, or in the middle.
    fn pixel(&self, from_left: Option<u32>, from_right: Option<u32>, line: &Line, y: u32) -> [u8; 4] {
        let from_top = line.top.then_some(y);
        let from_bottom = line.bottom.then(|| line.height - 1 - y);
        let frame = match self {
            Layer::Sprite(sprite) => return sprite.pixel(from_left, from_right, from_top, from_bottom, line),
            Layer::VanillaBackground => false,
            Layer::VanillaFrame => true,
        };
        let from_side = from_left.or(from_right);
        let from_end = [from_top, from_bottom].into_iter().flatten().min();
        let outside = |distance: Option<u32>| distance.is_some_and(|distance| distance < VANILLA_MARGIN);
        let at = |distance: Option<u32>, pixel| distance == Some(VANILLA_MARGIN + pixel);
        let drawn = !outside(from_side)
            && !outside(from_end)
            && if frame {
                !at(from_side, 0) && !at(from_end, 0) && (at(from_side, 1) || at(from_end, 1))
            } else {
                // Vanilla leaves out the corner pixels.
                !(at(from_side, 0) && at(from_end, 0))
            };
        match (drawn, frame) {
            (false, _) => [0; 4],
            (true, false) => VANILLA_BACKGROUND,
            (true, true) => VANILLA_FRAME,
        }
    }
}

impl Sprite<'_> {
    /// What repeats between the borders is drawn like its middle column and row, since the glyphs of the box fit
    /// tooltips of any size.
    fn pixel(
        &self,
        from_left: Option<u32>,
        from_right: Option<u32>,
        from_top: Option<u32>,
        from_bottom: Option<u32>,
        line: &Line,
    ) -> [u8; 4] {
        let Self { width, height, border, .. } = self;
        // The client halves the box between borders it has no room for. Lower borders end with their line.
        let most = if line.top && line.bottom { line.height / 2 } else { 20 };
        let x = along(*width, border.left, border.right, from_left, from_right);
        let y = along(*height, border.top.min(most), border.bottom.min(most), from_top, from_bottom);
        self.texture.get(x * self.texture.width / width, y * self.texture.height / height)
    }
}

/// Where a sprite of `size` with borders `first` and `last` is drawn from, this far from either end.
fn along(size: u32, first: u32, last: u32, from_first: Option<u32>, from_last: Option<u32>) -> u32 {
    match (from_first, from_last) {
        (Some(at), _) if at < first => at,
        (_, Some(at)) if at < last => size - 1 - at,
        _ => first + (size - first - last) / 2,
    }
}
