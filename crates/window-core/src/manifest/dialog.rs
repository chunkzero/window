//! What a dialog has besides the entries of a container window.

use serde::{Deserialize, Serialize};

use crate::ir::Layer;

/// The screen of a dialog, which is a `minecraft:notice`: two bodies of text, of which the second describes the item
/// drawing the page's items, the title above them, and the exit button. Every text here starts where its body's line
/// starts.
///
/// The button's action also runs on Esc. Its `after_action` is `none`, so the host has to close the screen when it
/// receives the action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogEntry {
    /// The body holding the title and the cells that are `above`.
    pub top: DialogBodyEntry,
    /// The body holding the other cells.
    pub main: DialogBodyEntry,
    /// The item model drawing the items of every cell, which picks each one's by the string at the cell's index in the
    /// stack's `custom_model_data`. `None` when no cell shows items.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    /// The cells, in the order their `hit` texts have to be written: the client gives a click to the last one under the
    /// mouse. A cell's index is its container slot.
    pub cells: Vec<DialogCellEntry>,
    /// The dialog's title.
    pub header: DialogHeaderEntry,
    /// What the exit button draws; `None` for a button one pixel wide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer: Option<DialogFooterEntry>,
}

/// A body of text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogBodyEntry {
    /// The width of the body.
    pub width: u32,
    /// The text that ends it, after any number of net-zero texts.
    pub end: String,
}

/// A part of a dialog that holds a stack and takes clicks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogCellEntry {
    /// The rect of its item, or of the region, in canvas pixels.
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// The spacers before `hit`. They must not carry its click: the client would find it under the whole way there.
    pub lead: String,
    /// The invisible text over the cell that carries its click and its tooltip, and returns the cursor to the start.
    pub hit: String,
    /// Whether it is in the top body.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub above: bool,
    /// The item models it can show; none for a region, whose stack is never drawn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<String>,
    /// How the count of its stack is drawn; `None` for a region and for a cell in the top body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<DialogCountEntry>,
}

/// Where the count of a stack is drawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogCountEntry {
    /// Where the count ends, from the start of the line.
    pub right: i32,
    /// The font placing it.
    pub font: String,
}

/// What the title of a dialog draws.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogHeaderEntry {
    /// Where the title starts drawing. Its slots and art are placed from here, not from the surface's title origin.
    pub origin: [i32; 2],
    /// The net-zero text of its static art.
    #[serde(default, rename = "static", skip_serializing_if = "String::is_empty")]
    pub static_text: String,
    /// Its runtime layers in authored tree order. They are not among the window's `layers`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    /// The text that ends it, after any number of net-zero texts. Its width decides where the client puts the title.
    pub end: String,
}

/// What the exit button of a dialog draws.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogFooterEntry {
    /// The width of the button.
    pub width: u32,
    /// Where its label starts drawing. The footer's slots and art are placed from here, not from the title's origin.
    pub origin: [i32; 2],
    /// The net-zero text of its static art.
    #[serde(rename = "static")]
    pub static_text: String,
    /// Its runtime layers in authored tree order. They are not among the window's `layers`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
}
