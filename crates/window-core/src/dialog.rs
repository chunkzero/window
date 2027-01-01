//! The geometry of a dialog, in canvas pixels.
//!
//! A dialog page has two bodies. The first is one line of text that draws everything a container screen draws in its
//! title. The second is an item, which draws every item of the page, with a description lying over it that takes the
//! clicks. The client leaves a gap between bodies, where nothing takes clicks, and keeps a strip below them for the
//! exit button, whose label draws the footer. The strip above them has the dialog's title, which draws the header, and
//! right of it the client's own button to leave.

use crate::geometry::{Point, Rect, Size};

/// What a dialog's elements are laid out in.
pub(crate) const CANVAS: Size = Size::new(388, 170);

/// The rows between the two bodies, which take no clicks.
pub(crate) const GAP: Rect = Rect::new(0, 17, CANVAS.width, 10);

/// The client's padding around the text of a body.
const PADDING: u32 = 4;

const LINE_HEIGHT: u32 = 9;

/// The client's title strip, which always stays above the page.
pub(crate) const HEADER_HEIGHT: i32 = 33;

/// The room the client leaves between the title strip and the page when the screen is tall enough.
pub(crate) const MARGIN_TOP: i32 = 30;

/// The least room left of the canvas: on a narrow screen the page starts at the left edge, with the room of a scroll bar
/// and the part of the top body left of the canvas.
pub(crate) const MIN_LEFT: i32 = 15;

/// A body's text.
pub(crate) struct TextBody {
    /// Where the first line starts drawing.
    pub(crate) origin: Point,
    /// The width of the body.
    pub(crate) width: u32,
    pub(crate) lines: usize,
}

impl TextBody {
    /// What every line has to advance by: lines are centered, and a wider one wraps.
    pub(crate) const fn line_width(&self) -> i32 {
        (self.width - 2 * PADDING) as i32
    }

    /// The body itself, whose outline the client draws while it has the focus.
    pub(crate) const fn frame(&self) -> Rect {
        let Point { x, y } = self.origin;
        let height = self.lines as u32 * LINE_HEIGHT + 2 * PADDING;
        Rect::new(x - PADDING as i32, y - PADDING as i32, self.width, height)
    }
}

/// The first body. It is wider than the canvas so that a glyph at the canvas's right edge, which advances one pixel
/// past it, does not wrap.
pub(crate) const TOP: TextBody = TextBody { origin: Point::new(-1, 4), width: 398, lines: 1 };

/// The description of the item body, which covers the canvas below [`GAP`].
pub(crate) const MAIN: TextBody = TextBody { origin: Point::new(2, 31), width: 395, lines: 15 };

/// The middle of the item that draws the page's items. Its widget is one pixel in size, so it takes no room itself.
pub(crate) const SCENE_CENTER: Point = Point::new(3, 106);

/// The strip the exit button is centered in, placed right below the canvas. The client keeps it at the bottom of the
/// screen, so on a tall screen there is room between the two.
pub(crate) const FOOTER: Rect = Rect::new(0, CANVAS.height as i32, CANVAS.width, 33);

pub(crate) const BUTTON_HEIGHT: u32 = 20;

/// Where the button's label starts drawing: labels are centered, and the footer advances by nothing.
pub(crate) const FOOTER_ORIGIN: Point = Point::new((CANVAS.width / 2) as i32, FOOTER.y + 12);

/// The strip the title and the client's own button are in, placed right above the canvas. The client keeps it at the
/// top of the screen, so on a tall screen there is room between the two.
pub(crate) const HEADER: Rect = Rect::new(0, -HEADER_HEIGHT, CANVAS.width, HEADER_HEIGHT as u32);

/// Where the title starts drawing. The client centers it together with its button, so this is the canvas's left edge only
/// for a title as wide as [`TITLE_WIDTH`].
pub(crate) const HEADER_ORIGIN: Point = Point::new(0, HEADER.y + 13);

/// The client's own button, whose place follows from the title's width.
pub(crate) const LEAVE_BUTTON: Rect =
    Rect::new((CANVAS.width - BUTTON_HEIGHT) as i32, HEADER.y + 7, BUTTON_HEIGHT, BUTTON_HEIGHT);

/// What a title has to advance by for it and the button, 10 px apart, to span the canvas.
pub(crate) const TITLE_WIDTH: i32 = LEAVE_BUTTON.x - 10;

/// The exit button of `width`.
pub(crate) const fn button(width: u32) -> Rect {
    Rect::new(((CANVAS.width - width) / 2) as i32, FOOTER.y + 6, width, BUTTON_HEIGHT)
}
