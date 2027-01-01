//! Region hovers (`coreShaders.hover`) and the vanilla slot highlight (`vanilla.slotHighlight`).
//!
//! What a region draws while hovered rides in its hitbox item's tooltip title, so the client draws it exactly while a
//! slot of the region is hovered. The core text shader then moves it onto the region. Outlines and art, including the
//! art of hover elements, are hover glyphs, which hold their own place.

use std::collections::{BTreeMap, BTreeSet};

use crate::authoring::Replacement;
use crate::compose::{Composite, Texture, compose_draws};
use crate::font::{bitmap_provider, spacers_for};
use crate::geometry::{Point, Rect, Size};
use crate::hud::{HOVER_DIALOG_MARK, HOVER_GLYPH_ID, HOVER_SIZE_MARK};
use crate::ir::{Draw, HoverIr, LaidOutWindow, Layer, RegionIr, Rgb, hover_layers};
use crate::manifest::HoverEntry;
use crate::size::{Pane, Part};
use crate::surface::Surface;
use crate::{Error, Result};

use super::anvil::{blank, sprite_files};
use super::glyphs::{MAX_GLYPH_SIZE, window_key_prefix};
use super::sprites::RuntimeSpriteAsset;
use super::switches::path_segment;
use super::{CompileContext, OutputFile};

/// First resource-pack format with the slot highlight sprites (Minecraft 1.21.2).
const SLOT_HIGHLIGHT_PACK_FORMAT: u32 = 42;

const SLOT_HIGHLIGHT_SIZE: Size = Size { width: 24, height: 24 };

/// Vanilla draws the back sprite under the hovered slot's item and the front sprite over it.
const SLOT_HIGHLIGHT_BACK: &str = "assets/minecraft/textures/gui/sprites/container/slot_highlight_back.png";
const SLOT_HIGHLIGHT_FRONT: &str = "assets/minecraft/textures/gui/sprites/container/slot_highlight_front.png";

/// The narrowest hover glyph whose data rows hold an id, a size, and a position pixel at each end. Narrower art is
/// padded with transparent columns.
const MIN_WIDTH: u32 = 6;

/// The tallest hover art: its glyph adds a data row above and below it.
const MAX_HEIGHT: u32 = MAX_GLYPH_SIZE - 2;

/// How far from the GUI center a hover may start: a position pixel holds 12 bits per axis.
const MAX_REACH: i32 = 2048;

/// Files for `vanilla.slotHighlight`: a sprite replaces the front highlight and the back one is blanked.
pub(super) fn slot_highlight_files(
    runtime_sprites: &BTreeMap<String, RuntimeSpriteAsset>,
    highlight: &Replacement,
    pack_format: Option<u32>,
) -> Result<Vec<OutputFile>> {
    if *highlight == Replacement::Keep {
        return Ok(Vec::new());
    }
    if let Some(format) = pack_format.filter(|&format| format < SLOT_HIGHLIGHT_PACK_FORMAT) {
        return Err(Error::Validation(format!(
            "`vanilla.slotHighlight` replaces GUI sprites that need pack format {SLOT_HIGHLIGHT_PACK_FORMAT} or \
             newer, but the pack format is {format}"
        )));
    }
    let mut files = vec![blank(SLOT_HIGHLIGHT_BACK, SLOT_HIGHLIGHT_SIZE)?];
    match highlight {
        Replacement::Sprite(sprite) => files.extend(sprite_files(
            "vanilla.slotHighlight",
            runtime_sprites,
            sprite,
            SLOT_HIGHLIGHT_SIZE,
            &[SLOT_HIGHLIGHT_FRONT],
        )?),
        _ => files.push(blank(SLOT_HIGHLIGHT_FRONT, SLOT_HIGHLIGHT_SIZE)?),
    }
    Ok(files)
}

/// Rejects a region that sets `hover` while `coreShaders.hover` is off.
pub(super) fn check_disabled(windows: &[&LaidOutWindow]) -> Result<()> {
    for w in windows {
        if let Some(region) = w.regions.iter().find(|region| region.hover.is_some()) {
            return Err(Error::Validation(format!(
                "window `{}`: {} sets `hover`, but `coreShaders.hover` is off; set `coreShaders: {{ hover: true }}` in \
                 the Window plugin options or remove `hover`",
                w.name, region.source
            )));
        }
    }
    Ok(())
}

