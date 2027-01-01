//! Layout intermediate representation — the pinned seam between the
//! frontend (authoring + layout) and the backend (compose + font + bake +
//! manifest).
//!
//! Everything here is fully resolved: absolute GUI-space rects and concrete
//! texture paths.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::dialog;
use crate::geometry::{Insets, Point, Rect};
use crate::inventory::InventorySlotRef;
use crate::model::{GeneratedStyle, TextFit};
use crate::surface::Surface;

/// Horizontal text alignment within a slot's reserved width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    /// Anchor to the left edge.
    #[default]
    Left,
    /// Center within the reserved width.
    Center,
    /// Anchor to the right edge.
    Right,
}

/// Server/client channel a HUD is sent through before any optional shader
/// relocation. These are deliberately the vanilla surfaces that work without
/// core shaders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HudChannel {
    /// `Player#sendActionBar` / action-bar packets.
    #[default]
    ActionBar,
    /// Adventure bossbar name text.
    BossBar,
    /// Scoreboard sidebar title/lines.
    Sidebar,
}

impl HudChannel {
    /// Stable id used in authoring and the manifest.
    pub const fn id(self) -> &'static str {
        match self {
            HudChannel::ActionBar => "actionbar",
            HudChannel::BossBar => "bossbar",
            HudChannel::Sidebar => "sidebar",
        }
    }
}

/// How a full-screen window's cursor follows the player's mouse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FullscreenMode {
    /// The camera stays on the player, and the text shader reads the cursor from the camera rotation every frame.
    #[default]
    Unlocked,
    /// The view is locked by spectating a fixed entity while the player rides a client-steered horse, whose
    /// armour the entity shader reads the cursor from.
    #[serde(rename = "locked")]
    Horse,
}

impl FullscreenMode {
    /// Stable id used in authoring and the manifest.
    pub const fn id(self) -> &'static str {
        match self {
            FullscreenMode::Unlocked => "unlocked",
            FullscreenMode::Horse => "locked",
        }
    }
}

/// Optional core-shader relocation settings for a HUD.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudShader {
    /// Source surface top y-offset from the bottom of the GUI, in GUI pixels.
    /// The generated shader moves text vertices in this source surface band.
    pub source_bottom: i32,
    /// Normalized target origin in GUI space: 0.0 = left, 1.0 = right.
    pub origin_x: f32,
    /// Normalized target origin in GUI space: 0.0 = top, 1.0 = bottom.
    pub origin_y: f32,
    /// Normalized point inside the HUD surface placed on the target origin.
    pub anchor_x: f32,
    /// Normalized point inside the HUD surface placed on the target origin.
    pub anchor_y: f32,
    /// X nudge from the normalized target origin, in GUI pixels.
    pub offset_x: i32,
    /// Y nudge from the normalized target origin, in GUI pixels.
    pub offset_y: i32,
}

/// An sRGB color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rgb {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
}

impl Rgb {
    /// The vanilla inventory-title gray (`#404040`), the default text color.
    pub const DEFAULT_TEXT: Rgb = Rgb { r: 0x40, g: 0x40, b: 0x40 };

    /// Construct an RGB color.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Parse `#rrggbb` (case-insensitive).
    pub fn parse_hex(s: &str) -> Option<Self> {
        let hex = s.strip_prefix('#')?;
        if hex.len() != 6 {
            return None;
        }
        let v = u32::from_str_radix(hex, 16).ok()?;
        Some(Rgb { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8 })
    }

    /// Format as lowercase `#rrggbb`.
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// What fills the whole screen behind a full-screen canvas, letterbox included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Backdrop {
    /// The fill color.
    pub color: Rgb,
    /// The fill's opacity: 255 hides the world, and anything lower dims it.
    pub alpha: u8,
}

/// The runtime action closing the window. Action ids in the `window:` namespace are resolved by the runtime.
pub const CLOSE_ACTION: &str = "window:close";

/// Tooltip content for a region's hitbox item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tooltip {
    /// Tooltip title/name.
    pub title: String,
    /// Additional lore lines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
}

/// The invisible hitbox item a region fills its slots with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hitbox {
    /// Item model id, e.g. `example:gui/shop_button_active`; absent uses the pack's hitbox model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_model: Option<String>,
    /// Hover tooltip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<Tooltip>,
    /// The entry of the tooltip handle that supplies the tooltip at runtime, instead of `tooltip`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_tooltip: Option<String>,
    /// The font of tooltip text that names none: a text font's name in a layout, and a font id in the manifest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip_font: Option<String>,
}

