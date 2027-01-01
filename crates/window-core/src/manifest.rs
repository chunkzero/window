//! The compiled Window pack data model shared by resource-pack generation,
//! Kotlin codegen, and server runtimes. Schema reference: `docs/MANIFEST.md`.
//! Bump [`VERSION`] on any breaking change and update the runtime and codegen
//! in the same change.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::font::spacers_for;
use crate::inventory::{InventorySlotArea, InventorySlotRef};
use crate::ir::{Align, Handle, Hitbox, Layer};
use crate::{Error, Result};

mod dialog;
mod fullscreen;
mod hud;

pub use dialog::{
    DialogBodyEntry, DialogCellEntry, DialogCountEntry, DialogEntry, DialogFooterEntry, DialogHeaderEntry,
};
pub use fullscreen::{
    ControlEntry, ControlTooltipEntry, CursorEntry, FullscreenCanvasEntry, FullscreenEntry, FullscreenSurfaceEntry,
    HorseEntry,
};
pub use hud::{HudEntry, HudShaderEntry, HudSurfaceEntry};

/// Current compiled definition schema version.
pub const VERSION: u32 = 10;

/// Root compiled pack definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    /// Schema version (== [`VERSION`]).
    pub version: u32,
    /// Resource namespace the fonts/textures were emitted under.
    pub namespace: String,
    /// Font id of the main font (static glyphs + spacers), e.g. `window:ui`.
    pub font: String,
    /// Spacer table: codepoint → horizontal advance in pixels.
    pub spacers: BTreeMap<u32, i32>,
    /// Vanilla-font advance widths (pixels) per character; applies to every
    /// shifted label font as well.
    pub text_advances: BTreeMap<char, u32>,
    /// Vanilla-font visible glyph widths (pixels) per character. Consumers use
    /// these for visual alignment while `text_advances` remains the cursor math.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub text_glyph_widths: BTreeMap<char, u32>,
    /// Font metrics keyed by font id. This includes every generated shifted
    /// text font so runtime consumers can measure styled Adventure components
    /// by their effective font instead of assuming one global table.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub font_metrics: BTreeMap<String, FontMetricsEntry>,
    /// Runtime sprite catalog. Each sprite is repeated into every generated
    /// sprite font that needs a distinct vertical offset, while sharing one
    /// underlying texture.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sprites: BTreeMap<String, SpriteEntry>,
    /// All compiled windows by name.
    pub windows: BTreeMap<String, WindowEntry>,
    /// All compiled HUDs by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub huds: BTreeMap<String, HudEntry>,
    /// All compiled full-screen windows by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fullscreens: BTreeMap<String, FullscreenEntry>,
    /// The full-screen canvas contract, present exactly when [`Self::fullscreens`] is not empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fullscreen_canvas: Option<FullscreenCanvasEntry>,
    /// The fonts of region hovers, present exactly with `coreShaders.hover`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hover_fonts: Option<HoverFontsEntry>,
}

/// The fonts the runtime builds hovers with. Each also holds the spacers U+F800 + `i` of `2^i` px and U+F820 + `i` of
/// `-2^i` px, for `i` up to 23, and U+F840 + `w` of `4095 * w` px, for `w` from 1 to 32.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoverFontsEntry {
    /// The font drawing a copy of the tooltip box, one line of the tooltip at a time. From U+E000 it holds 9 glyphs for
    /// each of the background and then the frame of the box around a tooltip's only line, its first line, a line
    /// between, and its last line: the left edge, the right edge, and middles of `2^n` px up to 64.
    pub box_font: String,
    /// The widths of the left and right edges. They start 12 px outside of the text, like the client's tooltip sprites.
    pub box_edges: [u32; 2],
    /// Whether the frame is vanilla's, drawn in white to be colored line by line. Otherwise it has its own colors.
    pub box_tinted: bool,
    /// The advance of each glyph of [`Self::box_font`] that draws anything.
    pub box_advances: BTreeMap<char, u32>,
    /// The glyphs of each hover text font, by font id. A font draws characters it does not list as `hover/default`
    /// does, which lists those of `minecraft:default`.
    pub fonts: BTreeMap<String, Vec<HoverGlyphsEntry>>,
}

/// Characters of a hover text font drawn from glyph cells of one size with one advance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoverGlyphsEntry {
    /// The index of the cell size in the text shader. Cells of size 1 start 3 px above the text line.
    pub cell: u32,
    /// Cursor advance.
    pub advance: u32,
    /// The characters.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chars: String,
    /// Inclusive codepoint ranges of further characters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranges: Vec<[u32; 2]>,
}

