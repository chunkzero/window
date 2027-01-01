//! The screen of a dialog: the invisible glyphs taking the clicks of its cells, its header, and its footer.

use std::collections::BTreeSet;

use crate::compose::{Composite, Texture};
use crate::dialog::{self, TextBody};
use crate::font::{shifted_suffix, spacers_for};
use crate::geometry::{Point, Rect, Size};
use crate::ir::{Align, CellIr, DialogIr, LaidOutWindow, SpriteSlotIr};
use crate::manifest::{
    DialogBodyEntry, DialogCellEntry, DialogCountEntry, DialogEntry, DialogFooterEntry, DialogHeaderEntry,
};
use crate::size::{Pane, Part};
use crate::{Error, Result, bake};

use super::CompileContext;
use super::glyphs::{Layers, MAX_GLYPH_SIZE, footer_key, header_key};

pub(super) mod scene;

/// A glyph over (part of) a cell, placed in the line of its body. Cells of one size at one height share it.
struct HitGlyph {
    rect: Rect,
    ascent: i32,
}

impl HitGlyph {
    fn key(&self) -> String {
        format!("hit/{}x{}/{}", self.rect.width, self.rect.height, self.ascent)
    }
}

/// Whether `cell` is in the top body.
pub(super) fn above(cell: &CellIr) -> bool {
    cell.hit.y < dialog::GAP.y
}

fn body(cell: &CellIr) -> &'static TextBody {
    if above(cell) { &dialog::TOP } else { &dialog::MAIN }
}

/// The glyphs covering `cell`, each at most [`MAX_GLYPH_SIZE`] wide.
fn hit_glyphs(cell: &CellIr) -> impl Iterator<Item = HitGlyph> {
    let Rect { x, y, width, height } = cell.hit;
    let ascent = body(cell).origin.y + 7 - y;
    (0..width).step_by(MAX_GLYPH_SIZE as usize).map(move |left| HitGlyph {
        rect: Rect::new(x + left as i32, y, MAX_GLYPH_SIZE.min(width - left), height),
        ascent,
    })
}

/// The codepoint allocation keys of the glyphs taking the clicks of `dialog`.
pub(super) fn hit_keys(dialog: &DialogIr) -> BTreeSet<String> {
    dialog.cells.iter().flat_map(hit_glyphs).map(|glyph| glyph.key()).collect()
}

