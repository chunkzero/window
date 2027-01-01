use super::{ColorDto, ElementDto};
use crate::authoring::parse::reject_unexpected_fields;
use crate::authoring::patterns::parse_slot_refs;
use crate::authoring::tooltip::TooltipDto;
use crate::geometry::{Point, Size};
use crate::inventory::{InventorySlotRef, SlotPattern, SlotRectClaim};
use crate::ir::{Align, Rgb, Tooltip};
use crate::model::{Cells, TextFit, TextStyle, Tint};
use crate::{Error, Result, text_font};

const SPRITE_FIELDS: &[&str] = &["type", "art", "tint", "x", "y", "debug_name"];
const SPRITE_SLOT_FIELDS: &[&str] = &["type", "handle", "tint", "x", "y", "width", "height", "align", "debug_name"];
const BAR_FIELDS: &[&str] = &["type", "handle", "fill", "track", "tint", "x", "y", "width", "height", "debug_name"];
const ITEM_FIELDS: &[&str] = &["type", "handle", "slots", "pattern", "transform", "size", "models", "debug_name"];
const COLLECTION_FIELDS: &[&str] = &[
    "type",
    "handle",
    "frame",
    "selected_sprite",
    "slots",
    "pattern",
    "transform",
    "action",
    "columns",
    "rows",
    "size",
    "gap",
    "models",
    "debug_name",
];
const ANVIL_INPUT_FIELDS: &[&str] = &["type", "handle", "initial", "item_model", "debug_name"];
const LABEL_FIELDS: &[&str] = &[
    "type",
    "text",
    "x",
    "y",
    "width",
    "align",
    "color",
    "shadow",
    "bold",
    "italic",
    "underlined",
    "strikethrough",
    "obfuscated",
    "font",
    "small_caps",
    "debug_name",
];
const FLEX_FIELDS: &[&str] = &["type", "x", "y", "frame", "tint", "style", "children", "debug_name"];
const SWITCH_FIELDS: &[&str] = &["type", "handle", "x", "y", "children", "debug_name"];
const CASE_FIELDS: &[&str] = &["type", "value", "frame", "tint", "style", "children", "debug_name"];
const SECTION_FIELDS: &[&str] = &["type", "section", "frame", "outset", "claim", "flow", "children", "debug_name"];
const REGION_FIELDS: &[&str] =
    &["type", "on_click", "tooltip", "tooltip_font", "hover", "item_model", "width", "height", "debug_name"];
const SLOT_FIELDS: &[&str] = &[
    "type",
    "handle",
    "width",
    "x",
    "y",
    "align",
    "color",
    "shadow",
    "bold",
    "italic",
    "underlined",
    "strikethrough",
    "obfuscated",
    "font",
    "small_caps",
    "overflow",
    "lines",
    "line_height",
    "debug_name",
];
/// Tallest box a wrapped text slot may span, in pixels.
const MAX_TEXT_HEIGHT: u32 = 1024;
/// The most columns or rows of cells in a dialog, and the largest cell size and gap in pixels. All are beyond its canvas.
const MAX_CELL_SIZE: u32 = 512;
const FIT_FIELDS: &[&str] = &["overflow", "lines", "line_height"];

fn allowed_fields(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "sprite" => SPRITE_FIELDS,
        "sprite_slot" => SPRITE_SLOT_FIELDS,
        "bar" => BAR_FIELDS,
        "item" => ITEM_FIELDS,
        "collection" => COLLECTION_FIELDS,
        "anvil_input" => ANVIL_INPUT_FIELDS,
        "label" => LABEL_FIELDS,
        "slot" => SLOT_FIELDS,
        "flex" => FLEX_FIELDS,
        "section" => SECTION_FIELDS,
        "switch" => SWITCH_FIELDS,
        "case" => CASE_FIELDS,
        "region" => REGION_FIELDS,
        _ => return None,
    })
}

impl ElementDto {
    pub(super) fn validate_fields(&self) -> Result<()> {
        let Some(allowed) = allowed_fields(&self.kind) else {
            return Ok(());
        };
        let mut fields = self.fields.clone();
        fields.remove("layout");
        if self.kind == "label"
            && let Some(field) = FIT_FIELDS.iter().find(|field| fields.contains(**field))
        {
            return Err(Error::Validation(format!(
                "label element does not accept `{field}`: static labels are fixed at compile time, so only bound \
                 (dynamic) text slots fit their content at runtime"
            )));
        }
        reject_unexpected_fields(&fields, allowed, &format!("{} element", self.kind))
    }