/// What a hovered region draws: authored art, or else the generated outline.
pub(super) struct Shown<'a> {
    /// Where it is drawn, in GUI space.
    pub(super) rect: Rect,
    /// The art's name among hover art and its draw over `rect`.
    art: Option<(&'a str, &'a Draw)>,
}

impl Shown<'_> {
    /// The outline or art `region` draws while hovered: as it says, else the outline when it takes clicks. `None` when
    /// it draws nothing or elements.
    pub(super) fn of(region: &RegionIr) -> Option<Shown<'_>> {
        match &region.hover {
            Some(HoverIr::None | HoverIr::Content { .. }) => None,
            Some(HoverIr::Art { name, draw }) => Some(Shown { rect: *draw.dest(), art: Some((name, draw)) }),
            Some(HoverIr::Outline) => Some(Shown { rect: region.rect, art: None }),
            None => {
                (region.action.is_some() || region.link.is_some()).then_some(Shown { rect: region.rect, art: None })
            }
        }
    }

    /// The codepoint allocation key of its glyph, which regions drawing the same pixels in the same place share.
    fn glyph_key(&self, surface: Surface) -> String {
        let Size { width, height } = self.rect.size();
        let art = match self.art {
            Some((name, Draw::Tinted { color: Rgb { r, g, b }, .. })) => {
                format!("hover/{name}/{r:02x}{g:02x}{b:02x}/{width}x{height}")
            }
            Some((name, _)) => format!("hover/{name}/{width}x{height}"),
            None => format!("hover/{width}x{height}"),
        };
        let Point { x, y } = from_center(self.rect.origin(), surface.gui_size());
        let dialog = if surface == Surface::Dialog { "dialog_" } else { "" };
        format!("{art}/{dialog}{x}_{y}")
    }

    /// What errors call it, on `region` of `window`.
    pub(super) fn owner(&self, window: &str, region: &RegionIr) -> String {
        let what = if self.art.is_some() { "art" } else { "outline" };
        format!("window `{window}`: the hover {what} of {}", region.source)
    }

    /// Its pixels, which cover `rect`. `window` names the window in errors.
    pub(super) fn texture(&self, window: &str, textures: &BTreeMap<String, Texture>) -> Result<Texture> {
        Ok(match self.art {
            Some((_, draw)) => compose_draws(std::slice::from_ref(draw), window, textures)?.texture,
            None => outline_texture(self.rect.size()),
        })
    }
}

/// `point` relative to the center of a `gui`-sized GUI.
fn from_center(point: Point, gui: Size) -> Point {
    Point::new(point.x - (gui.width / 2) as i32, point.y - (gui.height / 2) as i32)
}

/// Checks that hover art of `size` at `at` of a `gui`-sized GUI fits a glyph and the reach of its position. `owner` names
/// the art in errors.
pub(super) fn check_limits(size: Size, at: Point, gui: Size, owner: &str) -> Result<()> {
    if size.width > MAX_GLYPH_SIZE || size.height > MAX_HEIGHT {
        return Err(Error::Validation(format!(
            "{owner} is {}x{} px, and may be at most {MAX_GLYPH_SIZE}x{MAX_HEIGHT} px; make it smaller, or set `hover` \
             to false on the region",
            size.width, size.height
        )));
    }
    let origin = from_center(at, gui);
    if [origin.x, origin.y].iter().any(|offset| !(-MAX_REACH..MAX_REACH).contains(offset)) {
        return Err(Error::Validation(format!("{owner} starts more than {MAX_REACH} px from the GUI center")));
    }
    Ok(())
}

/// The layers a window draws in hovers, whose art is baked as hover glyphs.
pub(super) struct HoverLayers<'a> {
    names: BTreeSet<&'a Layer>,
    surface: Surface,
}

impl<'a> HoverLayers<'a> {
    pub(super) fn of(w: &'a LaidOutWindow) -> Self {
        Self { names: hover_layers(&w.regions), surface: w.surface }
    }

    pub(super) fn has(&self, layer: &Layer) -> bool {
        self.names.contains(layer)
    }
}

/// The codepoint allocation key of the static art of the elements `region` of `window` draws while hovered.
fn content_key(window: &str, region: &str) -> String {
    format!("{}/hover/{region}", window_key_prefix(window))
}