/// A texture reference: the pack-source-relative path of a PNG.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextureKey(pub String);

/// One static drawing operation, in paint order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Draw {
    /// Stretch a 9-slice frame over `dest`.
    NineSlice {
        /// Source texture.
        texture: TextureKey,
        /// Fixed border widths within the source texture.
        insets: Insets,
        /// Destination rect in GUI space.
        dest: Rect,
    },
    /// Blit a whole texture at its intrinsic size.
    Sprite {
        /// Source texture.
        texture: TextureKey,
        /// Destination rect in GUI space (size == intrinsic size).
        dest: Rect,
    },
    /// Render a generated style directly at `dest`.
    Generated {
        /// Procedural style to rasterize.
        style: GeneratedStyle,
        /// Destination rect in GUI space.
        dest: Rect,
    },
    /// Render `draw` with every pixel's color multiplied by `color`.
    Tinted {
        /// The draw to tint.
        draw: Box<Draw>,
        /// The color its pixels are multiplied by.
        color: Rgb,
    },
}

impl Draw {
    /// The destination rect of this draw.
    pub fn dest(&self) -> &Rect {
        match self {
            Draw::NineSlice { dest, .. } | Draw::Sprite { dest, .. } | Draw::Generated { dest, .. } => dest,
            Draw::Tinted { draw, .. } => draw.dest(),
        }
    }

    /// The source texture of this draw, when it is bitmap-backed.
    pub fn texture(&self) -> Option<&TextureKey> {
        match self {
            Draw::NineSlice { texture, .. } | Draw::Sprite { texture, .. } => Some(texture),
            Draw::Generated { .. } => None,
            Draw::Tinted { draw, .. } => draw.texture(),
        }
    }
}

/// A positioned text region: a dynamic slot, or a static label
/// (`text == Some(_)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotIr {
    /// Unique name within the window. Static labels get generated names
    /// (`label_0`, `label_1`, … in document order).
    pub name: String,
    /// `Some` for static labels; `None` for dynamic slots.
    pub text: Option<String>,
    /// Reserved text rect; 8px tall (one vanilla text line) unless `fit` wraps onto more lines.
    pub rect: Rect,
    /// Horizontal alignment within `rect`.
    pub align: Align,
    /// Text color.
    pub color: Rgb,
    /// Whether the text renders with a shadow.
    pub shadow: bool,
    /// Whether the text renders bold.
    pub bold: bool,
    /// Whether the text renders italic.
    pub italic: bool,
    /// Whether the text renders underlined.
    pub underlined: bool,
    /// Whether the text renders with strikethrough.
    pub strikethrough: bool,
    /// Whether the text renders obfuscated.
    pub obfuscated: bool,
    /// The text font to draw with, or `None` for vanilla glyphs.
    pub font: Option<String>,
    /// Runtime fitting of overflowing content; the default for static labels.
    pub fit: TextFit,
    /// The tint handle whose current palette color replaces `color`.
    pub tint: Option<String>,
    /// The `debug_name` of the nearest authored element this slot comes from.
    pub source: Option<String>,
}

/// What a typed handle declares: a value Kotlin computes, runtime state the UI owns, or an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandleKind {
    /// A Boolean computed by Kotlin.
    Flag,
    /// A Boolean the UI owns as runtime state.
    Toggle,
    /// One of `values`, computed by Kotlin.
    Value,
    /// One of `values`, owned by the UI as runtime state.
    Selection,
    /// Dynamic text.
    Text,
    /// A runtime sprite.
    Sprite,
    /// An inventory item.
    Items,
    /// A collection of inventory items, one per cell.
    Collection,
    /// A click handled by Kotlin.
    Action,
    /// A native anvil text input.
    Input,
    /// A runtime action such as `window:close`; it has no Kotlin member.
    Builtin,
    /// One of `values`, computed by Kotlin, naming the palette color tinted art and text take.
    Tint,
    /// A number from 0 to 1, computed by Kotlin: how much of a bar is filled.
    Fraction,
    /// A region's tooltip, computed by Kotlin: a title and lines, or none.
    Tooltip,
    /// The web page a region's clicks open, computed by Kotlin: a URL, or none.
    Link,
}

