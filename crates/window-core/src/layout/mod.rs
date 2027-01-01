//! Layout solver: the authored model -> absolute GUI-space rects
//! ([`crate::ir::LaidOutWindow`]).
//!
//! Semantics are specified in `docs/AUTHORING.md`:
//!
//! * The window's, HUD's, and full-screen window's children are placed in the full GUI, HUD, or canvas rect at
//!   origin `(0, 0)`: an auto-positioned box fills it, and anything else sits at
//!   its explicit position or the origin.
//! * Boxes, switches, and sections are solved with taffy; see [`flex`].
//! * `sprite` takes its art's intrinsic size. `label`/`slot` are 8px tall, or a multi-line
//!   slot `(lines - 1) * line_height + 8`.

mod checks;
mod controls;
mod flex;
mod measure;
mod slots;
mod target;
mod tooltips;
mod visuals;

use std::collections::HashSet;
use std::mem::{replace, take};

use crate::Result;
use crate::authoring::ParsedProject;
use crate::dialog;
use crate::geometry::{Insets, Point, Rect, Size};
use crate::ir::{
    AnvilInputIr, ArtIr, CellIr, CollectionIr, DialogIr, Draw, FooterIr, HeaderIr, ItemIr, LaidOutFullscreen,
    LaidOutHud, LaidOutWindow, Layer, RegionIr, SlotIr, SpriteSlotIr, SwitchIr,
};
use crate::model::{Element, Footer, Fullscreen, Hud, TextStyle, Window};
use crate::surface::Surface;
use crate::text_font::{TextFont, TextFonts};
use crate::vanilla;

use self::target::{DialogPart, DialogTarget, FullscreenTarget, HudTarget, LayoutTarget, WindowTarget};

/// Solve layout for every window in the project.
///
/// `texture_size` resolves a pack-source-relative texture path to its pixel
/// size (used for intrinsic sprite sizing); returning `None` means the
/// texture is missing, which is a validation error when referenced. `fonts`
/// measures text drawn with a text font.
pub fn solve(
    project: &ParsedProject,
    texture_size: &dyn Fn(&str) -> Option<Size>,
    fonts: &TextFonts,
) -> Result<Vec<LaidOutWindow>> {
    let mut out = Vec::with_capacity(project.windows.len());
    for window in &project.windows {
        out.push(
            solve_window(project, window, texture_size, fonts)
                .map_err(|error| error.with_debug_name(window.debug_name.as_deref()))?,
        );
    }
    Ok(out)
}

/// Solve layout for every HUD in the project.
pub fn solve_huds(
    project: &ParsedProject,
    texture_size: &dyn Fn(&str) -> Option<Size>,
    fonts: &TextFonts,
) -> Result<Vec<LaidOutHud>> {
    let mut out = Vec::with_capacity(project.huds.len());
    for hud in &project.huds {
        out.push(
            solve_hud(project, hud, texture_size, fonts)
                .map_err(|error| error.with_debug_name(hud.debug_name.as_deref()))?,
        );
    }
    Ok(out)
}

/// Solve layout for every full-screen window in the project, on the canvas of [`crate::fullscreen`].
pub fn solve_fullscreens(
    project: &ParsedProject,
    texture_size: &dyn Fn(&str) -> Option<Size>,
    fonts: &TextFonts,
) -> Result<Vec<LaidOutFullscreen>> {
    let mut out = Vec::with_capacity(project.fullscreens.len());
    for fullscreen in &project.fullscreens {
        out.push(
            solve_fullscreen(project, fullscreen, texture_size, fonts)
                .map_err(|error| error.with_debug_name(fullscreen.debug_name.as_deref()))?,
        );
    }
    Ok(out)
}

fn solve_window(
    project: &ParsedProject,
    window: &Window,
    texture_size: &dyn Fn(&str) -> Option<Size>,
    fonts: &TextFonts,
) -> Result<LaidOutWindow> {
    let surface = window.surface;
    let Surface::Container(container) = surface else {
        return solve_dialog(project, window, texture_size, fonts);
    };
    let gui = surface.gui_size();
    let gui_rect = Rect::from_parts(Point::new(0, 0), gui);
    let target = WindowTarget {
        name: &window.name,
        container,
        bounds: gui_rect,
        visual_bounds: expanded(gui_rect, window.bleed),
        title_origin: surface.title_origin(),
    };
    let mut solver = Solver::new(project, texture_size, fonts, target);
    if let Some(frame) = &window.frame {
        solver.emit_frame(frame, expanded(gui_rect, window.bleed), None, &format!("window frame `{frame}`"))?;
    }
    solver.place_children(&window.children, gui_rect)?;
    Ok(laid_out(window, solver.finish(), None))
}