/// Per-font text metrics.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontMetricsEntry {
    /// Cursor advance widths (pixels) per character.
    pub advances: BTreeMap<char, u32>,
    /// Visible glyph widths (pixels) per character.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub glyph_widths: BTreeMap<char, u32>,
    /// Extra cursor advance added per character when bold is active.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bold_advance: u32,
}

/// One compiled window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowEntry {
    /// The surface this window targets.
    pub surface: SurfaceEntry,
    /// Net-zero baked static chrome: send as-is, styled with [`Manifest::font`].
    #[serde(rename = "static")]
    pub static_text: String,
    /// Text regions by name (entries with `text` are static labels).
    pub slots: BTreeMap<String, SlotEntry>,
    /// Runtime sprite regions by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sprite_slots: BTreeMap<String, SpriteSlotEntry>,
    /// Inventory regions by key: slots claimed and filled with a hitbox item, and the action clicks name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub regions: BTreeMap<String, RegionEntry>,
    /// Dynamic inventory item regions by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub items: BTreeMap<String, ItemEntry>,
    /// Dynamic repeated inventory item regions by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub collections: BTreeMap<String, CollectionEntry>,
    /// Native inventory text inputs by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub inputs: BTreeMap<String, AnvilInputEntry>,
    /// Runtime-selected cases by key. Switches named by a case's `switches` are active only while that case is.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub switches: BTreeMap<String, SwitchEntry>,
    /// Art layers by name: art the runtime draws as its own glyph at its place in [`Self::layers`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub art: BTreeMap<String, ArtEntry>,
    /// Tint palettes by tint id: each palette entry's name and its lowercase `#rrggbb` color.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tints: BTreeMap<String, BTreeMap<String, String>>,
    /// Every slot, sprite slot, switch, selectable collection, and art layer outside the hovers of [`Self::regions`],
    /// once each, in authored tree order: the order the runtime composes them above the static chrome.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    /// Typed handles by id, each with the entries that use it. Kotlin codegen declares one member per handle and
    /// binds every use; the runtime ignores this table.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub handles: BTreeMap<String, Handle>,
}

/// Art the runtime draws as its own glyphs: tinted art, the untinted art authored over it, or the fill of a bar.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtEntry {
    /// Net-zero baked art in [`Manifest::font`], starting and ending where a switch case's does. A bar's is its
    /// whole fill.
    #[serde(rename = "static")]
    pub static_text: String,
    /// Set when the art is the fill of a bar, which the runtime draws up to a fraction instead of
    /// [`Self::static_text`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar: Option<BarEntry>,
    /// The tint whose current palette color the art is multiplied by: the runtime sends the glyph in that color.
    /// Absent art is sent white.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    /// In a shader-placed HUD or a full-screen window, the marker color to send per palette entry instead of the
    /// entry's color.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tint_markers: BTreeMap<String, String>,
}

/// The fill of a bar: art of which the runtime draws the leftmost columns, up to a fraction of [`Self::width`].
///
/// The fill is cut into clips of 1, 2, 4, … columns, a clip of `2^k` columns starting at each multiple of
/// `2^(k + 1)`. Any column count is then one clip per set bit of the count, laid left to right from the largest,
/// and each clip draws the columns of the art at its own place.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BarEntry {
    /// The entry the runtime binds the fraction to.
    pub name: String,
    /// The fill's left edge, in pixels right of the cursor origin that art segments start and end at.
    pub x: i32,
    /// The fill's width in columns: what a fraction of 1 draws.
    pub width: u32,
    /// `levels[k]` holds one glyph of [`Manifest::font`] per clip of `2^k` columns: its character `i` draws the
    /// columns from `i << (k + 1)`, and a space stands for a clip with nothing to draw.
    pub levels: Vec<String>,
    /// The cursor advance of each glyph in [`Self::levels`].
    pub advances: BTreeMap<char, u32>,
}

impl BarEntry {
    /// The net-zero text that draws the leftmost `columns` columns of the fill.
    pub fn compose(&self, columns: u32) -> String {
        let columns = columns.min(self.width);
        let (mut text, mut cursor, mut start) = (String::new(), 0, 0);
        for (level, glyphs) in self.levels.iter().enumerate().rev() {
            let size = 1 << level;
            if columns & size == 0 {
                continue;
            }
            let glyph = glyphs.chars().nth((start >> (level + 1)) as usize).filter(|glyph| *glyph != ' ');
            if let Some(glyph) = glyph {
                let at = self.x + start as i32;
                text.push_str(&spacers_for(at - cursor));
                text.push(glyph);
                cursor = at + self.advances[&glyph] as i32;
            }
            start += size;
        }
        text.push_str(&spacers_for(-cursor));
        text
    }
}