impl HandleKind {
    /// The authored name of this kind.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Flag => "flag",
            Self::Toggle => "toggle",
            Self::Value => "value",
            Self::Selection => "selection",
            Self::Text => "text",
            Self::Sprite => "sprite",
            Self::Items => "items",
            Self::Collection => "collection",
            Self::Action => "action",
            Self::Input => "input",
            Self::Builtin => "builtin",
            Self::Tint => "tint",
            Self::Fraction => "fraction",
            Self::Tooltip => "tooltip",
            Self::Link => "link",
        }
    }
}

/// How an element uses a handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandleRole {
    /// Renders a dynamic text slot.
    Slot,
    /// Renders a runtime sprite slot.
    SpriteSlot,
    /// Renders an inventory item region.
    Item,
    /// Supplies a collection's cells.
    Collection,
    /// Receives an anvil input's value.
    Input,
    /// Selects a switch case.
    Switch,
    /// Handles a region's clicks.
    Click,
    /// Colors tinted art and text.
    Tint,
    /// Fills a bar.
    Bar,
    /// Supplies the tooltip of regions.
    Tooltip,
    /// Supplies the web page a region's clicks open.
    Link,
}

/// One element's use of a handle, bound to the manifest entry `entry`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct HandleUse {
    /// How the entry uses the handle.
    pub role: HandleRole,
    /// The manifest entry key: a slot, sprite slot, item, collection, input, switch, region action or
    /// link, or live tooltip.
    pub entry: String,
    /// The index read from an indexed handle; empty otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<u32>,
    /// The value a switch condition compares with (`is`), or a click assigns (`set`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// A typed handle a surface uses, with every use the surface makes of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handle {
    /// What the handle declares.
    pub kind: HandleKind,
    /// The values of a value or selection handle, or the names of a tint's palette, in declaration order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,
    /// The `#rrggbb` color of each of a tint's `values`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<String>,
    /// Extent of each index dimension of an indexed handle: empty, one, or two values.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shape: Vec<u32>,
    /// The initial value of UI-owned state: `true`/`false` for a toggle, a value for a selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<String>,
    /// Whether a collection marks a selected cell.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub selectable: bool,
    /// The catalog sprites a sprite handle may show; empty for any catalog sprite.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<String>,
    /// Every use, in authoring order.
    pub uses: Vec<HandleUse>,
}

impl Handle {
    /// Whether `other` declares the same handle, ignoring uses.
    pub fn same_declaration(&self, other: &Handle) -> bool {
        self.kind == other.kind
            && self.values == other.values
            && self.colors == other.colors
            && self.shape == other.shape
            && self.initial == other.initial
            && self.selectable == other.selectable
            && self.only == other.only
    }
}

/// The entry name of a use of handle `id` at index `at`, such as `power[3]` or `strokes[2][4]`. Handle ids cannot
/// contain brackets, so entry names never collide with them.
pub fn indexed_entry(id: &str, at: &[u32]) -> String {
    at.iter().fold(id.to_string(), |name, i| format!("{name}[{i}]"))
}

/// The catalog sprites the dynamic sprite slot `slot` can show: its handle's `only`, or empty for any catalog sprite
/// (also when no handle drives it).
pub fn sprite_slot_only<'a>(handles: &'a BTreeMap<String, Handle>, slot: &str) -> &'a [String] {
    handles
        .values()
        .find(|handle| handle.uses.iter().any(|u| u.role == HandleRole::SpriteSlot && u.entry == slot))
        .map_or(&[], |handle| &handle.only)
}

/// The palette of tint handle `id`: each name with its color, in declaration order. Empty when `handles` declares
/// no such tint.
pub fn tint_palette(handles: &BTreeMap<String, Handle>, id: &str) -> Vec<(String, Rgb)> {
    let Some(handle) = handles.get(id).filter(|handle| handle.kind == HandleKind::Tint) else {
        return Vec::new();
    };
    let entries = handle.values.iter().zip(&handle.colors);
    entries.filter_map(|(name, color)| Some((name.clone(), Rgb::parse_hex(color)?))).collect()
}

/// Every tint palette `handles` declares, as `tint id -> name -> #rrggbb`.
pub fn tint_palettes(handles: &BTreeMap<String, Handle>) -> BTreeMap<String, BTreeMap<String, String>> {
    let tints = handles.iter().filter(|(_, handle)| handle.kind == HandleKind::Tint);
    tints
        .map(|(id, _)| {
            let palette = tint_palette(handles, id);
            (id.clone(), palette.into_iter().map(|(name, color)| (name, color.to_hex())).collect())
        })
        .collect()
}

