//! Hover snippets of the define-variant `core/text` shaders.
//!
//! A region's hover rides in the title of its tooltip, so the client draws it exactly while the region is hovered.
//! Every hover glyph is drawn twice: the text copy, which the shader hides, and the shadow copy, which the shader moves
//! to its place relative to the GUI center, or in a dialog to the middle of its canvas. The shadow color describes the
//! glyph. There are two kinds:
//!
//! - Art is one glyph: the art between a top and a bottom row of data pixels, which tell the shader that the glyph is a
//!   hover, how large its art is, and where it goes. The art's colors are multiplied by the shadow color. Its alpha is
//!   the number of columns drawn from the left, for bars, or 254 for all.
//! - Text is drawn with the client's own glyphs, which cannot hold data. The glyph's distance from the start of the
//!   title holds its x: `4096 * (1024 + x + 512)` px, leaving the low 12 bits to the tooltip's own position, or
//!   `4096 * (3072 + x + 512)` px in a dialog. The shadow color holds, from the top bit of its alpha down: a set bit,
//!   4 bits of index into the cell sizes, 9 bits of `y + 256`, and 6 bits each of red, green, and blue.

use std::fmt::Write as _;

use crate::hud::{HOVER_DIALOG_MARK, HOVER_GLYPH_ID, HOVER_SIZE_MARK, HoverShader};

use super::dialog::render_dialog_placement;

/// Runs last in the vertex `main`, replacing the position, color, and texture coordinates of hover glyph vertices.
pub(super) const HOVER_VERTEX_APPLY: &str = "\n#ifdef IS_GUI\n    window_hover_apply();\n#endif";

/// The vertex helpers of hovers.
pub(super) fn render_hover_vertex_helpers(HoverShader { cells, dialogs }: HoverShader<'_>) -> String {
    let mut sizes = String::new();
    for (index, (width, height)) in cells.iter().enumerate() {
        let separator = if index == 0 { "" } else { ", " };
        let _ = write!(sizes, "{separator}vec2({width:?}, {height:?})");
    }
    // What only packs with dialogs need.
    let in_dialogs = |source: &str| if dialogs { source.to_string() } else { String::new() };
    format!(
        r#"
#ifdef IS_GUI
uniform sampler2D Sampler0;

const ivec3 WINDOW_HOVER_ID = ivec3({id_r}, {id_g}, {id_b});
const int WINDOW_HOVER_SIZE_MARK = {size_mark};{dialog_mark}
const vec2 WINDOW_HOVER_CELLS[{count}] = vec2[]({sizes});

// The glyph pixel `index` steps along its row from the corner `pixel`, toward the opposite corner.
ivec3 window_hover_pixel(ivec2 pixel, int direction, int index) {{
    return ivec3(round(texelFetch(Sampler0, pixel - ivec2(index * direction, 0), 0).rgb * 255.0));
}}
{placement}
void window_hover_place(vec2 fromCenter, vec3 color{dialog_parameter}) {{
    vec2 center = floor(ceil(window_hud_gui_size() - 0.001) * 0.5);{dialog_center}
    gl_Position = ProjMat * ModelViewMat * vec4(center + fromCenter, Position.z, 1.0);
    vertexColor = vec4(color, 1.0);
}}

void window_hover_apply() {{
    // Only the GUI projects orthographically; see-through text in the world shares its variant in pack_format 104.
    if (ProjMat[3][3] != 1.0) {{
        return;
    }}
    ivec4 color = ivec4(round(Color * 255.0));
    vec2 atlas = vec2(textureSize(Sampler0, 0));
    vec2 texel = UV0 * atlas;
    // Glyph UVs are inset by a fraction of a texel, so the fraction tells which corner of its quad this vertex is.
    vec2 corner = step(0.5, fract(texel));

    int place = int(floor(Position.x)) >> 12;
    if ((place >> 10) == 1{or_dialog_text}) {{
        if (color.a == 255) {{
            vertexColor = vec4(0.0);
            return;
        }}
        vec2 at = vec2((place & 1023) - 512, (((color.a & 7) << 6) | (color.r >> 2)) - 256);
        int cell = min((color.a >> 3) & 15, WINDOW_HOVER_CELLS.length() - 1);
        ivec3 rgb = ivec3(((color.r & 3) << 4) | (color.g >> 4), ((color.g & 15) << 2) | (color.b >> 6), color.b & 63);
        window_hover_place(at + corner * WINDOW_HOVER_CELLS[cell], vec3(rgb) / 63.0{is_dialog_text});
        return;
    }}

    ivec2 pixel = ivec2(floor(texel));
    int direction = int(corner.x) * 2 - 1;
    ivec3 sizePixel = window_hover_pixel(pixel, direction, 1);
{dialog_art}    if (window_hover_pixel(pixel, direction, 0) != WINDOW_HOVER_ID || {not_marked}) {{
        return;
    }}
    if (color.a == 255) {{
        vertexColor = vec4(0.0);
        return;
    }}
    vec2 art = vec2(sizePixel.rg) + 1.0;
    float columns = color.a == 254 ? art.x : min(float(color.a), art.x);
    ivec3 at = window_hover_pixel(pixel, direction, 2);
    vec2 origin = vec2((at.r << 4) | (at.g >> 4), ((at.g & 15) << 8) | at.b) - 2048.0;
    window_hover_place(origin + corner * vec2(columns, art.y), Color.rgb{is_dialog_art});
    // The quad is as large as what it draws, so its texture coordinates skip the data rows and the other columns.
    texCoord0 = UV0 + vec2(corner.x * (columns - art.x), 1.0 - 2.0 * corner.y) / atlas;
}}
#endif
"#,
        id_r = HOVER_GLYPH_ID.r,
        id_g = HOVER_GLYPH_ID.g,
        id_b = HOVER_GLYPH_ID.b,
        size_mark = HOVER_SIZE_MARK,
        count = cells.len(),
        dialog_mark = in_dialogs(&format!("\nconst int WINDOW_HOVER_DIALOG_MARK = {HOVER_DIALOG_MARK};")),
        placement = in_dialogs(&render_dialog_placement()),
        dialog_parameter = in_dialogs(", bool dialog"),
        dialog_center = in_dialogs(
            "\n    if (dialog) {\n        center = window_dialog_center(ceil(window_hud_gui_size() - 0.001));\n    }"
        ),
        or_dialog_text = in_dialogs(" || (place >> 10) == 3"),
        is_dialog_text = in_dialogs(", (place >> 10) == 3"),
        dialog_art = in_dialogs("    bool dialog = sizePixel.b == WINDOW_HOVER_DIALOG_MARK;\n"),
        not_marked = if dialogs {
            "(sizePixel.b != WINDOW_HOVER_SIZE_MARK && !dialog)"
        } else {
            "sizePixel.b != WINDOW_HOVER_SIZE_MARK"
        },
        is_dialog_art = in_dialogs(", dialog"),
    )
}
