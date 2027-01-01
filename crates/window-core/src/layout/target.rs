use crate::dialog;
use crate::error::Error;
use crate::geometry::{Point, Rect, Size};
use crate::surface::ContainerKind;

/// The window or HUD being laid out: its bounds, capabilities, and error wording.
pub(super) trait LayoutTarget {
    fn name(&self) -> &str;
    fn kind(&self) -> &'static str;
    fn bounds(&self) -> Rect;
    fn visual_bounds(&self) -> Rect;
    fn min_text_y(&self) -> i32;
    fn allows_interaction(&self) -> bool;
    fn allows_sprite_slots(&self) -> bool;
    fn container_kind(&self) -> Option<ContainerKind>;
    fn duplicate_namespace(&self) -> &'static str;

    /// Whether items and regions get cells of their own instead of inventory slots.
    fn has_cells(&self) -> bool {
        false
    }

    /// Whether anything drawn outside the bounds breaks the surface, instead of overhanging it.
    fn clips(&self) -> bool {
        false
    }

    fn layout_err(&self, message: impl Into<String>) -> Error {
        Error::Layout { window: self.name().to_string(), message: message.into() }
    }

    fn missing_texture_err(&self, texture: &str, referenced_by: &str) -> Error {
        Error::Validation(format!(
            "missing texture `{texture}` referenced by {referenced_by} in {} `{}`",
            self.kind(),
            self.name()
        ))
    }

    fn frame_too_small_err(&self, frame: &str, texture: &str, size: Size, min_w: u32, min_h: u32) -> Error {
        Error::Validation(format!(
            "frame `{frame}` texture `{texture}` is {}x{}, too small for its insets \
             (need at least {min_w}x{min_h}) in {} `{}`",
            size.width,
            size.height,
            self.kind(),
            self.name()
        ))
    }

    fn overflow_warning(&self, rect: Rect, what: &str) -> String {
        let bounds = self.visual_bounds();
        format!(
            "{} `{}`: {what} draw {rect:?} extends outside the {}x{} visual {} rect",
            self.kind(),
            self.name(),
            bounds.width,
            bounds.height,
            self.bounds_label()
        )
    }

    fn outside_err(&self, rect: Rect, what: &str) -> Error {
        let bounds = self.bounds();
        self.layout_err(format!(
            "{what} rect {rect:?} is outside the {}x{} {} rect",
            bounds.width,
            bounds.height,
            self.bounds_label()
        ))
    }

    fn text_limit_err(&self, kind: &str, name: &str, y: i32) -> Error {
        self.layout_err(format!(
            "{kind} `{name}` y={y} is above the minimum {} text y of {} \
             (shifted-font ascent limit: y must be >= {})",
            self.kind(),
            self.min_text_y(),
            self.min_text_y()
        ))
    }

    fn interaction_err(&self, name: &str) -> Error {
        self.layout_err(format!("{} `{}` cannot contain interactive element `{name}`", self.kind(), self.name()))
    }

    fn sprite_slot_err(&self, name: &str) -> Error {
        self.layout_err(format!("{} `{}` cannot contain runtime sprite slot `{name}`", self.kind(), self.name()))
    }

    fn inventory_err(&self, name: &str) -> Error {
        self.layout_err(format!(
            "{} `{}` has no inventory slots for inventory element `{name}`",
            self.kind(),
            self.name()
        ))
    }

    fn section_err(&self, section: &str) -> Error {
        self.layout_err(format!("{section} sections are only available in container windows"))
    }

    fn slot_pattern_err(&self, name: &str) -> Error {
        self.layout_err(format!("{} `{}` cannot contain slot pattern element `{name}`", self.kind(), self.name()))
    }

    fn bounds_label(&self) -> &'static str {
        match self.kind() {
            "window" => "GUI",
            "hud" => "HUD",
            "fullscreen" | "dialog" => "canvas",
            _ => "layout",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct WindowTarget<'a> {
    pub(super) name: &'a str,
    pub(super) container: ContainerKind,
    pub(super) bounds: Rect,
    pub(super) visual_bounds: Rect,
    pub(super) title_origin: Point,
}

impl LayoutTarget for WindowTarget<'_> {
    fn name(&self) -> &str {
        self.name
    }

    fn kind(&self) -> &'static str {
        "window"
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn visual_bounds(&self) -> Rect {
        self.visual_bounds
    }

    fn min_text_y(&self) -> i32 {
        self.title_origin.y - 1
    }

    fn allows_interaction(&self) -> bool {
        true
    }

    fn allows_sprite_slots(&self) -> bool {
        true
    }

    fn container_kind(&self) -> Option<ContainerKind> {
        Some(self.container)
    }

    fn duplicate_namespace(&self) -> &'static str {
        "slot/sprite/button/label names share one namespace"
    }
}

#[derive(Clone, Copy)]
pub(super) struct HudTarget<'a> {
    pub(super) name: &'a str,
    pub(super) bounds: Rect,
    pub(super) visual_bounds: Rect,
}