    pub(super) fn required(&self, field: &str) -> Result<String> {
        match field {
            "art" => self.art.as_ref().map(|art| art.name()).transpose()?,
            "text" => self.text.clone(),
            "value" => self.value.clone(),
            _ => None,
        }
        .ok_or_else(|| Error::Validation(format!("{} element requires `{field}`", self.kind)))
    }

    /// The entry name of an element that renders or receives a handle.
    pub(super) fn entry(&self) -> Result<String> {
        self.name.clone().ok_or_else(|| Error::Validation(format!("{} element requires a `handle`", self.kind)))
    }

    fn required_u32(&self, field: &str) -> Result<u32> {
        match field {
            "width" => self.width,
            "height" => self.height,
            _ => None,
        }
        .ok_or_else(|| Error::Validation(format!("{} element requires `{field}`", self.kind)))
    }

    pub(super) fn pos(&self) -> Result<Option<Point>> {
        match (self.x, self.y) {
            (Some(x), Some(y)) => Ok(Some(Point::new(x, y))),
            (None, None) => Ok(None),
            _ => Err(Error::Validation(format!("{} element must set both `x` and `y`, or neither", self.kind))),
        }
    }

    pub(super) fn size(&self) -> Result<Size> {
        Ok(Size::new(self.required_u32("width")?, self.required_u32("height")?))
    }

    pub(super) fn optional_size(&self) -> Result<Option<Size>> {
        match (self.width, self.height) {
            (Some(width), Some(height)) => Ok(Some(Size::new(width, height))),
            (None, None) => Ok(None),
            _ => {
                Err(Error::Validation(format!("{} element must set both `width` and `height`, or neither", self.kind)))
            }
        }
    }

    pub(super) fn text_style(&self) -> Result<TextStyle> {
        let align = self.text_align()?;
        let (color, tint) = match &self.color {
            Some(ColorDto::Hex(color)) => (self.hex(color, "color")?, None),
            Some(ColorDto::Tint(tint)) => {
                (tint.first_color().unwrap_or(Rgb::DEFAULT_TEXT), Some(tint.id().to_string()))
            }
            None => (Rgb::DEFAULT_TEXT, None),
        };
        let font = match (&self.font, self.small_caps) {
            (Some(_), true) => {
                return Err(Error::Validation(format!("{} element sets both `font` and `small_caps`", self.kind)));
            }
            (Some(font), false) => Some(font.clone()),
            (None, small_caps) => small_caps.then(|| text_font::SMALL_CAPS.to_string()),
        };
        Ok(TextStyle {
            align,
            color,
            shadow: self.shadow,
            bold: self.bold,
            italic: self.italic,
            underlined: self.underlined,
            strikethrough: self.strikethrough,
            obfuscated: self.obfuscated,
            font,
            tint,
        })
    }

    /// The color the element's art is multiplied by.
    pub(super) fn tint(&self) -> Result<Option<Tint>> {
        Ok(match &self.tint {
            Some(ColorDto::Hex(color)) => Some(Tint::Color(self.hex(color, "tint")?)),
            Some(ColorDto::Tint(tint)) => Some(Tint::Palette(tint.id().to_string())),
            None => None,
        })
    }

    /// The tint of a box's frame.
    pub(super) fn frame_tint(&self) -> Result<Option<Tint>> {
        if self.tint.is_some() && self.frame.is_none() {
            return Err(Error::Validation(format!("{} element sets `tint` without a `frame` to tint", self.kind)));
        }
        self.tint()
    }

    /// The tint handle coloring a sprite the runtime chooses.
    pub(super) fn palette_tint(&self) -> Result<Option<String>> {
        match self.tint()? {
            Some(Tint::Color(_)) => Err(Error::Validation(format!(
                "{} element takes a `tint(...)` handle; a fixed color is not supported on a bound image",
                self.kind
            ))),
            Some(Tint::Palette(tint)) => Ok(Some(tint)),
            None => Ok(None),
        }
    }

    fn hex(&self, color: &str, field: &str) -> Result<Rgb> {
        Rgb::parse_hex(color).ok_or_else(|| {
            Error::Validation(format!("{} element has invalid {field} `{color}`; expected #rrggbb", self.kind))
        })
    }