/// A runtime-positioned sprite region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpriteSlotIr {
    /// Unique name within the window.
    pub name: String,
    /// Reserved sprite rect in GUI space.
    pub rect: Rect,
    /// Horizontal alignment within `rect`.
    pub align: Align,
    /// The tint handle whose current palette color the sprite is multiplied by.
    pub tint: Option<String>,
    /// The `debug_name` of the nearest authored element this sprite slot comes from.
    pub source: Option<String>,
}

/// What a region draws over itself while one of its slots is hovered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HoverIr {
    None,
    /// The generated 1px white outline of the region's rect.
    Outline,
    /// Authored art.
    Art {
        /// The art's interned name under `frame/` or `image/`, the table it is interned in.
        name: String,
        /// The art at its place in GUI space, which may extend past the region; [`Draw::Tinted`] when it is tinted.
        draw: Draw,
    },
    /// Laid-out elements. The text, switches, and art layers they emit are among the window's own, and those of a
    /// switch case that holds the region are listed in that case.
    Content {
        /// Static draws in paint order, below [`Self::Content::layers`].
        draws: Vec<Draw>,
        /// Runtime layers in authored tree order, kept out of the window's [`LaidOutWindow::layers`].
        layers: Vec<Layer>,
    },
}

/// An inventory region: slots it claims and fills with its hitbox item, and the action its clicks name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionIr {
    /// Unique region key within the window.
    pub name: String,
    /// Region rect in GUI space.
    pub rect: Rect,
    /// Explicit backing inventory slots, if authored. `None` means derive from the rect.
    pub slots: Option<Vec<InventorySlotRef>>,
    /// Whether the region claims only the slots no other control owns, after every other claim.
    pub unowned: bool,
    /// The action id a click names; `None` for a hover-only or claim-only region.
    pub action: Option<String>,
    /// The runtime action, such as `window:close`, run when no handler is bound to [`Self::action`].
    pub default_action: Option<String>,
    /// The binding supplying the web page a click opens, instead of [`Self::action`].
    pub link: Option<String>,
    /// The hitbox item filling the region's slots; `None` leaves them empty.
    pub hitbox: Option<Hitbox>,
    /// The authored `hover`: what the region draws while hovered. `None` outlines a region with an action
    /// or link.
    pub hover: Option<HoverIr>,
    /// The authored element this region comes from, such as ``region `buy` ``.
    pub source: String,
}

/// A dynamic inventory item region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemIr {
    /// Unique name within the window.
    pub name: String,
    /// Backing inventory slots populated by the runtime.
    pub slots: Vec<InventorySlotRef>,
}

/// A dynamic repeated inventory item region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectionIr {
    /// Unique name within the window.
    pub name: String,
    /// Backing inventory slots, one cell per slot in authoring order.
    pub slots: Vec<InventorySlotRef>,
    /// Sprite drawn over the selected cell's 18x18 box, if any.
    pub selected_sprite: Option<String>,
    /// Whether codegen/runtime should expect a click handler.
    pub action: bool,
}

/// A native anvil text-input binding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnvilInputIr {
    /// Unique input name within the window.
    pub name: String,
    /// Initial text placed into the vanilla rename field.
    pub initial: String,
    /// Optional item model used by the input-slot seed item.
    pub item_model: Option<String>,
}

/// Art the runtime draws as its own glyphs, at its place among the runtime layers: tinted art, the untinted art
/// authored over it, and the fill of a bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtIr {
    /// Unique name within the surface, `art/N` in document order.
    pub name: String,
    /// Draws in paint order.
    pub draws: Vec<Draw>,
    /// The tint handle whose current palette color the glyph is multiplied by; `None` draws it as authored.
    pub tint: Option<String>,
    /// The entry whose fraction decides how many of the art's columns are drawn, counted from its left edge;
    /// `None` draws them all.
    pub bar: Option<String>,
}

/// The columns a bar of `width` columns draws at `fraction`: the nearest whole column, with `fraction` clamped to
/// 0 through 1. Computed in single precision, as the runtime does.
pub fn bar_columns(fraction: f64, width: u32) -> u32 {
    ((fraction as f32).clamp(0.0, 1.0) * width as f32).round() as u32
}

/// A runtime-selected group of cases, of which at most one is active.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitchIr {
    /// Unique switch key: the entry name of the handle use selecting its case.
    pub name: String,
    /// The `debug_name` of the authored switch, for diagnostics.
    pub source: Option<String>,
    /// Cases in authoring order.
    pub cases: Vec<SwitchCaseIr>,
}