impl LayoutTarget for HudTarget<'_> {
    fn name(&self) -> &str {
        self.name
    }

    fn kind(&self) -> &'static str {
        "hud"
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn visual_bounds(&self) -> Rect {
        self.visual_bounds
    }

    fn min_text_y(&self) -> i32 {
        -1
    }

    fn allows_interaction(&self) -> bool {
        false
    }

    fn allows_sprite_slots(&self) -> bool {
        false
    }

    fn container_kind(&self) -> Option<ContainerKind> {
        None
    }

    fn duplicate_namespace(&self) -> &'static str {
        "slot/label names share one namespace"
    }
}

/// A full-screen window: the fixed canvas, with clickable regions but no inventory slots.
#[derive(Clone, Copy)]
pub(super) struct FullscreenTarget<'a> {
    pub(super) name: &'a str,
    pub(super) bounds: Rect,
}

impl LayoutTarget for FullscreenTarget<'_> {
    fn name(&self) -> &str {
        self.name
    }

    fn kind(&self) -> &'static str {
        "fullscreen"
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn visual_bounds(&self) -> Rect {
        self.bounds
    }

    fn min_text_y(&self) -> i32 {
        -1
    }

    fn allows_interaction(&self) -> bool {
        true
    }

    fn allows_sprite_slots(&self) -> bool {
        false
    }

    fn container_kind(&self) -> Option<ContainerKind> {
        None
    }

    fn duplicate_namespace(&self) -> &'static str {
        "slot/region/label names share one namespace"
    }

    fn sprite_slot_err(&self, name: &str) -> Error {
        self.layout_err(format!(
            "fullscreen `{}` cannot contain runtime sprite slot `{name}`: full-screen windows draw no runtime \
             sprites; switch between static images with a `<Switch>` instead",
            self.name
        ))
    }

    fn inventory_err(&self, name: &str) -> Error {
        self.layout_err(format!(
            "fullscreen `{}` cannot contain inventory element `{name}`: real items need inventory slots, which only \
             container windows have; draw item art with an image instead",
            self.name
        ))
    }
}

/// What of a dialog is laid out.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DialogPart {
    /// The fixed canvas, whose items and regions are cells placed anywhere on it.
    Canvas,
    /// The strip of the title.
    Header,
    /// The strip of the exit button.
    Footer,
}

/// A dialog, of which one part after the other is laid out.
#[derive(Clone, Copy)]
pub(super) struct DialogTarget<'a> {
    pub(super) name: &'a str,
    pub(super) part: DialogPart,
}

impl DialogTarget<'_> {
    fn no_slots_err(&self, what: &str, instead: &str) -> Error {
        self.layout_err(format!("{what} in dialog `{}`: dialogs have no inventory slots. {instead}", self.name))
    }
}

impl LayoutTarget for DialogTarget<'_> {
    fn name(&self) -> &str {
        self.name
    }

    fn kind(&self) -> &'static str {
        "dialog"
    }

    fn bounds(&self) -> Rect {
        match self.part {
            DialogPart::Canvas => Rect::from_parts(Point::new(0, 0), dialog::CANVAS),
            DialogPart::Header => dialog::HEADER,
            DialogPart::Footer => dialog::FOOTER,
        }
    }

    fn visual_bounds(&self) -> Rect {
        self.bounds()
    }

    fn min_text_y(&self) -> i32 {
        let origin = match self.part {
            DialogPart::Canvas => dialog::TOP.origin,
            DialogPart::Header => dialog::HEADER_ORIGIN,
            DialogPart::Footer => dialog::FOOTER_ORIGIN,
        };
        origin.y - 1
    }

    fn allows_interaction(&self) -> bool {
        self.part == DialogPart::Canvas
    }

    fn allows_sprite_slots(&self) -> bool {
        true
    }

    fn container_kind(&self) -> Option<ContainerKind> {
        None
    }

    fn duplicate_namespace(&self) -> &'static str {
        "slot/sprite/button/label names share one namespace"
    }

    fn has_cells(&self) -> bool {
        self.part == DialogPart::Canvas
    }

    fn clips(&self) -> bool {
        true
    }

    fn interaction_err(&self, name: &str) -> Error {
        let (part, why) = match self.part {
            DialogPart::Header => ("header", "the client takes no clicks there"),
            _ => ("footer", "the footer is one button, and any click on it closes the dialog"),
        };
        self.layout_err(format!(
            "`{name}` in the {part} of dialog `{}`: {why}. Put it in the dialog instead",
            self.name
        ))
    }

    fn inventory_err(&self, name: &str) -> Error {
        self.no_slots_err(
            &format!("`{name}`"),
            "List the item `models` it can show, and place it with a `<Box>` instead of `slots` or `pattern`",
        )
    }

    fn section_err(&self, section: &str) -> Error {
        self.no_slots_err(&format!("{section} section"), "Use `<Box>` instead")
    }
}
