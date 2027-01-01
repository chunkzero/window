use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::art::{ArtRefDto, ArtUse, intern};
use super::element::{ElementDto, check_shared, collect_handles, convert_children, intern_art};
use super::fullscreen::FullscreenDto;
use super::hud::HudDto;
use super::insets::InsetsDto;
use super::parse::{sprite_key, validate_name};
use super::{
    BuildOptions, CoreShaders, Experimental, HudGroup, PackTarget, ParsedProject, Replacement, SizeOptions, Vanilla,
    VanillaAnvil,
};
use crate::dialog;
use crate::ir::Handle;
use crate::model::{Art, FontDef, Footer, Fullscreen, Hud, Window};
use crate::surface::{ContainerKind, DIALOG, Surface};
use crate::{Error, Result};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProjectDto {
    /// The runtime sprite catalog: art values by sprite name.
    #[serde(default)]
    sprites: BTreeMap<String, ArtRefDto>,
    /// Bitmap text fonts by name.
    #[serde(default)]
    fonts: BTreeMap<String, FontDto>,
    #[serde(default)]
    windows: Vec<WindowDto>,
    #[serde(default)]
    huds: Vec<HudDto>,
    #[serde(default)]
    fullscreens: Vec<FullscreenDto>,
    #[serde(default)]
    options: OptionsDto,
    #[serde(default)]
    target: TargetDto,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct OptionsDto {
    #[serde(default)]
    core_shaders: CoreShadersDto,
    #[serde(default)]
    vanilla: VanillaDto,
    #[serde(default)]
    experimental: ExperimentalDto,
    #[serde(default)]
    size: SizeDto,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct SizeDto {
    #[serde(default)]
    report: bool,
    budget: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CoreShadersDto {
    #[serde(default)]
    hud: bool,
    #[serde(default)]
    hover: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExperimentalDto {
    #[serde(default)]
    anvil_updates: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct VanillaDto {
    #[serde(default)]
    anvil: VanillaAnvilDto,
    #[serde(default)]
    hud: VanillaHudDto,
    #[serde(rename = "slotHighlight")]
    slot_highlight: Option<TextureDto>,
}

/// A `vanilla` value: a catalog sprite name, `false` to blank, or `true` to keep.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum TextureDto {
    Flag(bool),
    Sprite(String),
}

impl TextureDto {
    fn into_replacement(self, path: &str) -> Result<Replacement> {
        Ok(match self {
            Self::Flag(true) => Replacement::Keep,
            Self::Flag(false) => Replacement::Blank,
            Self::Sprite(name) => Replacement::Sprite(sprite_key(&name, path)?),
        })
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct VanillaAnvilDto {
    field: Option<TextureDto>,
    background: Option<TextureDto>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct VanillaHudDto {
    hotbar: Option<bool>,
    health: Option<bool>,
    food: Option<bool>,
    armor: Option<bool>,
    air: Option<bool>,
    experience: Option<bool>,
    crosshair: Option<bool>,
}

impl VanillaHudDto {
    fn blanked(&self) -> BTreeSet<HudGroup> {
        [
            (self.hotbar, HudGroup::Hotbar),
            (self.health, HudGroup::Health),
            (self.food, HudGroup::Food),
            (self.armor, HudGroup::Armor),
            (self.air, HudGroup::Air),
            (self.experience, HudGroup::Experience),
            (self.crosshair, HudGroup::Crosshair),
        ]
        .into_iter()
        .filter_map(|(keep, group)| (keep == Some(false)).then_some(group))
        .collect()
    }
}

impl VanillaDto {
    fn into_options(self) -> Result<Vanilla> {
        let VanillaAnvilDto { field, background } = self.anvil;
        Ok(Vanilla {
            anvil: VanillaAnvil {
                field: field
                    .map(|field| field.into_replacement("vanilla.anvil.field"))
                    .transpose()?
                    .unwrap_or_default(),
                background: background
                    .map(|background| background.into_replacement("vanilla.anvil.background"))
                    .transpose()?,
            },
            blank_hud: self.hud.blanked(),
            slot_highlight: self
                .slot_highlight
                .map(|highlight| highlight.into_replacement("vanilla.slotHighlight"))
                .transpose()?
                .unwrap_or_default(),
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FontDto {
    texture: String,
    chars: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct TargetDto {
    pack_format: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowDto {
    name: String,
    /// The container of an inventory window, or `dialog`.
    container: String,
    #[serde(default)]
    bleed: InsetsDto,
    frame: Option<ArtRefDto>,
    #[serde(default)]
    children: Vec<ElementDto>,
    #[serde(default)]
    header: Vec<ElementDto>,
    footer: Option<FooterDto>,
    debug_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FooterDto {
    width: u32,
    children: Vec<ElementDto>,
}

impl ProjectDto {
    pub(super) fn into_project(self) -> Result<ParsedProject> {
        let mut art = Art::default();
        add_catalog(self.sprites, &mut art)?;
        let mut fonts = BTreeMap::new();
        for (name, font) in self.fonts {
            validate_name(&name, "font")?;
            fonts.insert(name, FontDef { texture: font.texture, chars: font.chars });
        }

        let windows = convert_windows(self.windows, &mut art)?;
        let huds = convert_huds(self.huds, &mut art)?;
        let fullscreens = convert_fullscreens(self.fullscreens, &mut art)?;
        let surfaces: Vec<(String, &BTreeMap<String, Handle>)> = windows
            .iter()
            .map(|w| (format!("window `{}`", w.name), &w.handles))
            .chain(huds.iter().map(|h| (format!("hud `{}`", h.name), &h.handles)))
            .chain(fullscreens.iter().map(|f| (format!("fullscreen `{}`", f.name), &f.handles)))
            .collect();
        for (owner, handles) in &surfaces {
            check_only(owner, handles, &art)?;
        }
        check_shared(surfaces.iter().map(|(owner, handles)| (owner.as_str(), *handles)))?;
        if self.options.size.budget == Some(0) {
            return Err(Error::Validation("`size.budget` must be a positive integer".into()));
        }
        Ok(ParsedProject {
            art,
            fonts,
            windows,
            huds,
            fullscreens,
            options: BuildOptions {
                core_shaders: CoreShaders {
                    hud: self.options.core_shaders.hud,
                    hover: self.options.core_shaders.hover,
                },
                vanilla: self.options.vanilla.into_options()?,
                experimental: Experimental { anvil_updates: self.options.experimental.anvil_updates },
                size: SizeOptions { report: self.options.size.report, budget: self.options.size.budget },
            },
            target: PackTarget { pack_format: self.target.pack_format },
        })
    }
}

/// Adds the runtime sprite catalog to the project's art.
fn add_catalog(sprites: BTreeMap<String, ArtRefDto>, art: &mut Art) -> Result<()> {
    let mut declared = BTreeMap::new();
    for (authored, value) in sprites {
        let name = sprite_key(&authored, "sprite")?;
        if let Some(first) = declared.insert(name.clone(), authored.clone()) {
            return Err(Error::Validation(format!("catalog sprites `{first}` and `{authored}` both become `{name}`")));
        }
        let ArtRefDto::Inline(inline) = value else {
            return Err(Error::Validation(format!("catalog sprite `{name}` must be an art value")));
        };
        let sprite = inline.sprite().map_err(|error| error.with_debug_name(Some(&name)))?;
        art.sprites.insert(name.clone(), sprite);
        art.runtime.insert(name);
    }
    Ok(())
}

/// Rejects a sprite handle narrowed to a sprite outside the runtime sprite catalog.
fn check_only(owner: &str, handles: &BTreeMap<String, Handle>, art: &Art) -> Result<()> {
    for (id, handle) in handles {
        if let Some(sprite) = handle.only.iter().find(|sprite| !art.sprites.contains_key(*sprite)) {
            return Err(Error::Validation(format!(
                "{owner}: sprite `{id}` lists `{sprite}` in `only`, which is not a catalog sprite"
            )));
        }
    }
    Ok(())
}

fn convert_windows(windows: Vec<WindowDto>, art: &mut Art) -> Result<Vec<Window>> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(windows.len());
    for window in windows {
        validate_name(&window.name, "window")?;
        if !seen.insert(window.name.clone()) {
            return Err(Error::Validation(format!("duplicate window name `{}`", window.name)));
        }
        let debug_name = window.debug_name.clone();
        out.push(window.into_window(art).map_err(|error| error.with_debug_name(debug_name.as_deref()))?);
    }
    Ok(out)
}

fn convert_huds(huds: Vec<HudDto>, art: &mut Art) -> Result<Vec<Hud>> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(huds.len());
    for hud in huds {
        validate_name(&hud.name, "hud")?;
        if !seen.insert(hud.name.clone()) {
            return Err(Error::Validation(format!("duplicate hud name `{}`", hud.name)));
        }
        let debug_name = hud.debug_name.clone();
        out.push(hud.into_hud(art).map_err(|error| error.with_debug_name(debug_name.as_deref()))?);
    }
    Ok(out)
}

fn convert_fullscreens(fullscreens: Vec<FullscreenDto>, art: &mut Art) -> Result<Vec<Fullscreen>> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(fullscreens.len());
    for fullscreen in fullscreens {
        validate_name(&fullscreen.name, "fullscreen")?;
        if !seen.insert(fullscreen.name.clone()) {
            return Err(Error::Validation(format!("duplicate fullscreen name `{}`", fullscreen.name)));
        }
        let debug_name = fullscreen.debug_name.clone();
        out.push(fullscreen.into_fullscreen(art).map_err(|error| error.with_debug_name(debug_name.as_deref()))?);
    }
    Ok(out)
}

impl WindowDto {
    fn into_window(mut self, art: &mut Art) -> Result<Window> {
        let surface = if self.container == DIALOG {
            Surface::Dialog
        } else {
            Surface::Container(ContainerKind::parse(&self.container).ok_or_else(|| {
                let valid: Vec<&str> = ContainerKind::ALL.iter().map(|k| k.id()).collect();
                Error::Validation(format!(
                    "window `{}` uses unknown container `{}`; valid ids: {}",
                    self.name,
                    self.container,
                    valid.join(", ")
                ))
            })?)
        };
        let owner = format!("{} `{}`", if surface == Surface::Dialog { "dialog" } else { "window" }, self.name);
        let in_window = |error: Error| match error {
            Error::Validation(message) => Error::Validation(format!("{owner}: {message}")),
            other => other,
        };
        intern(art, &mut self.frame, ArtUse::Frame).map_err(in_window)?;
        intern_art(&mut self.children, art).map_err(in_window)?;
        let mut children = self.children;
        let footer_width = self.footer.as_ref().map(|footer| footer.width);
        if let Some(width) = footer_width
            && (surface != Surface::Dialog || width == 0 || width > dialog::CANVAS.width)
        {
            return Err(Error::Validation(format!(
                "{owner} has a footer {width} px wide; only dialogs have one, at most {} px wide",
                dialog::CANVAS.width
            )));
        }
        if surface != Surface::Dialog && !self.header.is_empty() {
            return Err(Error::Validation(format!("{owner} has a header; only dialogs have one")));
        }
        // The header and the footer share the dialog's handles.
        let canvas_children = children.len();
        children.extend(self.header);
        let header_end = children.len();
        children.extend(self.footer.into_iter().flat_map(|footer| footer.children));
        intern_art(&mut children[canvas_children..], art).map_err(in_window)?;
        let handles = collect_handles(&mut children, &owner, false)?;
        let footer_children = children.split_off(header_end);
        let header_children = children.split_off(canvas_children);
        Ok(Window {
            name: self.name,
            surface,
            bleed: self.bleed.into_insets(),
            frame: self.frame.map(|frame| frame.name()).transpose()?,
            children: convert_children(children)?,
            header: convert_children(header_children)?,
            footer: footer_width
                .map(|width| Ok::<_, Error>(Footer { width, children: convert_children(footer_children)? }))
                .transpose()?,
            handles,
            debug_name: self.debug_name,
        })
    }
}