/// Solves a dialog and then its header and footer, whose layers and static draws are their own.
fn solve_dialog(
    project: &ParsedProject,
    window: &Window,
    texture_size: &dyn Fn(&str) -> Option<Size>,
    fonts: &TextFonts,
) -> Result<LaidOutWindow> {
    let target = DialogTarget { name: &window.name, part: DialogPart::Canvas };
    let canvas = target.bounds();
    let mut solver = Solver::new(project, texture_size, fonts, target);
    if let Some(frame) = &window.frame {
        solver.emit_frame(frame, canvas, None, &format!("dialog frame `{frame}`"))?;
    }
    solver.place_children(&window.children, canvas)?;
    let (draws, layers) = solver.place_strip(DialogPart::Header, &window.header, dialog::HEADER)?;
    let header = HeaderIr { draws, layers };
    let footer = match &window.footer {
        None => None,
        Some(Footer { width, children }) => {
            let (draws, layers) = solver.place_strip(DialogPart::Footer, children, dialog::button(*width))?;
            Some(FooterIr { width: *width, draws, layers })
        }
    };
    let mut solved = solver.finish();
    let cells = order_cells(&mut solved);
    Ok(laid_out(window, solved, Some(DialogIr { cells, header, footer })))
}

/// The cells in the order the client has to find them, which the slots of `solved` follow: of the cells under the mouse
/// the last takes the click, so items come after the regions around them. A region that ends above its body's line also
/// takes clicks down to it, so lower regions come after higher ones.
fn order_cells(solved: &mut Solved) -> Vec<CellIr> {
    let cells = take(&mut solved.cells);
    let mut order: Vec<usize> = (0..cells.len()).collect();
    order.sort_by_key(|&index| match cells[index].models.is_empty() {
        true => (false, cells[index].hit.y),
        false => (true, 0),
    });
    let mut moved = vec![0; cells.len()];
    for (to, &from) in order.iter().enumerate() {
        moved[from] = to as u32;
    }
    let slots = solved.regions.iter_mut().filter_map(|region| region.slots.as_mut());
    let slots = slots.chain(solved.items.iter_mut().map(|item| &mut item.slots));
    for slot in slots.chain(solved.collections.iter_mut().map(|collection| &mut collection.slots)).flatten() {
        slot.index = moved[slot.index as usize];
    }
    order.into_iter().map(|index| cells[index].clone()).collect()
}

fn laid_out(window: &Window, solved: Solved, dialog: Option<DialogIr>) -> LaidOutWindow {
    LaidOutWindow {
        name: window.name.clone(),
        surface: window.surface,
        draws: solved.draws,
        slots: solved.slots,
        sprite_slots: solved.sprite_slots,
        regions: solved.regions,
        items: solved.items,
        collections: solved.collections,
        inputs: solved.inputs,
        switches: solved.switches,
        art: solved.art,
        layers: solved.layers,
        dialog,
        handles: window.handles.clone(),
        warnings: solved.warnings,
    }
}

impl Solver<'_, DialogTarget<'_>> {
    /// Lays out `children`, which are `part` of the dialog, in `rect`, and returns what they draw as their own.
    fn place_strip(&mut self, part: DialogPart, children: &[Element], rect: Rect) -> Result<(Vec<Draw>, Vec<Layer>)> {
        let outer = (take(&mut self.draws), take(&mut self.layers), take(&mut self.art_run));
        self.target.part = part;
        let placed = self.place_children(children, rect);
        self.target.part = DialogPart::Canvas;
        let draws = replace(&mut self.draws, outer.0);
        let layers = replace(&mut self.layers, outer.1);
        self.art_run = outer.2;
        placed?;
        Ok((draws, layers))
    }
}