/// The codepoint allocation key of each distinct outline, art, and static content glyph among `windows`.
pub(super) fn glyph_keys(windows: &[&LaidOutWindow]) -> impl Iterator<Item = String> {
    let keys = windows.iter().flat_map(|w| {
        w.regions.iter().filter_map(|region| match &region.hover {
            Some(HoverIr::Content { draws, .. }) if !draws.is_empty() => Some(content_key(&w.name, &region.name)),
            _ => Shown::of(region).map(|shown| shown.glyph_key(w.surface)),
        })
    });
    keys.collect::<BTreeSet<_>>().into_iter()
}

impl CompileContext<'_> {
    /// The hover of `region` of `w`, emitting its glyph the first time it is seen; `None` when the region draws
    /// nothing while hovered or `coreShaders.hover` is off.
    pub(super) fn hover_entry(&mut self, w: &LaidOutWindow, region: &RegionIr) -> Result<Option<HoverEntry>> {
        if !self.hover {
            return Ok(None);
        }
        let surface = w.surface;
        let window = &w.name;
        if let Some(HoverIr::Content { draws, layers }) = &region.hover {
            let art = compose_draws(draws, window, self.textures)?;
            let text = if art.has_content {
                let file = format!("{window}_hover/{}", path_segment(&region.name));
                let owner = format!("window `{window}`: the static art in the hover of {}", region.source);
                self.bake_hover(
                    &art.texture,
                    art.bounds.origin(),
                    surface,
                    &content_key(window, &region.name),
                    &file,
                    &owner,
                )?
            } else {
                String::new()
            };
            return Ok(Some(HoverEntry { text, layers: layers.clone() }));
        }
        let Some(shown) = Shown::of(region) else {
            return Ok(None);
        };
        let key = shown.glyph_key(surface);
        let owner = shown.owner(window, region);
        let texture = shown.texture(window, self.textures)?;
        let text = self.bake_hover(&texture, shown.rect.origin(), surface, &key, &key, &owner)?;
        Ok(Some(HoverEntry { text, layers: Vec::new() }))
    }

    /// Bakes `comp`, a switch case or art layer drawn in a hover.
    pub(super) fn bake_hover_layer(
        &mut self,
        hovers: &HoverLayers<'_>,
        pane: Pane<'_>,
        comp: &Composite,
        file: &str,
        key: &str,
    ) -> Result<String> {
        let owner = format!("window `{}`: art `{file}` in a hover", pane.name);
        self.bake_hover(&comp.texture, comp.bounds.origin(), hovers.surface, key, file, &owner)
    }

    /// Emits the hover glyph of `art` at `at` of `surface`, unless `key` already has one, and returns its
    /// net-zero text. `owner` names the art in errors.
    fn bake_hover(
        &mut self,
        art: &Texture,
        at: Point,
        surface: Surface,
        key: &str,
        file: &str,
        owner: &str,
    ) -> Result<String> {
        let gui = surface.gui_size();
        check_limits(Size::new(art.width, art.height), at, gui, owner)?;
        let glyph = char::from_u32(self.codepoints[key]).expect("hover codepoint is a valid char");
        if self.hover_glyphs.insert(glyph) {
            let mark = if surface == Surface::Dialog { HOVER_DIALOG_MARK } else { HOVER_SIZE_MARK };
            let texture = glyph_texture(art, from_center(at, gui), mark);
            self.bitmap_providers.push(bitmap_provider(self.namespace, file, texture.height, 0, glyph)?);
            let path = format!("assets/{}/textures/font/{file}.png", self.namespace);
            self.push(Part::Hover, OutputFile::binary(path, texture.encode_png()?));
        }
        // A bitmap glyph advances by its width plus 1; the data rows are opaque at both ends.
        Ok(format!("{glyph}{}", spacers_for(-(art.width.max(MIN_WIDTH) as i32 + 1))))
    }

    /// Emits the transparent sprites of the tooltip style `<namespace>:hover`, which hides the tooltip box of a
    /// region that draws a hover without a tooltip.
    pub(super) fn emit_hover_tooltip_style(&mut self) -> Result<()> {
        for sprite in ["background", "frame"] {
            let path = format!("assets/{}/textures/gui/sprites/tooltip/hover_{sprite}.png", self.namespace);
            self.push(Part::Hover, blank(&path, Size { width: 1, height: 1 })?);
        }
        Ok(())
    }
}

/// The 1px white outline of a `size` region.
fn outline_texture(size: Size) -> Texture {
    let Size { width, height } = size;
    let mut texture = Texture::transparent(width, height);
    for y in 0..height {
        for x in 0..width {
            if x == 0 || x == width - 1 || y == 0 || y == height - 1 {
                texture.blend(x, y, [0xff; 4]);
            }
        }
    }
    texture
}

