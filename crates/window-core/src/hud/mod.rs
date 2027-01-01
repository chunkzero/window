//! Core-shader generation.
//!
//! This module owns shader-backed HUD emission: marker allocation, relocation
//! rules, version-profile selection, and version-specific core text shader
//! rendering. The pack_format 85-88 and 104 text shaders also draw hover
//! outlines and full-screen windows.

use crate::ir::{LaidOutHud, Rgb};
use crate::{Error, Result};

mod markers;
mod profile;
mod renderer;
mod rule;
#[cfg(test)]
mod tests;

pub use markers::{SegmentMarkers, TintedSegment, segment_markers, tinted_segments};
use profile::{DRAWING_FORMATS, ShaderProfile};
use rule::{HudShaderRule, rules};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderFile {
    pub path: String,
    pub contents: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShaderOutput {
    pub files: Vec<ShaderFile>,
    pub warnings: Vec<String>,
}

/// Color of the corner pixels of a hover art glyph, by which the text shader finds hover glyphs.
pub const HOVER_GLYPH_ID: Rgb = Rgb { r: 0x57, g: 0x48, b: 0x56 };

/// Blue channel of the pixel beside each corner of a hover glyph, whose red and green hold the width and height
/// minus one of the art between the glyph's top and bottom rows. A glyph is a hover glyph only with both this and
/// [`HOVER_GLYPH_ID`].
pub const HOVER_SIZE_MARK: u8 = 0xa9;

/// Takes the place of [`HOVER_SIZE_MARK`] in a glyph placed from the middle of a dialog's canvas instead of the GUI's.
pub const HOVER_DIALOG_MARK: u8 = 0xaa;

/// What the text shader needs to know to draw hovers.
#[derive(Clone, Copy, Debug)]
pub struct HoverShader<'a> {
    /// The glyph cell sizes of hover text.
    pub cells: &'a [(f32, f32)],
    /// Whether the pack has dialogs, whose hovers are placed on their canvas and whose focus frames are hidden.
    pub dialogs: bool,
}

/// Emits core text shaders that relocate shader-placed HUDs, where `row_offsets` holds the rows each of `huds` is
/// baked below its source origin, that with `hover` move hover glyphs out of tooltips onto their regions and hide the
/// focus frames of dialogs, and that with `fullscreen` draw full-screen windows on their canvas and hide the HUD strip
/// while one is open.
///
/// Fails when shader-placed HUDs exist, `hover` is set, or `fullscreen` is set but `pack_format` is unknown or has
/// no shader profile, since baked marker colors, HUD placement, hover glyphs, and full-screen canvases only render
/// correctly through these shaders. `hover` and `fullscreen` need a profile that draws them, pack_format 85-88 or 104.
pub fn emit(
    pack_format: Option<u32>,
    huds: &[&LaidOutHud],
    row_offsets: &[i32],
    hover: Option<HoverShader<'_>>,
    fullscreen: bool,
) -> Result<ShaderOutput> {
    let markers = segment_markers(huds)?;
    let rules = rules(huds, row_offsets, &markers);
    if rules.is_empty() && hover.is_none() && !fullscreen {
        return Ok(ShaderOutput::default());
    }
    let (option, remedy) = if fullscreen {
        ("the project has full-screen windows", "remove the full-screen windows")
    } else if rules.is_empty() {
        ("`coreShaders.hover` is enabled", "turn `coreShaders.hover` off")
    } else {
        ("`coreShaders.hud` is enabled with shader-placed HUDs", "remove the HUD `shader` placement")
    };

    let Some(pack_format) = pack_format else {
        return Err(Error::Validation(format!(
            "{option}, but Window could not determine pack_format; set the pack format or {remedy}"
        )));
    };

    let Some(profile) = ShaderProfile::for_pack_format(pack_format) else {
        return Err(Error::Validation(format!(
            "{option}, but pack_format {pack_format} has no core shader profile; target a supported pack format or \
             {remedy}"
        )));
    };

    if fullscreen && !profile.draws_hovers_and_fullscreens() {
        return Err(Error::Validation(format!(
            "full-screen windows are drawn by a core text shader Window generates only for {DRAWING_FORMATS}, but \
             the pack targets pack_format {pack_format}; target {DRAWING_FORMATS}, or remove the full-screen windows"
        )));
    }
    if hover.is_some() && !profile.draws_hovers_and_fullscreens() {
        return Err(Error::Validation(format!(
            "`coreShaders.hover` needs {DRAWING_FORMATS}, but the pack targets pack_format {pack_format}; \
             target a supported pack format or turn `coreShaders.hover` off"
        )));
    }

    let fallback = if rules.is_empty() { "" } else { ", so keep actionbar/bossbar/sidebar fallback enabled" };
    Ok(ShaderOutput {
        files: shader_files(profile, &rules, hover, fullscreen),
        warnings: vec![format!(
            "emitted generated core text shaders for {profile}; core shader overrides are \
             client-version-sensitive{fallback}"
        )],
    })
}

/// The `core/entity` vertex shader that draws the cursor of horse-mode full-screen windows, or `None` when
/// `pack_format` has no shaders for full-screen windows, which [`emit`] reports.
pub fn horse_entity_shader(pack_format: Option<u32>) -> Option<ShaderFile> {
    let profile = ShaderProfile::for_pack_format(pack_format?)?;
    profile.draws_hovers_and_fullscreens().then(|| shader_file("entity.vsh", profile.horse_entity_vertex()))
}

fn shader_files(
    profile: ShaderProfile,
    rules: &[HudShaderRule],
    hover: Option<HoverShader<'_>>,
    fullscreen: bool,
) -> Vec<ShaderFile> {
    profile.sources(rules, hover, fullscreen).into_iter().map(|(name, contents)| shader_file(name, contents)).collect()
}

fn shader_file(name: &str, contents: String) -> ShaderFile {
    ShaderFile { path: format!("assets/minecraft/shaders/core/{name}"), contents }
}
