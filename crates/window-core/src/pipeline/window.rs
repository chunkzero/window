//! Per-window compilation: static bake, text slots, and sprite slots.

use std::collections::BTreeMap;

use crate::dialog;
use crate::geometry::{Point, Rect};
use crate::ir::{Align, LaidOutWindow, Layer, Rgb, SlotIr, sprite_slot_only, tint_palettes};
use crate::manifest::{
    DialogEntry, SlotEntry, SlotLinesEntry, SpriteSlotEntry, SurfaceEntry, TextOverflow, WindowEntry,
};
use crate::size::{Pane, PaneKind, Part};
use crate::{Error, Result, bake};

use super::CompileContext;
use super::glyphs::{Layers, static_key, window_key_prefix};
use super::hover::HoverLayers;
use super::inventory::compile_inventory;
use super::switches::Surface;

pub(super) fn compile_window(ctx: &mut CompileContext<'_>, w: &LaidOutWindow, layers: &Layers) -> Result<WindowEntry> {
    ctx.warnings.extend(w.warnings.iter().cloned());
    let title_origin = w.surface.title_origin();
    let static_text = if layers.base.has_content {
        ctx.bake_composite(
            &layers.base,
            title_origin,
            pane(w),
            &w.name,
            static_key(&w.name),
            Part::static_art(pane(w)),
        )?
    } else {
        bake::bake_empty()
    };
    let origin_of =
        |layer: &Layer| if w.footer_layers().contains(layer) { dialog::FOOTER_ORIGIN } else { title_origin };
    let prefix = window_key_prefix(&w.name);
    let hovers = HoverLayers::of(w);
    let surface = Surface {
        pane: pane(w),
        key_prefix: &prefix,
        file_base: &w.name,
        origin: title_origin,
        footer: w.footer_layers(),
        hovers: Some(&hovers),
    };
    let switches = ctx.switch_entries(&surface, &w.switches, &layers.cases)?;
    let art = ctx.art_entries(&surface, &w.art, &layers.art)?;

    let mut slots = BTreeMap::new();
    for slot in &w.slots {
        let layer = Layer::Slot(slot.name.clone());
        let entry = if hovers.has(&layer) {
            hover_slot_entry(ctx, slot)?
        } else {
            slot_entry(ctx, slot, slot.rect.y - origin_of(&layer).y, None)?
        };
        slots.insert(slot.name.clone(), entry);
    }
    let sprite_slots = sprite_slots(ctx, w, &origin_of)?;
    let inventory = compile_inventory(ctx, w, &switches, title_origin.y)?;
    let dialog = w.dialog.as_ref().map(|dialog| ctx.dialog_entry(w, dialog, layers, pane(w))).transpose()?;

    Ok(WindowEntry {
        surface: surface_entry(&w.surface, dialog),
        static_text,
        slots,
        sprite_slots,
        regions: inventory.regions,
        items: inventory.items,
        collections: inventory.collections,
        inputs: inventory.inputs,
        switches,
        art,
        tints: tint_palettes(&w.handles),
        layers: w.layers.clone(),
        handles: w.handles.clone(),
    })
}

fn pane(w: &LaidOutWindow) -> Pane<'_> {
    Pane { kind: if w.dialog.is_some() { PaneKind::Dialog } else { PaneKind::Window }, name: &w.name }
}

fn sprite_slots(
    ctx: &mut CompileContext<'_>,
    w: &LaidOutWindow,
    origin_of: &impl Fn(&Layer) -> Point,
) -> Result<BTreeMap<String, SpriteSlotEntry>> {
    let mut entries = BTreeMap::new();
    for sprite_slot in &w.sprite_slots {
        let only = sprite_slot_only(&w.handles, &sprite_slot.name);
        if w.dialog.is_some() {
            ctx.check_sprites_stay_on_canvas(&w.name, sprite_slot, only)?;
        }
        let origin = origin_of(&Layer::SpriteSlot(sprite_slot.name.clone()));
        let font = ctx.sprite_font(sprite_slot.rect.y - origin.y, only);
        let entry = sprite_slot_entry(font, &sprite_slot.rect, sprite_slot.align, None);
        let slot = SpriteSlotEntry {
            only: only.to_vec(),
            tint: sprite_slot.tint.clone(),
            source: sprite_slot.source.clone(),
            ..entry
        };
        entries.insert(sprite_slot.name.clone(), slot);
    }
    Ok(entries)
}

