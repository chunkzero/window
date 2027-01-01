//! The `core/gui` shaders, vanilla's GUI fill shaders plus what hides fills: of the keyboard prompt's anvil (see
//! [`super::prompt`]) in packs with full-screen windows, and of the focus frames of dialogs (see [`super::dialog`]).
//! Like vanilla, they declare their uniform blocks inline.

use super::dialog::{
    FRAME_FRAGMENT_CLIP, FRAME_VERTEX_APPLY, render_frame_fragment_helpers, render_frame_vertex_helpers,
};
use super::glsl::{DYNAMIC_TRANSFORMS_BLOCK, GLOBALS_BLOCK, PROJECTION_BLOCK};
use super::prompt::{
    PROMPT_GUI_FRAGMENT_CLIP, PROMPT_GUI_VERTEX_APPLY, render_prompt_gui_fragment_helpers,
    render_prompt_gui_vertex_helpers,
};

/// Renders `core/gui.vsh`.
pub(in crate::hud) fn render_gui_vertex(fullscreen: bool, dialogs: bool) -> String {
    let (globals, prompt_helpers, prompt_apply) = if fullscreen {
        (GLOBALS_BLOCK, render_prompt_gui_vertex_helpers(), PROMPT_GUI_VERTEX_APPLY)
    } else {
        ("", String::new(), "")
    };
    let (frame_helpers, frame_apply) =
        if dialogs { (render_frame_vertex_helpers(), FRAME_VERTEX_APPLY) } else { (String::new(), "") };
    format!(
        r#"#version 330

{DYNAMIC_TRANSFORMS_BLOCK}{PROJECTION_BLOCK}{globals}
in vec3 Position;
in vec4 Color;

out vec4 vertexColor;
{prompt_helpers}{frame_helpers}
void main() {{
    gl_Position = ProjMat * ModelViewMat * vec4(Position, 1.0);

    vertexColor = Color;
{prompt_apply}{frame_apply}}}
"#
    )
}

/// Renders `core/gui.fsh`.
pub(in crate::hud) fn render_gui_fragment(fullscreen: bool, dialogs: bool) -> String {
    let (prompt_helpers, prompt_clip) =
        if fullscreen { (render_prompt_gui_fragment_helpers(), PROMPT_GUI_FRAGMENT_CLIP) } else { (String::new(), "") };
    let (frame_helpers, frame_clip) =
        if dialogs { (render_frame_fragment_helpers(), FRAME_FRAGMENT_CLIP) } else { (String::new(), "") };
    format!(
        r#"#version 330

{DYNAMIC_TRANSFORMS_BLOCK}
in vec4 vertexColor;
{prompt_helpers}{frame_helpers}
out vec4 fragColor;

void main() {{
{prompt_clip}{frame_clip}    vec4 color = vertexColor;
    if (color.a == 0.0) {{
        discard;
    }}
    fragColor = color * ColorModulator;
}}
"#
    )
}
