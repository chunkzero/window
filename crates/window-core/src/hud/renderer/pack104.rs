//! Rewrites the pack_format 85-88 shader sources for pack_format 104 (Minecraft 26.4).
//!
//! The 26.4 client compiles shaders to SPIR-V, so every input and output names its location and includes use the
//! preprocessor's own `#include`. Its text shader has one define, `AFFECTED_BY_FOG_AND_LIGHT`, for world text that is not
//! see-through, where earlier formats have `IS_GUI` and `IS_SEE_THROUGH`. GUI and see-through text share their
//! variants, so what draws only in the GUI also checks for its orthographic projection.

use super::fragment::text_fragment_prompt;
use super::glsl::{DYNAMIC_TRANSFORMS_BLOCK, GLOBALS_BLOCK, PROJECTION_BLOCK};

/// The input and output names of a core shader pair, each at the location of its index. The vanilla ones keep
/// vanilla's locations, since the client also pairs these vertex shaders with its own vertex formats and fragment
/// shaders.
pub(in crate::hud) struct Interface {
    attributes: &'static [&'static str],
    varyings: &'static [&'static str],
}

pub(in crate::hud) const TEXT: Interface = Interface {
    attributes: &["Position", "Color", "UV0", "UV2"],
    varyings: &[
        "sphericalVertexDistance",
        "cylindricalVertexDistance",
        "vertexColor",
        "texCoord0",
        "windowHudTextureMode",
        "windowPromptOpen",
        "windowPromptPos",
    ],
};

pub(in crate::hud) const POSITION_TEX_COLOR: Interface = Interface {
    attributes: &["Position", "UV0", "Color"],
    varyings: &[
        "texCoord0",
        "vertexColor",
        "windowHudPos",
        "windowHudHidden",
        "windowHudIndicator",
        "windowHudGui",
        "windowHudOverlay",
        "windowHudRect0",
        "windowHudRect1",
        "windowHudRect2",
        "windowHudRect3",
        "windowPromptOpen",
        "windowPromptPos",
    ],
};

pub(in crate::hud) const GUI: Interface = Interface {
    attributes: &["Position", "Color"],
    varyings: &[
        "vertexColor",
        "windowPromptFill",
        "windowPromptOpen",
        "windowPromptPos",
        "windowDialogPos",
        "windowDialogFrame",
    ],
};

pub(in crate::hud) const ENTITY: Interface = Interface {
    attributes: &["Position", "Color", "UV0", "UV1", "UV2", "Normal"],
    varyings: &[
        "sphericalVertexDistance",
        "cylindricalVertexDistance",
        "vertexPerFaceColorBack",
        "vertexPerFaceColorFront",
        "lightMapColor",
        "overlayColor",
        "texCoord0",
        "texCoordGlint",
    ],
};

/// Rewrites a pack_format 85-88 vertex shader.
pub(in crate::hud) fn vertex(source: &str, interface: &Interface) -> String {
    rewrite(source, |direction, name| match (direction, name) {
        ("in", _) => index(interface.attributes, name),
        // The entity shader's one color takes the place of its pair of per-face colors.
        (_, "vertexColor") if interface.varyings.contains(&"vertexPerFaceColorBack") => 2,
        _ => index(interface.varyings, name),
    })
}

/// Rewrites a pack_format 85-88 fragment shader, whose one output is the color target.
pub(in crate::hud) fn fragment(source: &str, interface: &Interface) -> String {
    rewrite(source, |direction, name| if direction == "out" { 0 } else { index(interface.varyings, name) })
}

fn index(names: &[&str], name: &str) -> usize {
    names.iter().position(|&known| known == name).unwrap_or_else(|| panic!("shader variable `{name}` has no location"))
}

fn rewrite(source: &str, location: impl Fn(&str, &str) -> usize) -> String {
    let source = source
        .replace(DYNAMIC_TRANSFORMS_BLOCK, "#include <minecraft:dynamictransforms.glsl>\n")
        .replace(PROJECTION_BLOCK, "#include <minecraft:projection.glsl>\n")
        .replace(GLOBALS_BLOCK, "#include <minecraft:globals.glsl>\n")
        .replace("#moj_import", "#include")
        .replace("#if !defined(IS_GUI) && !defined(IS_SEE_THROUGH)", "#ifdef AFFECTED_BY_FOG_AND_LIGHT")
        .replace("#ifdef IS_GUI", "#ifndef AFFECTED_BY_FOG_AND_LIGHT")
        .replacen("#version 330\n", "#version 330\n#extension GL_ARB_separate_shader_objects : require\n", 1);
    let mut out = String::with_capacity(source.len() + 512);
    for line in source.split_inclusive('\n') {
        if let Some((direction, name)) = declaration(line) {
            out.push_str(&format!("layout(location = {}) ", location(direction, name)));
        }
        out.push_str(line);
    }
    out
}