fn solve_hud(
    project: &ParsedProject,
    hud: &Hud,
    texture_size: &dyn Fn(&str) -> Option<Size>,
    fonts: &TextFonts,
) -> Result<LaidOutHud> {
    let target = |size: Size| HudTarget {
        name: &hud.name,
        bounds: Rect::from_parts(Point::new(0, 0), size),
        visual_bounds: expanded(Rect::from_parts(Point::new(0, 0), size), hud.bleed),
    };
    let mut solver = Solver::new(project, texture_size, fonts, target(hud.size.unwrap_or_default()));
    let size = match hud.size {
        Some(size) => size,
        None => solver.children_extent(&hud.children)?,
    };
    solver.target = target(size);
    let rect = Rect::from_parts(Point::new(0, 0), size);
    if let Some(frame) = &hud.frame {
        solver.emit_frame(frame, expanded(rect, hud.bleed), None, &format!("hud frame `{frame}`"))?;
    }
    solver.place_children(&hud.children, rect)?;
    let Solved { draws, slots, switches, art, layers, warnings, .. } = solver.finish();

    Ok(LaidOutHud {
        name: hud.name.clone(),
        channel: hud.channel,
        width: size.width,
        height: size.height,
        shader: hud.shader,
        draws,
        slots,
        switches,
        art,
        layers,
        handles: hud.handles.clone(),
        warnings,
    })
}

fn solve_fullscreen(
    project: &ParsedProject,
    fullscreen: &Fullscreen,
    texture_size: &dyn Fn(&str) -> Option<Size>,
    fonts: &TextFonts,
) -> Result<LaidOutFullscreen> {
    let canvas = Rect::from_parts(Point::new(0, 0), crate::fullscreen::CANVAS);
    let target = FullscreenTarget { name: &fullscreen.name, bounds: canvas };
    let mut solver = Solver::new(project, texture_size, fonts, target);
    solver.place_children(&fullscreen.children, canvas)?;
    let Solved { draws, slots, regions, switches, art, layers, warnings, .. } = solver.finish();
    let tooltips = regions
        .iter()
        .enumerate()
        .filter_map(|(index, region)| {
            let hitbox = region.hitbox.as_ref()?;
            Some(tooltips::tooltip(
                &target,
                index,
                region,
                hitbox.tooltip.as_ref()?,
                hitbox.tooltip_font.as_deref(),
                fonts,
            ))
        })
        .collect::<Result<_>>()?;

    Ok(LaidOutFullscreen {
        name: fullscreen.name.clone(),
        mode: fullscreen.mode,
        backdrop: fullscreen.backdrop,
        draws,
        slots,
        regions,
        switches,
        art,
        layers,
        tooltips,
        handles: fullscreen.handles.clone(),
        warnings,
    })
}

fn expanded(rect: Rect, bleed: Insets) -> Rect {
    let x = rect.x - bleed.left as i32;
    let y = rect.y - bleed.top as i32;
    Rect::new(x, y, rect.width + bleed.left + bleed.right, rect.height + bleed.top + bleed.bottom)
}

/// The explicit position of `el`, or `None` when it is placed by its parent.
fn pos_of(el: &Element) -> Option<Point> {
    match el {
        Element::Sprite { pos, .. }
        | Element::SpriteSlot { pos, .. }
        | Element::Label { pos, .. }
        | Element::Slot { pos, .. } => *pos,
        Element::Bar(bar) => bar.pos,
        Element::Flex(node) => node.pos,
        Element::Switch(switch) => switch.pos,
        Element::Item { .. }
        | Element::Collection { .. }
        | Element::AnvilInput { .. }
        | Element::Region(_)
        | Element::Section(_) => None,
    }
}

/// The authored debug name of `el`, if it has one.
fn debug_name_of(el: &Element) -> Option<&str> {
    match el {
        Element::Sprite { debug_name, .. }
        | Element::SpriteSlot { debug_name, .. }
        | Element::Item { debug_name, .. }
        | Element::Collection { debug_name, .. }
        | Element::AnvilInput { debug_name, .. }
        | Element::Label { debug_name, .. }
        | Element::Slot { debug_name, .. } => debug_name.as_deref(),
        Element::Bar(bar) => bar.debug_name.as_deref(),
        Element::Region(region) => region.debug_name.as_deref(),
        Element::Flex(node) => node.debug_name.as_deref(),
        Element::Section(section) => section.debug_name.as_deref(),
        Element::Switch(switch) => switch.debug_name.as_deref(),
    }
}