/// One case of a [`SwitchIr`]: everything drawn or claimed only while it is active.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SwitchCaseIr {
    /// Case value.
    pub value: String,
    /// Static draws of this case in paint order, kept out of the surface's static layer.
    pub draws: Vec<Draw>,
    /// Names of the text regions (labels and dynamic slots) directly inside this case.
    pub slots: Vec<String>,
    /// Names of the runtime sprite regions directly inside this case.
    pub sprite_slots: Vec<String>,
    /// Names of the inventory regions directly inside this case.
    pub regions: Vec<String>,
    /// Names of the switches directly inside this case.
    pub switches: Vec<String>,
    /// Names of the item regions directly inside this case.
    pub items: Vec<String>,
    /// Names of the collections directly inside this case.
    pub collections: Vec<String>,
    /// Names of the art layers directly inside this case.
    pub art: Vec<String>,
}

/// One runtime-drawn layer; a surface's layers compose in authored tree order above its static chrome.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "name", rename_all = "snake_case")]
pub enum Layer {
    /// A text slot or static label.
    Slot(String),
    /// A runtime sprite slot.
    SpriteSlot(String),
    /// The baked art of a switch's active case.
    Switch(String),
    /// A collection's selected-cell sprite.
    Collection(String),
    /// An art layer: tinted art, untinted art authored over it, or the fill of a bar.
    Art(String),
}

/// A fully laid-out window, ready for the backend.
#[derive(Clone, Debug)]
pub struct LaidOutWindow {
    /// Window name (manifest key).
    pub name: String,
    /// Target surface.
    pub surface: Surface,
    /// Static draws in paint order (back to front).
    pub draws: Vec<Draw>,
    /// Text regions (dynamic slots and static labels), document order.
    pub slots: Vec<SlotIr>,
    /// Runtime sprite regions, document order.
    pub sprite_slots: Vec<SpriteSlotIr>,
    /// Inventory regions, document order.
    pub regions: Vec<RegionIr>,
    /// Dynamic inventory item regions, document order.
    pub items: Vec<ItemIr>,
    /// Dynamic repeated inventory item regions, document order.
    pub collections: Vec<CollectionIr>,
    /// Native text inputs, document order. Anvil surfaces support one.
    pub inputs: Vec<AnvilInputIr>,
    /// Runtime-selected cases, document order.
    pub switches: Vec<SwitchIr>,
    /// Art layers, document order.
    pub art: Vec<ArtIr>,
    /// Runtime layers in authored tree order, without those of hovers and of a dialog's header and footer.
    pub layers: Vec<Layer>,
    /// The cells, header, and footer of a dialog.
    pub dialog: Option<DialogIr>,
    /// Typed handles by id.
    pub handles: BTreeMap<String, Handle>,
    /// Non-fatal findings to surface to the user (e.g. overlay overflow).
    pub warnings: Vec<String>,
}

impl LaidOutWindow {
    /// The GUI-space rect of the item in `slot`, which is a cell in a dialog. `None` when the window does not show it.
    pub fn slot_rect(&self, slot: InventorySlotRef) -> Option<Rect> {
        match &self.dialog {
            Some(dialog) => dialog.cells.get(slot.index as usize).map(|cell| cell.rect),
            None => self.surface.container()?.slot_ref_rect(slot),
        }
    }

    /// Where the text drawing `layer` starts.
    pub(crate) fn origin_of(&self, layer: &Layer) -> Point {
        let strip = self.dialog.as_ref().and_then(|dialog| {
            if dialog.header.layers.contains(layer) {
                return Some(dialog::HEADER_ORIGIN);
            }
            let footer = dialog.footer.as_ref()?;
            footer.layers.contains(layer).then_some(dialog::FOOTER_ORIGIN)
        });
        strip.unwrap_or_else(|| self.surface.title_origin())
    }
}

/// What a dialog has besides the contents of a window.
#[derive(Clone, Debug, Default)]
pub struct DialogIr {
    /// Every region, item, and collection cell, in document order. A cell's index is its container slot.
    pub cells: Vec<CellIr>,
    /// The elements of the title, which may be none.
    pub header: HeaderIr,
    /// The elements of the exit button, if it has any.
    pub footer: Option<FooterIr>,
}

/// A part of a dialog that holds a stack and takes clicks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellIr {
    /// The rect of its item, or of the region.
    pub rect: Rect,
    /// The rect that takes its clicks.
    pub hit: Rect,
    /// The item models it can show; none for a region, whose stack is never drawn.
    pub models: Vec<String>,
}