/// The vertical offsets `slot` can draw at when its box top lies `k` pixels below the font baseline origin: `k`, then
/// each half-line step of a multi-line slot.
pub(super) fn slot_rows(slot: &SlotIr, k: i32) -> impl Iterator<Item = i32> {
    let fit = slot.fit;
    let steps = if fit.lines > 1 { 2 * fit.lines - 1 } else { 1 };
    (0..steps as i32).map(move |step| k + step * fit.line_height as i32 / 2)
}

/// Build a [`SlotEntry`] for `slot`, whose box top lies `k` pixels below the font baseline origin, registering the
/// shifted font of every position a line can take.
pub(super) fn slot_entry(
    ctx: &mut CompileContext<'_>,
    slot: &SlotIr,
    k: i32,
    shader_marker: Option<Rgb>,
) -> Result<SlotEntry> {
    let fonts = slot_rows(slot, k).map(|row| ctx.text_font(slot, row)).collect::<Result<_>>()?;
    Ok(entry_with_fonts(slot, fonts, shader_marker))
}

/// Build a [`SlotEntry`] for `slot`, drawn in a hover: every line uses one font, as the shader places its glyphs.
fn hover_slot_entry(ctx: &mut CompileContext<'_>, slot: &SlotIr) -> Result<SlotEntry> {
    if slot.obfuscated {
        return Err(Error::Validation(format!(
            "slot `{}` is obfuscated in a hover, which places each glyph by its own size; remove `obfuscated`",
            slot.name
        )));
    }
    let font = ctx.hover_text_font(slot)?;
    Ok(entry_with_fonts(slot, slot_rows(slot, 0).map(|_| font.clone()).collect(), None))
}

/// `slot` drawn with `fonts`, one per [`slot_rows`] row.
fn entry_with_fonts(slot: &SlotIr, fonts: Vec<String>, shader_marker: Option<Rgb>) -> SlotEntry {
    let fit = slot.fit;
    let font = fonts[0].clone();
    let lines = (fit.lines > 1).then_some(SlotLinesEntry { count: fit.lines, line_height: fit.line_height, fonts });
    SlotEntry {
        x: slot.rect.x,
        y: slot.rect.y,
        width: slot.rect.width,
        align: slot.align,
        font,
        color: slot.color.to_hex(),
        shader_marker: shader_marker.map(Rgb::to_hex),
        shader_color: None,
        tint: slot.tint.clone(),
        tint_markers: BTreeMap::new(),
        shadow: slot.shadow,
        bold: slot.bold,
        italic: slot.italic,
        underlined: slot.underlined,
        strikethrough: slot.strikethrough,
        obfuscated: slot.obfuscated,
        text: slot.text.clone(),
        overflow: fit.ellipsis.then_some(TextOverflow::Ellipsis),
        lines,
        source: slot.source.clone(),
    }
}

/// Build a [`SpriteSlotEntry`] covering `rect` drawn with `font`.
pub(super) fn sprite_slot_entry(font: String, rect: &Rect, align: Align, sprite: Option<String>) -> SpriteSlotEntry {
    SpriteSlotEntry {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        align,
        font,
        sprite,
        only: Vec::new(),
        tint: None,
        source: None,
    }
}

fn surface_entry(surface: &crate::surface::Surface, dialog: Option<DialogEntry>) -> SurfaceEntry {
    let size = surface.gui_size();
    let origin = surface.title_origin();
    SurfaceEntry {
        kind: if dialog.is_some() { "dialog" } else { "container" }.into(),
        container: surface.id().to_string(),
        size: [size.width, size.height],
        title_origin: [origin.x, origin.y],
        dialog,
    }
}