struct Solved {
    draws: Vec<Draw>,
    slots: Vec<SlotIr>,
    sprite_slots: Vec<SpriteSlotIr>,
    regions: Vec<RegionIr>,
    items: Vec<ItemIr>,
    collections: Vec<CollectionIr>,
    inputs: Vec<AnvilInputIr>,
    switches: Vec<SwitchIr>,
    art: Vec<ArtIr>,
    layers: Vec<Layer>,
    cells: Vec<CellIr>,
    warnings: Vec<String>,
}

/// The art layers of the pane or switch case being emitted.
#[derive(Default)]
struct ArtRun {
    /// The art layer of the last tinted draw.
    tinted: Option<usize>,
    /// The art layer collecting the untinted draws that cover art layers, since the last tinted draw.
    untinted: Option<usize>,
    /// The rects drawn by art layers so far. Untinted art clear of them stays in the composite underneath.
    covered: Vec<Rect>,
}

struct Solver<'a, T> {
    project: &'a ParsedProject,
    texture_size: &'a dyn Fn(&str) -> Option<Size>,
    fonts: &'a TextFonts,
    target: T,
    draws: Vec<Draw>,
    slots: Vec<SlotIr>,
    sprite_slots: Vec<SpriteSlotIr>,
    regions: Vec<RegionIr>,
    items: Vec<ItemIr>,
    collections: Vec<CollectionIr>,
    inputs: Vec<AnvilInputIr>,
    switches: Vec<SwitchIr>,
    art: Vec<ArtIr>,
    art_run: ArtRun,
    layers: Vec<Layer>,
    /// The cells of a dialog so far.
    cells: Vec<CellIr>,
    warnings: Vec<String>,
    next_label: usize,
    next_region: usize,
    names: HashSet<String>,
    /// How many switch cases enclose the element being emitted.
    case_depth: usize,
    /// Whether the element being emitted is in a region's `hover`, which draws over the whole screen.
    in_hover: bool,
}

impl<'a, T: LayoutTarget> Solver<'a, T> {
    fn new(
        project: &'a ParsedProject,
        texture_size: &'a dyn Fn(&str) -> Option<Size>,
        fonts: &'a TextFonts,
        target: T,
    ) -> Self {
        Self {
            project,
            texture_size,
            fonts,
            target,
            draws: Vec::new(),
            slots: Vec::new(),
            sprite_slots: Vec::new(),
            regions: Vec::new(),
            items: Vec::new(),
            collections: Vec::new(),
            inputs: Vec::new(),
            switches: Vec::new(),
            art: Vec::new(),
            art_run: ArtRun::default(),
            layers: Vec::new(),
            cells: Vec::new(),
            warnings: Vec::new(),
            next_label: 0,
            next_region: 0,
            names: HashSet::new(),
            case_depth: 0,
            in_hover: false,
        }
    }

