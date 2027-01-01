//! The engine's entry point: bytes in, pack artifacts out.
//!
//! Orchestrates authored model → layout → compose → font → bake → compiled
//! definition. This is the only API the rpp plugin (or any other host) needs.
//!
//! The public entry points decode textures and solve layout, then hand the
//! laid-out IR to the backend, which runs in stages: compose static layers and
//! allocate glyph codepoints, compile each window, HUD, and full-screen window, emit
//! fonts, core shaders, and the full-screen contract, and build the manifest and
//! debug descriptor.

use std::collections::{BTreeMap, BTreeSet};

use crate::authoring::{BuildOptions, PackTarget, ParsedProject};
use crate::compose::Texture;
use crate::font::{shifted_suffix, spacer_table, text_font_suffix};
use crate::geometry::Size;
use crate::hud::HoverShader;
use crate::ir::{LaidOutFullscreen, LaidOutHud, LaidOutWindow, SlotIr};
use crate::manifest::{HudEntry, Manifest, SpriteEntry, VERSION, WindowEntry};
use crate::size::{Part, SizeLedger};
use crate::text_font::TextFonts;
use crate::{Error, Result, text_font, vanilla};

mod anvil;
mod bars;
mod dialog;
mod fonts;
mod fullscreen;
mod glyphs;
mod hover;
mod hover_fonts;
mod hud;
mod inventory;
mod items;
mod metrics;
pub mod preview;
mod sprites;
mod switches;
mod tooltip_box;
mod vanilla_hud;
mod window;

#[cfg(test)]
mod tests;

pub use dialog::scene::dialog_item_files;
use sprites::RuntimeSpriteAsset;
pub(crate) use sprites::texture_source_path;

/// Everything the engine needs to compile a Window project.
#[derive(Clone, Debug)]
pub struct CompileInput {
    /// Resource namespace for emitted fonts/textures (default `"window"`).
    pub namespace: String,
    /// Pack-source files keyed by pack-source-relative forward-slash path. PNGs
    /// are decoded for sprite and frame references, and the item definitions and
    /// models that [`dialog_item_files`] asks for are read for dialogs; TypeScript source files are
    /// handled by the rpp plugin before this input reaches the compiler.
    pub files: BTreeMap<String, Vec<u8>>,
}

impl CompileInput {
    /// A `CompileInput` with default namespace and manifest path.
    pub fn new(files: BTreeMap<String, Vec<u8>>) -> Self {
        Self { namespace: "window".into(), files }
    }
}

/// One file to write into the pack output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputFile {
    /// Pack-output-relative forward-slash path.
    pub path: String,
    /// File contents.
    pub contents: FileContents,
}

impl OutputFile {
    pub fn text(path: impl Into<String>, contents: String) -> Self {
        Self { path: path.into(), contents: FileContents::Text(contents) }
    }

    pub fn binary(path: impl Into<String>, contents: Vec<u8>) -> Self {
        Self { path: path.into(), contents: FileContents::Binary(contents) }
    }
}

/// Output file contents, kept as text when the compiler generates text so hosts can skip byte handling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileContents {
    Text(String),
    Binary(Vec<u8>),
}

impl FileContents {
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Text(text) => text.as_bytes(),
            Self::Binary(bytes) => bytes,
        }
    }
}

/// The result of a successful compile.
#[derive(Clone, Debug)]
pub struct CompileOutput {
    /// Files to emit (font providers, glyph textures, item models, shaders).
    pub files: Vec<OutputFile>,
    /// Non-fatal findings to surface to the user.
    pub warnings: Vec<String>,
    /// The typed runtime/codegen contract built from the authored project.
    pub manifest: Manifest,
    /// The size of each emitted file by part, for [`crate::size::SizeReport`].
    pub sizes: SizeLedger,
}

/// Compile a TypeScript-authored Window project into pack artifacts.
///
/// Fails on the first error; warnings are accumulated in the output. Decoding
/// every `.png` is simpler than tracing references and harmless: unused decodes
/// are dropped.
pub fn compile_project(project: &ParsedProject, input: &CompileInput) -> Result<CompileOutput> {
    let textures = decode_textures(&input.files)?;

    let texture_size = |path: &str| -> Option<Size> { textures.get(path).map(|t| Size::new(t.width, t.height)) };
    let text_fonts = text_font::resolve(&project.fonts, &textures)?;
    let windows = crate::layout::solve(project, &texture_size, &text_fonts)?;
    let huds = crate::layout::solve_huds(project, &texture_size, &text_fonts)?;
    let fullscreens = crate::layout::solve_fullscreens(project, &texture_size, &text_fonts)?;
    let runtime_sprites = sprites::runtime_sprite_assets(project, &textures, &input.namespace)?;

    let assets =
        Assets { textures: &textures, runtime_sprites: &runtime_sprites, text_fonts: &text_fonts, files: &input.files };
    let output =
        compile_layouts(&windows, &huds, &fullscreens, &assets, &input.namespace, &project.target, &project.options)?;
    let validation = crate::validation::validate_compiled(&output, &input.files);
    if !validation.is_valid() {
        return Err(Error::Validation(validation.to_string()));
    }
    Ok(output)
}