/// The hover glyph of `art`: the art, at least [`MIN_WIDTH`] wide, between two data rows, which the text shader reads
/// and does not draw. Each end of a data row is [`HOVER_GLYPH_ID`]. The pixel beside it holds the art's size minus one in
/// red and green and `mark` in blue, which says what `origin` counts from, and the next one `origin`, as two 12-bit
/// numbers offset by [`MAX_REACH`]. Every vertex of the glyph's quad reads all three from its own corner.
fn glyph_texture(art: &Texture, origin: Point, mark: u8) -> Texture {
    let (width, height) = (art.width.max(MIN_WIDTH), art.height);
    let mut texture = Texture::transparent(width, height + 2);
    let (row, art_row) = (width as usize * 4, art.width as usize * 4);
    for y in 0..height as usize {
        texture.rgba[(y + 1) * row..][..art_row].copy_from_slice(&art.rgba[y * art_row..][..art_row]);
    }
    let id = [HOVER_GLYPH_ID.r, HOVER_GLYPH_ID.g, HOVER_GLYPH_ID.b, 0xff];
    let size_pixel = [(width - 1) as u8, (height - 1) as u8, mark, 0xff];
    let position = ((origin.x + MAX_REACH) as u32) << 12 | (origin.y + MAX_REACH) as u32;
    let position_pixel = [(position >> 16) as u8, (position >> 8) as u8, position as u8, 0xff];
    for y in [0, height + 1] {
        for (x, pixel) in [id, size_pixel, position_pixel].into_iter().enumerate() {
            texture.blend(x as u32, y, pixel);
            texture.blend(width - 1 - x as u32, y, pixel);
        }
    }
    texture
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyph_texture_holds_the_id_size_and_position_in_rows_outside_the_art() {
        let mut art = Texture::transparent(8, 3);
        art.blend(0, 0, [1, 2, 3, 4]);
        art.blend(7, 2, [5, 6, 7, 8]);
        let texture = glyph_texture(&art, Point::new(-80, 300), HOVER_SIZE_MARK);
        assert_eq!((texture.width, texture.height), (8, 5));
        let id = [HOVER_GLYPH_ID.r, HOVER_GLYPH_ID.g, HOVER_GLYPH_ID.b, 0xff];
        for y in [0, 4] {
            assert_eq!(texture.get(0, y), id);
            assert_eq!(texture.get(7, y), id);
            assert_eq!(texture.get(1, y), [7, 2, HOVER_SIZE_MARK, 0xff]);
            assert_eq!(texture.get(6, y), [7, 2, HOVER_SIZE_MARK, 0xff]);
            // 2048 - 80 is 0x7b0 and 2048 + 300 is 0x92c.
            assert_eq!(texture.get(2, y), [0x7b, 0x09, 0x2c, 0xff]);
            assert_eq!(texture.get(5, y), [0x7b, 0x09, 0x2c, 0xff]);
            assert_eq!(texture.get(3, y)[3], 0, "the rest of a data row is transparent");
        }
        assert_eq!(texture.get(0, 1), [1, 2, 3, 4], "the art keeps its colors and alpha");
        assert_eq!(texture.get(7, 3), [5, 6, 7, 8]);
        assert_eq!(texture.get(1, 1)[3], 0);
    }

    #[test]
    fn narrow_art_is_padded_until_its_data_rows_fit() {
        let mut art = Texture::transparent(2, 2);
        art.blend(1, 1, [1, 2, 3, 0xff]);
        let texture = glyph_texture(&art, Point::new(0, 0), HOVER_DIALOG_MARK);
        assert_eq!((texture.width, texture.height), (6, 4));
        assert_eq!(texture.get(1, 2), [1, 2, 3, 0xff]);
        assert_eq!(texture.get(2, 2)[3], 0);
        assert_eq!(texture.get(1, 0), [5, 1, HOVER_DIALOG_MARK, 0xff], "the size is that of the padded art");
    }

    #[test]
    fn outline_texture_is_a_white_border() {
        let texture = outline_texture(Size { width: 6, height: 3 });
        assert_eq!(texture.get(0, 0), [0xff; 4]);
        assert_eq!(texture.get(5, 1), [0xff; 4]);
        assert_eq!(texture.get(3, 2), [0xff; 4]);
        assert_eq!(texture.get(2, 1)[3], 0, "the interior is transparent");
    }
}