    /// The text font `style` draws with, or `None` for vanilla glyphs.
    fn text_font(&self, style: &TextStyle) -> Result<Option<&'a TextFont>> {
        let Some(name) = style.font.as_deref() else {
            return Ok(None);
        };
        self.fonts.get(name).map(Some).ok_or_else(|| self.target.layout_err(format!("unknown font `{name}`")))
    }

    /// Visible ink width of `text` drawn with `style`.
    fn text_width(&self, text: &str, style: &TextStyle) -> Result<u32> {
        let font = self.text_font(style)?;
        let ink = |c| match font {
            Some(font) => font.glyph_width(c),
            None => vanilla::glyph_width(c),
        };
        // The gap after a glyph is part of its advance.
        let ink = |c| ink(c).or_else(|| self.advance(font, c).map(|advance| advance - 1));
        Ok(vanilla::visible_width(text, style.bold, |c| self.advance(font, c), ink))
    }

    /// Cursor advance of `c` drawn with `font`, or `None` when it has no glyph here. Hover text is drawn with the
    /// whole default font, and other text with the few of its characters the shifted fonts copy.
    fn advance(&self, font: Option<&TextFont>, c: char) -> Option<u32> {
        let known = font.map_or_else(|| vanilla::advance(c), |font| font.advance(c));
        if self.in_hover { known.or_else(|| vanilla::default_advance(c)) } else { known }
    }

    fn finish(self) -> Solved {
        Solved {
            draws: self.draws,
            slots: self.slots,
            sprite_slots: self.sprite_slots,
            regions: self.regions,
            items: self.items,
            collections: self.collections,
            inputs: self.inputs,
            switches: self.switches,
            art: self.art,
            layers: self.layers,
            cells: self.cells,
            warnings: self.warnings,
        }
    }

    /// Places `children` in the content box `content`.
    fn place_children(&mut self, children: &[Element], content: Rect) -> Result<()> {
        for child in children {
            self.place_in_box(child, content)?;
        }
        Ok(())
    }

    /// The bottom-right extent of `children` placed from the origin.
    fn children_extent(&self, children: &[Element]) -> Result<Size> {
        let mut extent = Size::new(0, 0);
        for child in children {
            let pos = pos_of(child).unwrap_or_default();
            let size = self.measure(child)?;
            extent.width = extent.width.max((pos.x + size.width as i32).max(0) as u32);
            extent.height = extent.height.max((pos.y + size.height as i32).max(0) as u32);
        }
        Ok(extent)
    }

    /// Place `el` with its box top-left at `origin`, emitting IR for it and its subtree.
    fn place(&mut self, el: &Element, origin: Point) -> Result<Size> {
        self.named(debug_name_of(el), |s| s.place_element(el, origin))
    }

    /// Runs `emit` for an element with `debug_name`: its errors name the element, and so do the text and sprite
    /// slots it emits that no nested element named.
    fn named<R>(&mut self, debug_name: Option<&str>, emit: impl FnOnce(&mut Self) -> Result<R>) -> Result<R> {
        let starts = (self.slots.len(), self.sprite_slots.len());
        let out = emit(self).map_err(|error| error.with_debug_name(debug_name))?;
        if let Some(name) = debug_name {
            let sources = self.slots[starts.0..].iter_mut().map(|slot| &mut slot.source);
            let sprite_sources = self.sprite_slots[starts.1..].iter_mut().map(|slot| &mut slot.source);
            for source in sources.chain(sprite_sources) {
                source.get_or_insert_with(|| name.to_string());
            }
        }
        Ok(out)
    }

    fn place_element(&mut self, el: &Element, origin: Point) -> Result<Size> {
        match el {
            Element::Item { name, cells: Some(cells), .. } => {
                let slots = self.item_cell(name, cells, origin)?;
                self.place_item(name, slots)
            }
            Element::Collection { name, cells: Some(cells), frame, selected_sprite, action, .. } => {
                let slots = self.collection_cells(name, cells, origin)?;
                self.place_collection(name, slots, frame.as_deref(), selected_sprite.clone(), *action)
            }
            Element::Item { name, slots, pattern, .. } => {
                self.require_inventory(name)?;
                let slots = self.resolve_required_slots(name, slots.as_ref(), pattern.as_ref())?;
                self.place_item(name, slots)
            }
            Element::Collection { name, slots, pattern, frame, selected_sprite, action, .. } => {
                self.require_inventory(name)?;
                let slots = self.resolve_required_slots(name, slots.as_ref(), pattern.as_ref())?;
                self.place_collection(name, slots, frame.as_deref(), selected_sprite.clone(), *action)
            }
            Element::Region(region) => {
                let size = region.size.ok_or_else(|| {
                    self.target.layout_err("a region without `width` and `height` must fill a box or section area")
                })?;
                self.place_region(region, Rect::from_parts(origin, size), None)?;
                Ok(size)
            }
            Element::AnvilInput { name, initial, item_model, .. } => {
                self.place_anvil_input(name, initial, item_model.as_deref())
            }
            Element::Sprite { name, tint, .. } => Ok(self.emit_sprite(name, origin, tint.as_ref())?.size()),
            Element::SpriteSlot { name, size, align, tint, .. } => {
                self.place_sprite_slot(name, Rect::from_parts(origin, *size), *align, tint.clone())
            }
            Element::Bar(bar) => self.place_bar(bar, Rect::from_parts(origin, bar.size)),
            Element::Label { text, width, style, .. } => self.place_label(text, *width, style, origin),
            Element::Slot { name, width, style, fit, .. } => self.place_slot(name, *width, style, *fit, origin),
            Element::Flex(node) => self.place_flex(node, origin, None),
            Element::Section(section) => self.place_section(section),
            Element::Switch(switch) => self.place_switch(switch, origin, None),
        }
    }
}

#[cfg(test)]
mod tests;