/// Compile a project JSON payload produced by the plugin.
pub fn compile_project_json(project_json: &[u8], input: &CompileInput) -> Result<CompileOutput> {
    let project = crate::authoring::project_from_json(project_json)?;
    compile_project(&project, input)
}

fn decode_textures(files: &BTreeMap<String, Vec<u8>>) -> Result<BTreeMap<String, Texture>> {
    let mut textures = BTreeMap::new();
    for (path, bytes) in files {
        if path.to_ascii_lowercase().ends_with(".png") {
            let texture = Texture::decode_png(bytes)
                .map_err(|_| Error::Texture { path: path.clone(), message: "failed to decode PNG".into() })?;
            textures.insert(path.clone(), texture);
        }
    }
    Ok(textures)
}

/// Decoded assets the backend draws laid-out windows and HUDs with.
struct Assets<'a> {
    textures: &'a BTreeMap<String, Texture>,
    runtime_sprites: &'a BTreeMap<String, RuntimeSpriteAsset>,
    text_fonts: &'a TextFonts,
    /// Every source file, among which are the item definitions and models dialogs show.
    files: &'a BTreeMap<String, Vec<u8>>,
}

/// Compile laid-out windows, HUDs, and full-screen windows into pack artifacts. Each
/// kind is processed by name; output files are sorted by path.
fn compile_layouts(
    windows: &[LaidOutWindow],
    huds: &[LaidOutHud],
    fullscreens: &[LaidOutFullscreen],
    assets: &Assets<'_>,
    namespace: &str,
    target: &PackTarget,
    options: &BuildOptions,
) -> Result<CompileOutput> {
    validate_namespace(namespace)?;
    let mut windows: Vec<&LaidOutWindow> = windows.iter().collect();
    windows.sort_by(|a, b| a.name.cmp(&b.name));
    let mut huds: Vec<&LaidOutHud> = huds.iter().collect();
    huds.sort_by(|a, b| a.name.cmp(&b.name));
    let mut fullscreens: Vec<&LaidOutFullscreen> = fullscreens.iter().collect();
    fullscreens.sort_by(|a, b| a.name.cmp(&b.name));
    if !options.core_shaders.hud
        && let Some(hud) = huds.iter().find(|h| h.shader.is_some())
    {
        return Err(Error::Validation(format!(
            "HUD `{}` uses `shader` placement, but `coreShaders.hud` is disabled; set `coreShaders: {{ hud: true }}` \
             in the Window plugin options or remove the HUD `shader` placement",
            hud.name
        )));
    }

    let Assets { textures, runtime_sprites, text_fonts, files } = *assets;
    let uses_runtime_sprites = uses_runtime_sprites(&windows);
    if uses_runtime_sprites && runtime_sprites.is_empty() {
        return Err(Error::Validation("runtime sprite slots require at least one catalog sprite".into()));
    }
    let mut composites = glyphs::compose_layers(&windows, &huds, &fullscreens, textures)?;
    let mut field_warnings = Vec::new();
    for (w, layers) in windows.iter().zip(&mut composites.windows) {
        anvil::check_title(w, options.experimental.anvil_updates, &mut field_warnings)?;
        anvil::open_field(w, layers, &mut field_warnings);
    }
    let used_sprites = uses_runtime_sprites.then_some(runtime_sprites);
    let hover = options.core_shaders.hover;
    if !hover {
        hover::check_disabled(&windows)?;
    }
    let hover_keys = hover.then(|| hover::glyph_keys(&windows)).into_iter().flatten();
    let codepoints =
        glyphs::allocate_codepoints(&windows, &huds, &fullscreens, &composites, textures, used_sprites, hover_keys)?;
    let mut ctx = CompileContext::new(namespace, textures, runtime_sprites, text_fonts, codepoints);
    ctx.hover = hover;
    ctx.warnings.extend(field_warnings);
    let has_anvil_input = windows.iter().any(|w| !w.inputs.is_empty());
    for file in anvil::vanilla_files(runtime_sprites, &options.vanilla.anvil, has_anvil_input)? {
        ctx.push(Part::Vanilla, file);
    }
    for file in vanilla_hud::blank_sprites(&options.vanilla.blank_hud, target.pack_format)? {
        ctx.push(Part::Vanilla, file);
    }
    for file in hover::slot_highlight_files(runtime_sprites, &options.vanilla.slot_highlight, target.pack_format)? {
        ctx.push(Part::Vanilla, file);
    }
    if hover {
        ctx.emit_hover_tooltip_style()?;
    }

    let sprites = if uses_runtime_sprites { sprites::sprite_entries(&mut ctx) } else { BTreeMap::new() };
    let mut window_entries = BTreeMap::new();
    for (w, comp) in windows.iter().zip(&composites.windows) {
        window_entries.insert(w.name.clone(), window::compile_window(&mut ctx, w, comp)?);
    }
    dialog::scene::emit_scenes(&mut ctx, &windows, files)?;
    let markers = crate::hud::segment_markers(&huds)?;
    let mut hud_entries = BTreeMap::new();
    let mut row_offsets = Vec::with_capacity(huds.len());
    for (h, comp) in huds.iter().zip(&composites.huds) {
        let entry = hud::compile_hud(&mut ctx, h, comp, &markers)?;
        row_offsets.push(entry.shader.as_ref().map_or(0, |shader| shader.row_offset));
        hud_entries.insert(h.name.clone(), entry);
    }
    let mut contract = fullscreen::Contract::default();
    let mut fullscreen_entries = BTreeMap::new();
    for (f, comp) in fullscreens.iter().zip(&composites.fullscreens) {
        fullscreen_entries.insert(f.name.clone(), fullscreen::compile_fullscreen(&mut ctx, f, comp, &mut contract)?);
    }
    let fullscreen_canvas = if fullscreens.is_empty() {
        None
    } else {
        fullscreen::emit_crosshair_marker(&mut ctx, &options.vanilla.blank_hud)?;
        Some(fullscreen::emit_contract(&mut ctx, target.pack_format, contract)?)
    };

    // The glyph sheets of text fonts drawn only in hovers are emitted with the other fonts.
    fonts::emit_fonts(&mut ctx)?;
    let hover = if hover { Some(ctx.emit_hover_fonts(files)?) } else { None };
    let dialogs = windows.iter().any(|w| w.dialog.is_some());
    let hover_shader = hover.as_ref().map(|(_, cells)| HoverShader { cells, dialogs });
    // Shader-placed HUDs were rejected above unless `coreShaders.hud` is on, so without it `huds` holds no rule.
    hud::emit_shader_files(&mut ctx, target.pack_format, &huds, &row_offsets, hover_shader, !fullscreens.is_empty())?;
    let mut manifest = ctx.manifest(sprites, window_entries, hud_entries);
    manifest.fullscreens = fullscreen_entries;
    manifest.fullscreen_canvas = fullscreen_canvas;
    manifest.hover_fonts = hover.map(|(fonts, _)| fonts);
    ctx.finish(manifest)
}

