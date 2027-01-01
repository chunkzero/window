//! Where the client puts a dialog's canvas on the screen, and the `core/gui` snippets that hide the white frame it draws
//! around a body once the player has clicked it.

use crate::dialog::{self, CANVAS, FOOTER, HEADER_HEIGHT, MAIN, MARGIN_TOP, MIN_LEFT, TOP};
use crate::geometry::Rect;

const MIDDLE: [i32; 2] = [(CANVAS.width / 2) as i32, (CANVAS.height / 2) as i32];

const PLACEMENT: &str = r#"
// The middle of a dialog's canvas on a GUI of size gui. The client centers the page below a header and a margin, which
// it gives up on a screen too short for it. On a screen shorter still the page scrolls, and this is its place unscrolled.
vec2 window_dialog_center(vec2 gui) {
    float left = max(floor(gui.x * 0.5) - @MIDDLE_X@, @MIN_LEFT@);
    float top = min(max(gui.y - @BELOW_TOP@, @HEADER@), @MAX_TOP@);
    return vec2(left, top) + vec2(@MIDDLE_X@, @MIDDLE_Y@);
}
"#;

const FRAME_VERTEX_HELPERS: &str = r#"
out vec2 windowDialogPos;
out vec2 windowDialogFrame;
@PLACEMENT@
// The frames of the top and the main body as (left, top, right, bottom) from the middle of the canvas.
const vec4 WINDOW_DIALOG_TOP_FRAME = @TOP_FRAME@;
const vec4 WINDOW_DIALOG_MAIN_FRAME = @MAIN_FRAME@;

// 1.0 for a vertex where one of the four fills making up a frame can have a corner. Interpolated, it stays 1.0 only
// across a fill whose corners all are such places.
float window_dialog_on_frame(vec4 frame) {
    vec2 start = abs(windowDialogPos - frame.xy - 0.5);
    vec2 end = abs(windowDialogPos - frame.zw + 0.5);
    return all(lessThan(abs(min(start, end) - 0.5), vec2(0.01))) ? 1.0 : 0.0;
}

// Sets the outputs the fragment shader hides frames with: the vertex from the middle of the canvas, and whether it is
// part of a white fill on the frame of the top and of the main body.
void window_dialog_apply() {
    vec2 projected = vec2(2.0 / ProjMat[0][0], -2.0 / ProjMat[1][1]);
    vec2 pos = vec2(gl_Position.x + 1.0, 1.0 - gl_Position.y) * 0.5 * projected;
    windowDialogPos = pos - window_dialog_center(ceil(projected - 0.01));
    windowDialogFrame = ProjMat[3][3] == 1.0 && Color == vec4(1.0)
        ? vec2(window_dialog_on_frame(WINDOW_DIALOG_TOP_FRAME), window_dialog_on_frame(WINDOW_DIALOG_MAIN_FRAME))
        : vec2(0.0);
}
"#;

pub(super) const FRAME_VERTEX_APPLY: &str = "
    window_dialog_apply();
";

const FRAME_FRAGMENT_HELPERS: &str = r#"
in vec2 windowDialogPos;
in vec2 windowDialogFrame;

const vec4 WINDOW_DIALOG_TOP_FRAME = @TOP_FRAME@;
const vec4 WINDOW_DIALOG_MAIN_FRAME = @MAIN_FRAME@;

// Whether the fragment lies on the 1 px frame.
bool window_dialog_in_frame(vec4 frame) {
    vec4 inside = vec4(windowDialogPos - frame.xy, frame.zw - windowDialogPos);
    return all(greaterThanEqual(inside, vec4(0.0))) && any(lessThan(inside, vec4(1.0)));
}
"#;

/// Runs in the fill fragment `main`: hides the frames.
pub(super) const FRAME_FRAGMENT_CLIP: &str =
    "    if ((windowDialogFrame.x > 0.99999 && window_dialog_in_frame(WINDOW_DIALOG_TOP_FRAME))
        || (windowDialogFrame.y > 0.99999 && window_dialog_in_frame(WINDOW_DIALOG_MAIN_FRAME))) {
        discard;
    }
";

/// The GLSL function `window_dialog_center`.
pub(super) fn render_dialog_placement() -> String {
    let float = |value: i32| format!("{value}.0");
    PLACEMENT
        .replace("@MIDDLE_X@", &float(MIDDLE[0]))
        .replace("@MIDDLE_Y@", &float(MIDDLE[1]))
        .replace("@MIN_LEFT@", &float(MIN_LEFT))
        .replace("@BELOW_TOP@", &float((CANVAS.height + FOOTER.height) as i32))
        .replace("@HEADER@", &float(HEADER_HEIGHT))
        .replace("@MAX_TOP@", &float(HEADER_HEIGHT + MARGIN_TOP))
}

/// The frame vertex outputs and helpers. Needs `ProjMat`.
pub(super) fn render_frame_vertex_helpers() -> String {
    with_frames(FRAME_VERTEX_HELPERS).replace("@PLACEMENT@", &render_dialog_placement())
}

/// The frame fragment inputs and helpers.
pub(super) fn render_frame_fragment_helpers() -> String {
    with_frames(FRAME_FRAGMENT_HELPERS)
}

fn with_frames(source: &str) -> String {
    let vec4 = |body: &dialog::TextBody| {
        let frame: Rect = body.frame();
        let [left, right] = [frame.x, frame.right()].map(|x| x - MIDDLE[0]);
        let [top, bottom] = [frame.y, frame.bottom()].map(|y| y - MIDDLE[1]);
        format!("vec4({left}.0, {top}.0, {right}.0, {bottom}.0)")
    };
    source.replace("@TOP_FRAME@", &vec4(&TOP)).replace("@MAIN_FRAME@", &vec4(&MAIN))
}