/// The elements of a dialog's title.
#[derive(Clone, Debug, Default)]
pub struct HeaderIr {
    /// Static draws in paint order.
    pub draws: Vec<Draw>,
    /// Runtime layers in authored tree order.
    pub layers: Vec<Layer>,
}

/// The elements of a dialog's exit button.
#[derive(Clone, Debug)]
pub struct FooterIr {
    /// The width of the button.
    pub width: u32,
    /// Static draws in paint order.
    pub draws: Vec<Draw>,
    /// Runtime layers in authored tree order.
    pub layers: Vec<Layer>,
}

/// The layers `regions` draw while hovered, instead of the window drawing them.
pub fn hover_layers(regions: &[RegionIr]) -> BTreeSet<&Layer> {
    let contents = regions.iter().filter_map(|region| match &region.hover {
        Some(HoverIr::Content { layers, .. }) => Some(layers),
        _ => None,
    });
    contents.flatten().collect()
}

/// A fully laid-out HUD, ready for the backend.
#[derive(Clone, Debug)]
pub struct LaidOutHud {
    /// HUD name (manifest key).
    pub name: String,
    /// Vanilla transport channel.
    pub channel: HudChannel,
    /// Fixed line/canvas width in GUI pixels. Runtime-composed HUD components
    /// always claim this width so actionbar/bossbar/sidebar centering remains
    /// stable across updates.
    pub width: u32,
    /// Informational canvas height in GUI pixels.
    pub height: u32,
    /// Optional shader relocation settings.
    pub shader: Option<HudShader>,
    /// Static draws in paint order (back to front).
    pub draws: Vec<Draw>,
    /// Text regions (dynamic slots and static labels), document order.
    pub slots: Vec<SlotIr>,
    /// Runtime-selected cases, document order.
    pub switches: Vec<SwitchIr>,
    /// Art layers, document order.
    pub art: Vec<ArtIr>,
    /// Runtime layers in authored tree order.
    pub layers: Vec<Layer>,
    /// Typed handles by id.
    pub handles: BTreeMap<String, Handle>,
    /// Non-fatal findings to surface to the user.
    pub warnings: Vec<String>,
}

/// A fully laid-out full-screen window, ready for the backend. Its rects are canvas pixels.
#[derive(Clone, Debug)]
pub struct LaidOutFullscreen {
    /// Full-screen window name (manifest key).
    pub name: String,
    /// How the cursor follows the mouse.
    pub mode: FullscreenMode,
    /// What fills the whole screen behind the canvas, if anything.
    pub backdrop: Option<Backdrop>,
    /// Static draws in paint order (back to front).
    pub draws: Vec<Draw>,
    /// Text regions (dynamic slots and static labels), document order.
    pub slots: Vec<SlotIr>,
    /// Clickable and hoverable regions, document order. They claim no inventory slots.
    pub regions: Vec<RegionIr>,
    /// Runtime-selected cases, document order.
    pub switches: Vec<SwitchIr>,
    /// Art layers, document order.
    pub art: Vec<ArtIr>,
    /// Runtime layers in authored tree order.
    pub layers: Vec<Layer>,
    /// The tooltips of [`Self::regions`], each drawn while its region is hovered.
    pub tooltips: Vec<TooltipIr>,
    /// Typed handles by id.
    pub handles: BTreeMap<String, Handle>,
    /// Non-fatal findings to surface to the user.
    pub warnings: Vec<String>,
}

/// A full-screen region's tooltip, laid out on the canvas beside the region.
#[derive(Clone, Debug)]
pub struct TooltipIr {
    /// The region's index in [`LaidOutFullscreen::regions`].
    pub region: usize,
    /// The panel drawn behind the text.
    pub panel: Rect,
    /// The title, then each line, as static labels over the panel.
    pub lines: Vec<SlotIr>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_columns_round_in_single_precision() {
        // 0.29 * 50 is 14.499… in double precision and 14.5 in single.
        assert_eq!(bar_columns(0.29, 50), 15);
        assert_eq!(bar_columns(1.5, 256), 256);
        assert_eq!(bar_columns(-1.0, 256), 0);
    }

    #[test]
    fn rgb_hex_round_trip() {
        let c = Rgb::parse_hex("#FFd700").unwrap();
        assert_eq!(c, Rgb { r: 0xff, g: 0xd7, b: 0x00 });
        assert_eq!(c.to_hex(), "#ffd700");
        assert!(Rgb::parse_hex("ffd700").is_none());
        assert!(Rgb::parse_hex("#ffd70").is_none());
    }
}
