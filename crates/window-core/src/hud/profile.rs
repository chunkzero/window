use std::fmt;

use super::HoverShader;
use super::renderer::{
    pack104, render_dynamic_text_intensity_fragment, render_gui_fragment, render_gui_vertex,
    render_horse_entity_vertex, render_position_tex_color_fragment, render_position_tex_color_vertex,
    render_v150_dynamic_text_background_shader, render_v150_dynamic_text_shader, render_v150_text_background_shader,
    render_v150_text_intensity_fragment, render_v150_text_shader, render_v330_define_variant_text_background_shader,
    render_v330_define_variant_text_fragment, render_v330_define_variant_text_shader,
    render_v330_text_background_shader, render_v330_text_shader,
};
use super::rule::HudShaderRule;

/// The pack formats whose shaders draw hovers and full-screen windows.
pub(super) const DRAWING_FORMATS: &str = "pack_format 85 through 88 or 104";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShaderProfile {
    Pack9To13LegacyFog,
    Pack14To41Fog,
    Pack42To62NamespacedFog,
    Pack63To83DynamicTransforms,
    Pack84SampleLightmap,
    Pack85To88DefineVariants,
    Pack104SpirV,
}

impl ShaderProfile {
    pub(super) fn for_pack_format(pack_format: u32) -> Option<Self> {
        match pack_format {
            9..=13 => Some(Self::Pack9To13LegacyFog),
            14..=41 => Some(Self::Pack14To41Fog),
            42..=62 => Some(Self::Pack42To62NamespacedFog),
            63..=83 => Some(Self::Pack63To83DynamicTransforms),
            84 => Some(Self::Pack84SampleLightmap),
            85..=88 => Some(Self::Pack85To88DefineVariants),
            104 => Some(Self::Pack104SpirV),
            _ => None,
        }
    }

    /// Whether [`Self::sources`] draws hovers and full-screen windows, which [`DRAWING_FORMATS`] names in messages.
    pub(super) fn draws_hovers_and_fullscreens(self) -> bool {
        matches!(self, Self::Pack85To88DefineVariants | Self::Pack104SpirV)
    }

    /// The `core/entity` vertex shader of horse-mode full-screen windows.
    pub(super) fn horse_entity_vertex(self) -> String {
        let source = render_horse_entity_vertex();
        if self == Self::Pack104SpirV { pack104::vertex(&source, &pack104::ENTITY) } else { source }
    }