/// Cases of which the runtime draws and claims only the one its binding names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchEntry {
    /// The authored `debug_name` of the switch, for diagnostics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Cases in authoring order.
    pub cases: Vec<SwitchCaseEntry>,
}

/// One case of a [`SwitchEntry`]. It lists the entries directly inside it; entries of nested switches are listed by
/// their own cases.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchCaseEntry {
    /// Case value the binding returns to select this case.
    pub value: String,
    /// Net-zero baked art of this case in [`Manifest::font`], drawn at the switch's position in
    /// [`WindowEntry::layers`]. Window cases start and end at the title origin; HUD cases at the HUD's left edge.
    #[serde(rename = "static", default, skip_serializing_if = "String::is_empty")]
    pub static_text: String,
    /// Text regions drawn only while this case is active.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<String>,
    /// Runtime sprite regions drawn only while this case is active.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sprite_slots: Vec<String>,
    /// Inventory regions claimed only while this case is active.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<String>,
    /// Switches active only while this case is active.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub switches: Vec<String>,
    /// Item regions filled only while this case is active.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
    /// Collections filled, and clicked, only while this case is active.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<String>,
    /// Art layers drawn only while this case is active.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub art: Vec<String>,
}

/// Surface description.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceEntry {
    /// `container` or `dialog`.
    pub kind: String,
    /// Container kind id, e.g. `generic_9x6`, or `dialog`.
    pub container: String,
    /// GUI texture size `[width, height]`.
    pub size: [u32; 2],
    /// Title cursor origin `[x, y]` in GUI space.
    pub title_origin: [i32; 2],
    /// The screen of a dialog; `None` for a container.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialog: Option<DialogEntry>,
}

impl SurfaceEntry {
    /// Where the text drawing `layer` starts.
    pub fn origin_of(&self, layer: &Layer) -> [i32; 2] {
        let Some(dialog) = &self.dialog else { return self.title_origin };
        if dialog.header.layers.contains(layer) {
            return dialog.header.origin;
        }
        let footer = dialog.footer.as_ref().filter(|footer| footer.layers.contains(layer));
        footer.map_or(self.title_origin, |footer| footer.origin)
    }
}

/// Which backing inventory a control slot belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotAreaEntry {
    /// Slot in the opened container inventory.
    Container,
    /// Slot in the viewing player's own inventory.
    Player,
}

impl From<InventorySlotArea> for SlotAreaEntry {
    fn from(value: InventorySlotArea) -> Self {
        match value {
            InventorySlotArea::Container => SlotAreaEntry::Container,
            InventorySlotArea::Player => SlotAreaEntry::Player,
        }
    }
}

/// A typed inventory slot owned by a window control.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SlotRefEntry {
    /// Backing inventory area.
    pub area: SlotAreaEntry,
    /// Slot index in that area.
    pub index: u32,
}

impl From<InventorySlotRef> for SlotRefEntry {
    fn from(value: InventorySlotRef) -> Self {
        Self { area: value.area.into(), index: value.index }
    }
}

/// A text region.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotEntry {
    /// Left edge of the reserved text rect (GUI space).
    pub x: i32,
    /// Top edge of the text line (GUI space).
    pub y: i32,
    /// Reserved width for alignment.
    pub width: u32,
    /// Horizontal alignment within the reserved width.
    pub align: Align,
    /// Shifted font id that places text at this `y`, e.g. `window:y12`.
    pub font: String,
    /// Text color, lowercase `#rrggbb`.
    pub color: String,
    /// Optional marker color used by generated HUD shaders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader_marker: Option<String>,
    /// Deprecated optional near-identical marker color used by older generated HUD shaders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader_color: Option<String>,
    /// The tint whose current palette color replaces [`Self::color`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    /// In a shader-placed HUD or a full-screen window, the marker color to send per palette entry of
    /// [`Self::tint`], instead of [`Self::shader_marker`] or the window's marker for the slot.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tint_markers: BTreeMap<String, String>,
    /// Whether the text renders with a shadow.
    pub shadow: bool,
    /// Whether bold is enabled by default.
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    /// Whether italic is enabled by default.
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    /// Whether underline is enabled by default.
    #[serde(default, skip_serializing_if = "is_false")]
    pub underlined: bool,
    /// Whether strikethrough is enabled by default.
    #[serde(default, skip_serializing_if = "is_false")]
    pub strikethrough: bool,
    /// Whether obfuscated text is enabled by default.
    #[serde(default, skip_serializing_if = "is_false")]
    pub obfuscated: bool,
    /// Present for static labels; the runtime renders these automatically.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// How content wider than [`Self::width`] is shortened; absent leaves it untouched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overflow: Option<TextOverflow>,
    /// Present when content wraps onto more than one line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<SlotLinesEntry>,
    /// The authored `debug_name` this slot comes from, for diagnostics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl SlotEntry {
    /// Height of the slot's box: 8px per line, consecutive lines `line_height` apart.
    pub fn height(&self) -> u32 {
        self.lines.as_ref().map_or(8, |lines| (lines.count - 1) * lines.line_height + 8)
    }

    /// Every font this slot draws with, paired with the offset of the line it draws below [`Self::y`].
    pub fn fonts(&self) -> Vec<(&str, i32)> {
        match &self.lines {
            Some(lines) => (lines.fonts.iter().enumerate())
                .map(|(s, font)| (font.as_str(), s as i32 * lines.line_height as i32 / 2))
                .collect(),
            None => vec![(self.font.as_str(), 0)],
        }
    }
}