impl CompileContext<'_> {
    pub(super) fn dialog_entry(
        &mut self,
        w: &LaidOutWindow,
        dialog: &DialogIr,
        layers: &Layers,
        pane: Pane<'_>,
    ) -> Result<DialogEntry> {
        let mut cells = Vec::with_capacity(dialog.cells.len());
        for cell in &dialog.cells {
            let Rect { x, y, width, height } = cell.rect;
            let above = above(cell);
            let count = (!above && !cell.models.is_empty()).then(|| self.count_entry(cell));
            let ((lead, hit), models) = (self.bake_hit(cell, pane)?, cell.models.clone());
            cells.push(DialogCellEntry { x, y, width, height, lead, hit, above, models, count });
        }
        let scene = scene::drawn(dialog);
        let mut bake = |art: &Option<Composite>, origin: Point, part: &str, key: String| match art {
            Some(art) if art.has_content => {
                self.bake_composite(art, origin, pane, &format!("{}_{part}", w.name), key, Part::static_art(pane))
            }
            _ => Ok(bake::bake_empty()),
        };
        let header = DialogHeaderEntry {
            origin: [dialog::HEADER_ORIGIN.x, dialog::HEADER_ORIGIN.y],
            static_text: bake(&layers.header, dialog::HEADER_ORIGIN, "header", header_key(&w.name))?,
            layers: dialog.header.layers.clone(),
            end: spacers_for(dialog::TITLE_WIDTH),
        };
        let footer = match &dialog.footer {
            None => None,
            Some(footer) => Some(DialogFooterEntry {
                width: footer.width,
                origin: [dialog::FOOTER_ORIGIN.x, dialog::FOOTER_ORIGIN.y],
                static_text: bake(&layers.footer, dialog::FOOTER_ORIGIN, "footer", footer_key(&w.name))?,
                layers: footer.layers.clone(),
            }),
        };
        Ok(DialogEntry {
            top: body_entry(&dialog::TOP),
            main: body_entry(&dialog::MAIN),
            scene: scene.then(|| scene::id(self.namespace, &w.name)),
            cells,
            header,
            footer,
        })
    }

    /// Bakes the spacers leading to `cell` and the text taking its clicks. Its glyphs are so nearly transparent that the
    /// client does not draw them, but it still finds them under the mouse, over their whole rect, and below it when the
    /// rect ends above the line. It finds spacers to the right too, so all in the text are to the left.
    fn bake_hit(&mut self, cell: &CellIr, pane: Pane<'_>) -> Result<(String, String)> {
        let start = body(cell).origin.x;
        let (mut text, mut cursor) = (String::new(), cell.hit.x);
        for glyph in hit_glyphs(cell) {
            let Size { width, height } = glyph.rect.size();
            let key = glyph.key();
            if self.hit_glyphs.insert(key.clone()) {
                let mut texture = Texture::transparent(width, height);
                texture.rgba.as_chunks_mut::<4>().0.fill([0xff, 0xff, 0xff, 1]);
                let comp = Composite { texture, bounds: glyph.rect, has_content: true };
                self.emit_static_glyph(&comp, glyph.ascent, pane, &key, key.clone(), Part::Hit)?;
            }
            let character = char::from_u32(self.codepoints[&key]).expect("hit codepoint is a valid char");
            text.push_str(&spacers_for(glyph.rect.x - cursor));
            text.push(character);
            cursor = glyph.rect.right() + 1;
        }
        text.push_str(&spacers_for(start - cursor));
        Ok((spacers_for(cell.hit.x - start), text))
    }

    /// Requires every sprite `slot` can show, which is any of the catalog unless `only` names some, to end on the canvas:
    /// a longer line would wrap the page.
    pub(super) fn check_sprites_stay_on_canvas(
        &self,
        dialog: &str,
        slot: &SpriteSlotIr,
        only: &[String],
    ) -> Result<()> {
        for (sprite, asset) in self.runtime_sprites.iter().filter(|(name, _)| only.is_empty() || only.contains(name)) {
            let over = asset.glyph_width.saturating_sub(slot.rect.width) as i32;
            let right = slot.rect.right()
                + match slot.align {
                    Align::Left => over,
                    Align::Center => over - over / 2,
                    Align::Right => 0,
                };
            if right > dialog::CANVAS.width as i32 {
                return Err(Error::Validation(format!(
                    "dialog `{dialog}`: sprite `{sprite}` in `{}` would run past the right edge of the canvas. Move the \
                     image, or list the sprites it shows in the handle's `only`",
                    slot.name
                )));
            }
        }
        Ok(())
    }

    fn count_entry(&mut self, cell: &CellIr) -> DialogCountEntry {
        let origin = body(cell).origin;
        let Point { x: right, y: top } = count_corner(&cell.rect);
        // No font draws more than a pixel above the line.
        let offset = (top - origin.y).max(-1);
        self.shift_offsets.insert(offset);
        let font = format!("{}:{}", self.namespace, shifted_suffix(offset));
        DialogCountEntry { right: right - origin.x, font }
    }
}

/// Where the count of a stack whose item is at `item` ends, and the top of its line.
pub(super) fn count_corner(item: &Rect) -> Point {
    Point::new(item.right() + 1, item.bottom() - 7)
}

fn body_entry(body: &TextBody) -> DialogBodyEntry {
    DialogBodyEntry { width: body.width, end: spacers_for(body.line_width()) + &"\n".repeat(body.lines - 1) }
}