fn uses_runtime_sprites(windows: &[&LaidOutWindow]) -> bool {
    windows.iter().any(|w| {
        !w.sprite_slots.is_empty() || w.collections.iter().any(|collection| collection.selected_sprite.is_some())
    })
}

/// Validate that `namespace` matches `^[a-z0-9_]+$`.
fn validate_namespace(namespace: &str) -> Result<()> {
    if !namespace.is_empty() && namespace.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
        Ok(())
    } else {
        Err(Error::Validation(format!("namespace `{namespace}` must match ^[a-z0-9_]+$")))
    }
}

/// Build-wide state shared by the compile stages. Static bitmap providers are
/// pushed in compile order (windows, then HUDs), which fixes the main font's
/// provider order.
struct CompileContext<'a> {
    namespace: &'a str,
    textures: &'a BTreeMap<String, Texture>,
    runtime_sprites: &'a BTreeMap<String, RuntimeSpriteAsset>,
    text_fonts: &'a TextFonts,
    codepoints: BTreeMap<String, u32>,
    files: Vec<OutputFile>,
    sizes: SizeLedger,
    warnings: Vec<String>,
    bitmap_providers: Vec<serde_json::Value>,
    shift_offsets: BTreeSet<i32>,
    text_font_offsets: BTreeSet<(&'a str, i32)>,
    /// The catalog sprites each sprite font, by vertical offset, can show.
    sprite_fonts: BTreeMap<i32, BTreeSet<String>>,
    /// `coreShaders.hover`: whether regions draw hovers.
    hover: bool,
    /// The glyphs taking the clicks of dialog cells emitted so far.
    hit_glyphs: BTreeSet<String>,
    /// The hover glyphs emitted so far.
    hover_glyphs: BTreeSet<char>,
    /// The text fonts hovers draw with.
    hover_text_fonts: BTreeSet<&'a str>,
}