/// How a text slot shortens content wider than its width.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextOverflow {
    /// Truncate and end with an ellipsis.
    Ellipsis,
}

/// The lines a multi-line text slot wraps onto, vertically centered in its box.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotLinesEntry {
    /// Maximum number of lines, at least 2.
    pub count: u32,
    /// Distance between the tops of consecutive lines, in pixels.
    pub line_height: u32,
    /// Shifted fonts by half-line step: `fonts[s]` draws a line whose top is
    /// `y + floor(s * line_height / 2)`. With `k` lines used, line `j` uses `s = count - k + 2j`, so the
    /// table has `2 * count - 1` entries and `fonts[0]` equals the slot's font.
    pub fonts: Vec<String>,
}

/// One runtime-renderable sprite.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteEntry {
    /// Rendered sprite width in GUI pixels.
    pub width: u32,
    /// Rendered sprite height in GUI pixels.
    pub height: u32,
    /// Left transparent padding before visible sprite ink, in GUI pixels.
    #[serde(default)]
    pub x_offset: u32,
    /// Visible ink width used for visual alignment, in GUI pixels.
    #[serde(default)]
    pub glyph_width: u32,
    /// Cursor advance of this bitmap glyph in the generated sprite fonts.
    #[serde(default)]
    pub advance: u32,
    /// Allocated glyph as a one-character string.
    pub glyph: String,
}

/// A runtime sprite region.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteSlotEntry {
    /// Left edge of the reserved sprite rect (GUI space).
    pub x: i32,
    /// Top edge of the reserved sprite rect (GUI space).
    pub y: i32,
    /// Reserved width for alignment.
    pub width: u32,
    /// Reserved height, informational and used by tooling.
    pub height: u32,
    /// Horizontal alignment within the reserved width.
    pub align: Align,
    /// Generated sprite font id for this vertical offset.
    pub font: String,
    /// Fixed sprite id: a collection's selected-cell sprite. Absent for sprite slots, which the runtime binds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    /// The catalog sprites the slot's font holds, which the runtime may bind. Empty for any catalog sprite.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<String>,
    /// The tint whose current palette color the sprite is multiplied by. Absent sprites are sent white.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    /// The authored `debug_name` this sprite slot comes from, for diagnostics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// An inventory region: the slots it claims and fills with its hitbox item, and the action its clicks name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionEntry {
    /// Left edge (GUI space).
    pub x: i32,
    /// Top edge (GUI space).
    pub y: i32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Backing inventory slots whose clicks route to this region.
    pub slots: Vec<SlotRefEntry>,
    /// Slots this region fills with its hitbox item. Absent means every slot in [`Self::slots`]; present means a
    /// strict subset, because the anvil input's seed item holds the remaining slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_slots: Option<Vec<SlotRefEntry>>,
    /// The action id a click names: the handler bound to it runs, else [`Self::default_action`]. Ids in the
    /// `window:` namespace are runtime actions with no generated Kotlin member. Absent for hover-only and
    /// claim-only regions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// The runtime action, such as `window:close`, run when no handler is bound to [`Self::action`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_action: Option<String>,
    /// The name of the binding that returns the web page a click opens, instead of [`Self::action`]. Only in dialogs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// The hitbox item filling [`Self::filled_slots`]; absent leaves them empty unless [`Self::hover`] is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hitbox: Option<Hitbox>,
    /// The outline or art drawn over the region while one of its filled slots is hovered. Present only with
    /// `coreShaders.hover`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hover: Option<HoverEntry>,
    /// The authored element this region comes from, such as ``region `buy` ``, for diagnostics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// What a region draws while hovered, which the runtime adds to its hitbox item's tooltip title and the core text