/// The direction and name a line declares as a shader input or output, such as `flat out int name;`.
fn declaration(line: &str) -> Option<(&str, &str)> {
    let line = line.strip_prefix("flat ").unwrap_or(line);
    let mut words = line.trim_end().strip_suffix(';')?.split(' ');
    match (words.next()?, words.next()?, words.next()?, words.next()) {
        (direction @ ("in" | "out"), _, name, None) => Some((direction, name)),
        _ => None,
    }
}

/// Renders `core/text.fsh`: vanilla's, except that `IS_GRAYSCALE` text may draw in full color, and that with
/// `fullscreen` GUI text is hidden where the keyboard prompt's anvil draws it. World text also draws in the passes of
/// the improved transparency setting, whose `OIT_*` defines and functions `oit.glsl` documents.
pub(in crate::hud) fn render_text_fragment(fullscreen: bool) -> String {
    let (prompt_inputs, prompt_clip) = text_fragment_prompt(fullscreen);
    let source = format!(
        r#"#version 330

#ifdef AFFECTED_BY_FOG_AND_LIGHT
#include <minecraft:fog.glsl>
#endif

#include <minecraft:dynamictransforms.glsl>
#include <minecraft:oit.glsl>

uniform sampler2D Sampler0;

#ifdef AFFECTED_BY_FOG_AND_LIGHT
in float sphericalVertexDistance;
in float cylindricalVertexDistance;
#endif

in vec4 vertexColor;
in vec2 texCoord0;
#ifdef IS_GRAYSCALE
flat in int windowHudTextureMode;
#endif{prompt_inputs}

#ifndef OIT_ALPHA_ONLY
out vec4 fragColor;
#endif

void main() {{{prompt_clip}
    vec4 texColor = texture(Sampler0, texCoord0);
#ifdef IS_GRAYSCALE
    if (windowHudTextureMode != 1) {{
        texColor = texColor.rrrr;
    }}
#endif

    vec4 color = texColor * vertexColor * ColorModulator;
    if (color.a < 0.1) {{
        discard;
    }}

#ifdef OIT_ALPHA_ONLY
    executeAlphaOnlyPhase(gl_FragCoord.z, color.a);
#else
#ifdef AFFECTED_BY_FOG_AND_LIGHT
    color = apply_fog(color, sphericalVertexDistance, cylindricalVertexDistance, FogEnvironmentalStart, FogEnvironmentalEnd, FogRenderDistanceStart, FogRenderDistanceEnd, FogColor);
#endif
#ifdef OIT_ACCUMULATE
    color = sampleColorForAccumulation(color);
#endif
    fragColor = color;
#endif
}}
"#
    );
    fragment(&source, &TEXT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations_take_locations_and_nothing_else_does() {
        assert_eq!(declaration("in vec3 Position;\n"), Some(("in", "Position")));
        assert_eq!(declaration("flat out int windowPromptOpen;\n"), Some(("out", "windowPromptOpen")));
        assert_eq!(declaration("layout(location = 0) in vec3 Position;\n"), None);
        assert_eq!(declaration("const float WINDOW_FS_HEAD_TOP = -11.1;\n"), None);
        assert_eq!(declaration("    vec3 pos = Position;\n"), None);
    }

    #[test]
    fn a_pair_agrees_on_each_varying() {
        let vertex = vertex("#version 330\nin vec2 UV0;\nout vec2 texCoord0;\n", &POSITION_TEX_COLOR);
        let fragment = fragment("#version 330\nin vec2 texCoord0;\nout vec4 fragColor;\n", &POSITION_TEX_COLOR);
        assert!(vertex.ends_with("layout(location = 1) in vec2 UV0;\nlayout(location = 0) out vec2 texCoord0;\n"));
        assert!(
            fragment.ends_with("layout(location = 0) in vec2 texCoord0;\nlayout(location = 0) out vec4 fragColor;\n")
        );
    }
}