impl<'a> CompileContext<'a> {
    fn new(
        namespace: &'a str,
        textures: &'a BTreeMap<String, Texture>,
        runtime_sprites: &'a BTreeMap<String, RuntimeSpriteAsset>,
        text_fonts: &'a TextFonts,
        codepoints: BTreeMap<String, u32>,
    ) -> Self {
        Self {
            namespace,
            textures,
            runtime_sprites,
            text_fonts,
            codepoints,
            files: Vec::new(),
            sizes: SizeLedger::default(),
            warnings: Vec::new(),
            bitmap_providers: Vec::new(),
            shift_offsets: BTreeSet::new(),
            text_font_offsets: BTreeSet::new(),
            sprite_fonts: BTreeMap::new(),
            hover: false,
            hit_glyphs: BTreeSet::new(),
            hover_glyphs: BTreeSet::new(),
            hover_text_fonts: BTreeSet::new(),
        }
    }

    /// Adds `file` to the output, attributed to `part`.
    fn push(&mut self, part: Part, file: OutputFile) {
        self.sizes.record(part, &file);
        self.files.push(file);
    }

    /// Registers the font `slot` draws with at vertical offset `k` and returns its id.
    fn text_font(&mut self, slot: &SlotIr, k: i32) -> Result<String> {
        let Some(name) = slot.font.as_deref() else {
            self.shift_offsets.insert(k);
            return Ok(format!("{}:{}", self.namespace, shifted_suffix(k)));
        };
        self.font_row(name, k, &format!("slot `{}`", slot.name))
    }

    /// Registers text font `name`, which `user` draws with at vertical offset `k`, and returns its id.
    fn font_row(&mut self, name: &str, k: i32, user: &str) -> Result<String> {
        let name = self.known_font(name, user)?;
        self.text_font_offsets.insert((name, k));
        Ok(format!("{}:{}", self.namespace, text_font_suffix(name, k)))
    }

    /// Registers the hover font `slot` draws with and returns its id.
    fn hover_text_font(&mut self, slot: &SlotIr) -> Result<String> {
        let name =
            slot.font.as_deref().map(|name| self.known_font(name, &format!("slot `{}`", slot.name))).transpose()?;
        self.hover_text_fonts.extend(name);
        Ok(hover_fonts::hover_font(self.namespace, name))
    }

    fn known_font(&self, name: &str, user: &str) -> Result<&'a str> {
        let found = self.text_fonts.get_key_value(name);
        found
            .map(|(name, _)| name.as_str())
            .ok_or_else(|| Error::Validation(format!("{user} uses unknown font `{name}`")))
    }

    /// Registers the sprite font drawn at vertical offset `k` for a slot that can show the `only` sprites (any catalog
    /// sprite when empty) and returns its id.
    fn sprite_font(&mut self, k: i32, only: &[String]) -> String {
        let shown = self.sprite_fonts.entry(k).or_default();
        if only.is_empty() {
            shown.extend(self.runtime_sprites.keys().cloned());
        } else {
            shown.extend(only.iter().cloned());
        }
        format!("{}:sprite_{}", self.namespace, shifted_suffix(k))
    }

    fn manifest(
        &self,
        sprites: BTreeMap<String, SpriteEntry>,
        windows: BTreeMap<String, WindowEntry>,
        huds: BTreeMap<String, HudEntry>,
    ) -> Manifest {
        let namespace = self.namespace;
        let text_advances: BTreeMap<char, u32> = vanilla::advances().collect();
        let text_glyph_widths: BTreeMap<char, u32> = vanilla::glyph_widths().collect();
        let font_metrics = fonts::font_metrics(self, &text_advances, &text_glyph_widths);
        Manifest {
            version: VERSION,
            namespace: namespace.to_string(),
            font: format!("{namespace}:ui"),
            spacers: spacer_table(),
            text_advances,
            text_glyph_widths,
            font_metrics,
            sprites,
            windows,
            huds,
            fullscreens: BTreeMap::new(),
            fullscreen_canvas: None,
            hover_fonts: None,
        }
    }

    /// Sort the files and append the debug descriptor built over them.
    fn finish(self, manifest: Manifest) -> Result<CompileOutput> {
        let mut files = self.files;
        files.sort_by(|a, b| a.path.cmp(&b.path));
        let debug_descriptor = crate::debug::DebugDescriptor::build(&manifest, &files)?;
        let debug = OutputFile::text(crate::debug::output_path(self.namespace), debug_descriptor.to_json()?);
        let mut sizes = self.sizes;
        sizes.record(Part::Debug, &debug);
        files.push(debug);
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(CompileOutput { files, warnings: self.warnings, manifest, sizes })
    }
}