    pub(super) fn text_fit(&self) -> Result<TextFit> {
        let ellipsis = match self.overflow.as_deref() {
            None => false,
            Some("ellipsis") => true,
            Some(other) => {
                return Err(Error::Validation(format!(
                    "{} element has unknown overflow `{other}`; valid overflow: ellipsis",
                    self.kind
                )));
            }
        };
        let lines = self.lines.unwrap_or(1);
        if lines == 0 {
            return Err(Error::Validation(format!("{} element `lines` must be at least 1", self.kind)));
        }
        let line_height = match self.line_height {
            Some(_) if self.lines.is_none() => {
                return Err(Error::Validation(format!("{} element sets `line_height` without `lines`", self.kind)));
            }
            Some(0) => {
                return Err(Error::Validation(format!("{} element `line_height` must be at least 1", self.kind)));
            }
            Some(line_height) => line_height,
            None => TextFit::DEFAULT_LINE_HEIGHT,
        };
        let height = (lines - 1).checked_mul(line_height).and_then(|height| height.checked_add(8));
        if height.is_none_or(|height| height > MAX_TEXT_HEIGHT) {
            return Err(Error::Validation(format!(
                "{} element `lines` span more than {MAX_TEXT_HEIGHT} pixels",
                self.kind
            )));
        }
        Ok(TextFit { ellipsis: ellipsis || lines > 1, lines, line_height })
    }

    pub(super) fn text_align(&self) -> Result<Align> {
        match self.align.as_str() {
            "" | "left" => Ok(Align::Left),
            "center" => Ok(Align::Center),
            "right" => Ok(Align::Right),
            other => Err(Error::Validation(format!("{} element has unknown text align `{other}`", self.kind))),
        }
    }

    pub(super) fn slots(&self) -> Result<Option<Vec<InventorySlotRef>>> {
        self.slots.clone().map(parse_slot_refs).transpose()
    }

    pub(super) fn pattern(&self) -> Result<Option<SlotPattern>> {
        match (&self.pattern, &self.transform) {
            (Some(_), Some(_)) => {
                Err(Error::Validation(format!("{} element must set only one of `pattern` or `transform`", self.kind)))
            }
            (Some(pattern), None) => pattern.clone().into_pattern().map(Some),
            (None, Some(transform)) => transform.clone().into_rect_pattern().map(Some),
            (None, None) => Ok(None),
        }
    }

    /// The cells of an item or collection in a dialog, when it describes any.
    pub(super) fn cells(&self) -> Result<Option<Cells>> {
        let described = [self.size, self.gap, self.columns, self.rows].iter().any(Option::is_some);
        if !described && self.models.is_none() {
            return Ok(None);
        }
        let (columns, rows) = (self.columns.unwrap_or(1), self.rows.unwrap_or(1));
        let (size, gap) = (self.size.unwrap_or(16), self.gap.unwrap_or(0));
        if [columns, rows, size].contains(&0) || [columns, rows, size, gap].iter().any(|value| *value > MAX_CELL_SIZE) {
            return Err(Error::Validation(format!(
                "{} element has {columns}x{rows} cells of {size} px with a gap of {gap}; each may be at most \
                 {MAX_CELL_SIZE}, and only the gap may be 0",
                self.kind
            )));
        }
        let mut models: Vec<String> = Vec::new();
        for model in self.models.iter().flatten() {
            let id = item_model_id(model).ok_or_else(|| {
                Error::Validation(format!("{} element lists `{model}` in `models`, which is not an item id", self.kind))
            })?;
            if !models.contains(&id) {
                models.push(id);
            }
        }
        if models.is_empty() {
            return Err(Error::Validation(format!(
                "{} element lists no `models`: a dialog draws only the item models its pack was built with",
                self.kind
            )));
        }
        Ok(Some(Cells { columns, rows, size, gap, models }))
    }

    pub(super) fn claim(&self) -> Result<SlotRectClaim> {
        match self.claim.as_deref() {
            None | Some("") | Some("none") => Ok(SlotRectClaim::None),
            Some("all") => Ok(SlotRectClaim::All),
            Some("unowned") => Ok(SlotRectClaim::Unowned),
            Some(other) => Err(Error::Validation(format!(
                "{} element has unknown claim `{other}`; valid claims: none, all, unowned",
                self.kind
            ))),
        }
    }

    pub(super) fn tooltip(&self) -> Result<Option<Tooltip>> {
        Ok(self.tooltip.clone().map(TooltipDto::into_tooltip).transpose()?.flatten())
    }

    /// The entry of the handle supplying the tooltip.
    pub(super) fn live_tooltip(&self) -> Option<String> {
        match &self.tooltip {
            Some(TooltipDto::Live(handle)) => Some(handle.shared_entry()),
            _ => None,
        }
    }
}

/// `model` with its namespace, `minecraft` by default, or `None` when it is not a resource id.
fn item_model_id(model: &str) -> Option<String> {
    let (namespace, path) = model.split_once(':').unwrap_or(("minecraft", model));
    let valid = |part: &str, extra: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-.".contains(c) || extra.contains(c))
    };
    (valid(namespace, "") && valid(path, "/")).then(|| format!("{namespace}:{path}"))
}