/// shader then moves into place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoverEntry {
    /// The outline, art, or static part of the hover: a glyph that holds its own place and the spacers returning the
    /// cursor to its start, in [`Manifest::font`]. Empty when nothing of the hover is static.
    pub text: String,
    /// The slots, switches, and art layers of the window drawn in the hover above [`Self::text`], in authored tree
    /// order. They are not in [`WindowEntry::layers`]. Their slots use fonts of [`HoverFontsEntry::fonts`], and their
    /// switch cases and art layers are glyphs like [`Self::text`]; a bar among them has no [`BarEntry::levels`], since
    /// the shader draws as many columns of the one glyph as its color says.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
}

impl RegionEntry {
    /// The slots this region paints with its hitbox item: [`Self::fill_slots`] when present, otherwise every click
    /// slot.
    pub fn filled_slots(&self) -> &[SlotRefEntry] {
        self.fill_slots.as_deref().unwrap_or(&self.slots)
    }
}

/// A dynamic inventory item region.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemEntry {
    /// Backing inventory slots this item control populates.
    pub slots: Vec<SlotRefEntry>,
}

/// A dynamic repeated inventory item region.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionEntry {
    /// Backing inventory slots, one visible cell per slot in order.
    pub slots: Vec<SlotRefEntry>,
    /// Whether this collection should generate/accept a click handler.
    #[serde(default = "default_action", skip_serializing_if = "is_true")]
    pub action: bool,
    /// The selected-cell sprite placed over each cell's 18x18 box, indexed like
    /// `slots`; empty when the collection has no selected sprite.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selection: Vec<SpriteSlotEntry>,
}

/// One native anvil rename-field binding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnvilInputEntry {
    /// Input slot seeded to make the vanilla rename field editable.
    pub slot: SlotRefEntry,
    /// Initial field contents.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub initial: String,
    /// Optional item model for the seed item in the input slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_model: Option<String>,
}

fn default_action() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// The switch cases an entry sits in, outermost first, as `(switch key, case value)`.
pub type CasePath = Vec<(String, String)>;

/// The case paths of the regions, items, and collections inside switch cases, each by name. Entries outside any
/// case are absent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CasePaths {
    pub regions: BTreeMap<String, CasePath>,
    pub items: BTreeMap<String, CasePath>,
    pub collections: BTreeMap<String, CasePath>,
}

/// The case path of every region, item, and collection inside a switch case.
pub fn case_paths(switches: &BTreeMap<String, SwitchEntry>) -> CasePaths {
    let mut parents: BTreeMap<&str, (&str, &str)> = BTreeMap::new();
    for (key, switch) in switches {
        for case in &switch.cases {
            for child in &case.switches {
                parents.insert(child, (key, &case.value));
            }
        }
    }
    let mut paths = CasePaths::default();
    for (key, switch) in switches {
        let mut outer = Vec::new();
        let mut child = key.as_str();
        while let Some(&(parent, value)) = parents.get(child) {
            outer.push((parent.to_string(), value.to_string()));
            child = parent;
        }
        outer.reverse();
        for case in &switch.cases {
            let mut path = outer.clone();
            path.push((key.clone(), case.value.clone()));
            let entries = [
                (&mut paths.regions, &case.regions),
                (&mut paths.items, &case.items),
                (&mut paths.collections, &case.collections),
            ];
            for (paths, names) in entries {
                paths.extend(names.iter().map(|name| (name.clone(), path.clone())));
            }
        }
    }
    paths
}

/// Whether two case paths can never be active together: they pick different cases of one switch.
pub fn exclusive_cases(a: &[(String, String)], b: &[(String, String)]) -> bool {
    for (x, y) in a.iter().zip(b) {
        if x.0 != y.0 {
            return false;
        }
        if x.1 != y.1 {
            return true;
        }
    }
    false
}

impl Manifest {
    /// Serialize deterministically (pretty, sorted keys, trailing newline).
    pub fn to_json_bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|e| Error::Manifest(e.to_string()))?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    /// Parse a manifest, validating the schema version.
    pub fn from_json(bytes: &[u8]) -> Result<Self> {
        let manifest: Manifest = serde_json::from_slice(bytes).map_err(|e| Error::Manifest(e.to_string()))?;
        if manifest.version != VERSION {
            return Err(Error::Manifest(format!(
                "unsupported manifest version {} (expected {VERSION})",
                manifest.version
            )));
        }
        Ok(manifest)
    }
}

#[cfg(test)]
mod tests;