    /// Returns `(file name, source)` pairs for `assets/minecraft/shaders/core`. Profiles that do not draw hovers and
    /// full-screen windows ignore `hover` and `fullscreen`.
    pub(super) fn sources(
        self,
        rules: &[HudShaderRule],
        hover: Option<HoverShader<'_>>,
        fullscreen: bool,
    ) -> Vec<(&'static str, String)> {
        let dialogs = hover.is_some_and(|hover| hover.dialogs);
        match self {
            Self::Pack9To13LegacyFog => rendertype_sources(
                |mode, see| render_v150_text_shader(rules, false, true, mode, see),
                |see| render_v150_text_background_shader(rules, false, true, see),
                |see| render_v150_text_intensity_fragment(false, false, see),
            ),
            Self::Pack14To41Fog => rendertype_sources(
                |mode, see| render_v150_text_shader(rules, false, false, mode, see),
                |see| render_v150_text_background_shader(rules, false, false, see),
                |see| render_v150_text_intensity_fragment(false, false, see),
            ),
            Self::Pack42To62NamespacedFog => rendertype_sources(
                |mode, see| render_v150_text_shader(rules, true, false, mode, see),
                |see| render_v150_text_background_shader(rules, true, false, see),
                |see| render_v150_text_intensity_fragment(true, false, see),
            ),
            Self::Pack63To83DynamicTransforms => rendertype_sources(
                |mode, see| render_v150_dynamic_text_shader(rules, mode, see),
                |see| render_v150_dynamic_text_background_shader(rules, see),
                |see| render_dynamic_text_intensity_fragment(150, see),
            ),
            Self::Pack84SampleLightmap => rendertype_sources(
                |mode, see| render_v330_text_shader(rules, mode, see),
                |see| render_v330_text_background_shader(rules, see),
                |see| render_dynamic_text_intensity_fragment(330, see),
            ),
            Self::Pack85To88DefineVariants => {
                let mut sources = vec![
                    ("text.vsh", render_v330_define_variant_text_shader(rules, hover, fullscreen)),
                    ("text.fsh", render_v330_define_variant_text_fragment(fullscreen)),
                ];
                if !rules.is_empty() {
                    sources.push(("text_background.vsh", render_v330_define_variant_text_background_shader(rules)));
                }
                if fullscreen {
                    sources.push(("position_tex_color.vsh", render_position_tex_color_vertex()));
                    sources.push(("position_tex_color.fsh", render_position_tex_color_fragment()));
                }
                if fullscreen || dialogs {
                    sources.push(("gui.vsh", render_gui_vertex(fullscreen, dialogs)));
                    sources.push(("gui.fsh", render_gui_fragment(fullscreen, dialogs)));
                }
                sources
            }
            // Text backgrounds draw through the text shader too, so there is no `text_background` to override.
            Self::Pack104SpirV => {
                let text = render_v330_define_variant_text_shader(rules, hover, fullscreen);
                let mut sources = vec![
                    ("text.vsh", pack104::vertex(&text, &pack104::TEXT)),
                    ("text.fsh", pack104::render_text_fragment(fullscreen)),
                ];
                if fullscreen {
                    let sprite = &pack104::POSITION_TEX_COLOR;
                    sources.extend([
                        ("position_tex_color.vsh", pack104::vertex(&render_position_tex_color_vertex(), sprite)),
                        ("position_tex_color.fsh", pack104::fragment(&render_position_tex_color_fragment(), sprite)),
                    ]);
                }
                if fullscreen || dialogs {
                    let gui = &pack104::GUI;
                    sources.extend([
                        ("gui.vsh", pack104::vertex(&render_gui_vertex(fullscreen, dialogs), gui)),
                        ("gui.fsh", pack104::fragment(&render_gui_fragment(fullscreen, dialogs), gui)),
                    ]);
                }
                sources
            }
        }
    }
}

/// Lays out the per-pipeline `rendertype_text*` programs used through pack_format 84.
fn rendertype_sources(
    text: impl Fn(bool, bool) -> String,
    background: impl Fn(bool) -> String,
    intensity_fragment: impl Fn(bool) -> String,
) -> Vec<(&'static str, String)> {
    vec![
        ("rendertype_text.vsh", text(false, false)),
        ("rendertype_text_intensity.vsh", text(true, false)),
        ("rendertype_text_intensity.fsh", intensity_fragment(false)),
        ("rendertype_text_see_through.vsh", text(false, true)),
        ("rendertype_text_intensity_see_through.vsh", text(true, true)),
        ("rendertype_text_intensity_see_through.fsh", intensity_fragment(true)),
        ("rendertype_text_background.vsh", background(false)),
        ("rendertype_text_background_see_through.vsh", background(true)),
    ]
}

impl fmt::Display for ShaderProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Pack9To13LegacyFog => "pack_format 9-13 GLSL 150 legacy-fog text shader",
            Self::Pack14To41Fog => "pack_format 14-41 GLSL 150 text shader",
            Self::Pack42To62NamespacedFog => "pack_format 42-62 GLSL 150 namespaced-import text shader",
            Self::Pack63To83DynamicTransforms => "pack_format 63-83 GLSL 150 dynamic-transform text shader",
            Self::Pack84SampleLightmap => "pack_format 84 GLSL 330 sample-lightmap text shader",
            Self::Pack85To88DefineVariants => "pack_format 85-88 GLSL 330 define-variant text shader",
            Self::Pack104SpirV => "pack_format 104 SPIR-V text shader",
        };
        f.write_str(label)
    }
}
