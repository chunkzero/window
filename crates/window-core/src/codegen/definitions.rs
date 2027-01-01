//! Compiled UI entries (`WindowEntries`, `WindowHudEntries`, `WindowFullscreenEntries`) and the typed definitions
//! (`WindowDefinitions`, `WindowHudDefinitions`, `WindowFullscreenDefinitions`) views are constructed from.

use std::collections::BTreeMap;

use crate::manifest::{ArtEntry, DialogEntry, FullscreenEntry, HudEntry, Manifest, SlotEntry, WindowEntry};
use crate::pipeline::OutputFile;
use crate::{Error, Result};

use super::entries::{
    anvil_input_entry_expr, art_entry_expr, collection_entry_expr, control_entry_expr, fullscreen_canvas_entry_expr,
    fullscreen_surface_entry_expr, hud_surface_entry_expr, item_entry_expr, layers_expr,
    optional_hud_shader_entry_expr, region_entry_expr, slot_entry_expr, sprite_slot_entry_expr, strings_map,
    surface_entry_expr, switch_entry_expr,
};
use super::literals::{kt_string, string_map};
use super::naming::{self, EXPERIMENTAL_FULLSCREEN};
use super::writer::{Call, KotlinWriter, map_of};

const MANIFEST_PACKAGE: &str = "com.chunkzero.window.manifest";

pub(super) fn generate_window_definitions(manifest: &Manifest, package_name: &str) -> Result<OutputFile> {
    typed_definitions(package_name, "WindowDefinitions", "WindowDefinition", "window", manifest.windows.keys(), false)
}

pub(super) fn generate_hud_definitions(manifest: &Manifest, package_name: &str) -> Result<OutputFile> {
    typed_definitions(package_name, "WindowHudDefinitions", "HudDefinition", "HUD", manifest.huds.keys(), false)
}

pub(super) fn generate_fullscreen_definitions(manifest: &Manifest, package_name: &str) -> Result<OutputFile> {
    typed_definitions(
        package_name,
        "WindowFullscreenDefinitions",
        "FullscreenDefinition",
        "full-screen window",
        manifest.fullscreens.keys(),
        true,
    )
}

/// An `object` with one `class` property per UI name, resolved against `WindowPackData.manifest`. An `experimental` one
/// carries the full-screen opt-in marker.
fn typed_definitions<'a>(
    package_name: &str,
    object: &str,
    class: &str,
    noun: &str,
    names: impl IntoIterator<Item = &'a String>,
    experimental: bool,
) -> Result<OutputFile> {
    let marker = experimental.then(|| EXPERIMENTAL_FULLSCREEN.to_string());
    let imports = marker.into_iter().chain([format!("com.chunkzero.window.{class}")]);
    let mut w = KotlinWriter::file(package_name, imports);
    w.doc(format_args!("Typed {noun} definitions of this Window pack."));
    if experimental {
        w.line("@ExperimentalFullscreenApi");
    }
    w.open(format_args!("public object {object} {{"));
    let mut taken = BTreeMap::new();
    for name in names {
        let member = naming::definition_member(name);
        if !naming::is_valid_identifier(&member) {
            return Err(Error::Validation(format!("{noun} `{name}` maps to invalid Kotlin identifier `{member}`")));
        }
        if let Some(existing) = taken.insert(member.clone(), name) {
            return Err(Error::Validation(format!(
                "{noun}s `{existing}` and `{name}` both map to `{object}.{member}`"
            )));
        }
        w.line(format_args!("public val {member}: {class} = {class}(WindowPackData.manifest, {})", kt_string(name)));
    }
    w.close("}");
    Ok(OutputFile::text(format!("{object}.kt"), w.finish()))
}

pub(super) fn generate_window_entries(manifest: &Manifest, package_name: &str) -> OutputFile {
    let imports = window_imports(manifest).into_iter().map(|name| format!("{MANIFEST_PACKAGE}.{name}"));
    let mut w = KotlinWriter::file(package_name, imports);
    w.doc("Compiled window entries of this Window pack.");
    w.open("internal object WindowEntries {");
    entry_functions(&mut w, "WindowEntry", &manifest.windows, window_entry_expr);
    w.close("}");
    OutputFile::text("WindowEntries.kt", w.finish())
}

/// The `all` map of `entries`, and a function building each. The functions keep the JVM's 64 KB method size limit per
/// entry, where one initializer would share it across the pack.
fn entry_functions<T>(
    w: &mut KotlinWriter,
    class: &str,
    entries: &BTreeMap<String, T>,
    expr: impl Fn(&T, usize) -> String,
) {
    let function = |name: &str| format!("{}Entry()", naming::definition_member(name));
    let calls = entries.keys().map(|name| (kt_string(name), function(name)));
    w.property(format_args!("val all: Map<String, {class}>"), map_of(calls, 2));
    for (name, entry) in entries {
        w.blank();
        w.property(format_args!("private fun {}: {class}", function(name)), expr(entry, 2));
    }
}

/// Manifest classes referenced by the window entries, in import order.
fn window_imports(manifest: &Manifest) -> Vec<&'static str> {
    let any = |test: &dyn Fn(&WindowEntry) -> bool| manifest.windows.values().any(test);
    let dialogs = |test: &dyn Fn(&DialogEntry) -> bool| any(&|w| w.surface.dialog.as_ref().is_some_and(test));
    let has_slots = any(&|w| !w.slots.is_empty());
    let has_sprite_slots = any(&|w| {
        !w.sprite_slots.is_empty() || w.collections.values().any(|collection| !collection.selection.is_empty())
    });
    let has_hitbox = any(&|w| w.regions.values().any(|r| r.hitbox.is_some()));
    let has_tooltip = any(&|w| w.regions.values().any(|r| r.hitbox.as_ref().is_some_and(|h| h.tooltip.is_some())));
    let has_slot_refs = any(&|w| {
        w.regions.values().any(|r| !r.slots.is_empty())
            || w.items.values().any(|item| !item.slots.is_empty())
            || w.collections.values().any(|collection| !collection.slots.is_empty())
            || !w.inputs.is_empty()
    });
    let has_layers = any(&|w| {
        !w.layers.is_empty()
            || w.surface.dialog.as_ref().is_some_and(|d| {
                !d.header.layers.is_empty() || d.footer.as_ref().is_some_and(|footer| !footer.layers.is_empty())
            })
            || w.regions.values().any(|r| r.hover.as_ref().is_some_and(|h| !h.layers.is_empty()))
    });
    [
        (has_slots || has_sprite_slots, "Align"),
        (any(&|w| !w.collections.is_empty()), "CollectionEntry"),
        (dialogs(&|_| true), "DialogBodyEntry"),
        (dialogs(&|d| !d.cells.is_empty()), "DialogCellEntry"),
        (dialogs(&|d| d.cells.iter().any(|cell| cell.count.is_some())), "DialogCountEntry"),
        (dialogs(&|_| true), "DialogEntry"),
        (dialogs(&|d| d.footer.is_some()), "DialogFooterEntry"),
        (dialogs(&|_| true), "DialogHeaderEntry"),
        (any(&|w| !w.inputs.is_empty()), "AnvilInputEntry"),
        (any(&|w| !w.art.is_empty()), "ArtEntry"),
        (any(&|w| w.art.values().any(|art| art.bar.is_some())), "BarEntry"),
        (has_hitbox, "HitboxEntry"),
        (any(&|w| w.regions.values().any(|r| r.hover.is_some())), "HoverEntry"),
        (any(&|w| !w.items.is_empty()), "ItemEntry"),
        (has_layers, "LayerEntry"),
        (has_layers, "LayerKind"),
        (any(&|w| !w.regions.is_empty()), "RegionEntry"),
        (has_slot_refs, "SlotAreaEntry"),
        (has_slots, "SlotEntry"),
        (any(&|w| w.slots.values().any(|s| s.lines.is_some())), "SlotLinesEntry"),
        (has_slot_refs, "SlotRefEntry"),
        (has_sprite_slots, "SpriteSlotEntry"),
        (true, "SurfaceEntry"),
        (any(&|w| !w.switches.is_empty()), "SwitchCaseEntry"),
        (any(&|w| !w.switches.is_empty()), "SwitchEntry"),
        (any(&|w| w.slots.values().any(|s| s.overflow.is_some())), "TextOverflow"),
        (has_tooltip, "TooltipEntry"),
        (true, "WindowEntry"),
    ]
    .into_iter()
    .filter_map(|(used, name)| used.then_some(name))
    .collect()
}

fn window_entry_expr(window: &WindowEntry, level: usize) -> String {
    let inner = level + 1;
    let call = Call::new("WindowEntry", level)
        .arg("surface", surface_entry_expr(&window.surface, inner))
        .arg("static", kt_string(&window.static_text))
        .arg("slots", string_map(&window.slots, inner, slot_entry_expr))
        .arg("spriteSlots", string_map(&window.sprite_slots, inner, sprite_slot_entry_expr))
        .arg("regions", string_map(&window.regions, inner, region_entry_expr))
        .arg("items", string_map(&window.items, inner, item_entry_expr))
        .arg("collections", string_map(&window.collections, inner, collection_entry_expr))
        .arg("inputs", string_map(&window.inputs, inner, anvil_input_entry_expr));
    let call = if window.switches.is_empty() {
        call
    } else {
        call.arg("switches", string_map(&window.switches, inner, switch_entry_expr))
    };
    let call = with_art(call, &window.art, &window.tints, inner);
    if window.layers.is_empty() { call } else { call.arg("layers", layers_expr(&window.layers, inner)) }.finish()
}

/// Adds the `art` and `tints` arguments when there are any.
fn with_art(
    call: Call,
    art: &BTreeMap<String, ArtEntry>,
    tints: &BTreeMap<String, BTreeMap<String, String>>,
    level: usize,
) -> Call {
    let call = if art.is_empty() { call } else { call.arg("art", string_map(art, level, art_entry_expr)) };
    if tints.is_empty() { call } else { call.arg("tints", string_map(tints, level, strings_map)) }
}

pub(super) fn generate_hud_entries(manifest: &Manifest, package_name: &str) -> OutputFile {
    let switches = manifest.huds.values().any(|hud| !hud.switches.is_empty());
    let layers = manifest.huds.values().any(|hud| !hud.layers.is_empty());
    let any_slot = |test: &dyn Fn(&SlotEntry) -> bool| manifest.huds.values().any(|hud| hud.slots.values().any(test));
    let imports = [
        (true, "Align"),
        (manifest.huds.values().any(|hud| !hud.art.is_empty()), "ArtEntry"),
        (manifest.huds.values().any(|hud| hud.art.values().any(|art| art.bar.is_some())), "BarEntry"),
        (true, "HudEntry"),
        (true, "HudShaderEntry"),
        (true, "HudSurfaceEntry"),
        (layers, "LayerEntry"),
        (layers, "LayerKind"),
        (true, "SlotEntry"),
        (any_slot(&|slot| slot.lines.is_some()), "SlotLinesEntry"),
        (switches, "SwitchCaseEntry"),
        (switches, "SwitchEntry"),
        (any_slot(&|slot| slot.overflow.is_some()), "TextOverflow"),
    ];
    let imports = imports.into_iter().filter(|(used, _)| *used).map(|(_, name)| format!("{MANIFEST_PACKAGE}.{name}"));
    let mut w = KotlinWriter::file(package_name, imports);
    w.doc("Compiled HUD entries of this Window pack.");
    w.open("internal object WindowHudEntries {");
    entry_functions(&mut w, "HudEntry", &manifest.huds, hud_entry_expr);
    w.close("}");
    OutputFile::text("WindowHudEntries.kt", w.finish())
}

fn hud_entry_expr(hud: &HudEntry, level: usize) -> String {
    let inner = level + 1;
    let call = Call::new("HudEntry", level)
        .arg("surface", hud_surface_entry_expr(&hud.surface, inner))
        .arg("static", kt_string(&hud.static_text))
        .arg("slots", string_map(&hud.slots, inner, slot_entry_expr))
        .arg("shader", optional_hud_shader_entry_expr(hud.shader.as_ref(), inner));
    let call = if hud.switches.is_empty() {
        call
    } else {
        call.arg("switches", string_map(&hud.switches, inner, switch_entry_expr))
    };
    let call = with_art(call, &hud.art, &hud.tints, inner);
    if hud.layers.is_empty() { call } else { call.arg("layers", layers_expr(&hud.layers, inner)) }.finish()
}

/// The full-screen entries and the canvas contract, or `None` for a pack without full-screen windows.
pub(super) fn generate_fullscreen_entries(manifest: &Manifest, package_name: &str) -> Option<OutputFile> {
    let canvas = manifest.fullscreen_canvas.as_ref()?;
    let entries = manifest.fullscreens.values();
    let any = |test: &dyn Fn(&FullscreenEntry) -> bool| entries.clone().any(test);
    let any_slot = |test: &dyn Fn(&SlotEntry) -> bool| any(&|f| f.slots.values().any(test));
    let switches = any(&|f| !f.switches.is_empty());
    let layers = any(&|f| !f.layers.is_empty());
    let imports = [
        (any(&|f| !f.slots.is_empty() || f.controls.values().any(|control| control.tooltip.is_some())), "Align"),
        (any(&|f| !f.art.is_empty()), "ArtEntry"),
        (any(&|f| f.art.values().any(|art| art.bar.is_some())), "BarEntry"),
        (any(&|f| !f.controls.is_empty()), "ControlEntry"),
        (any(&|f| f.controls.values().any(|control| control.tooltip.is_some())), "ControlTooltipEntry"),
        (true, "CursorEntry"),
        (true, "FullscreenCanvasEntry"),
        (true, "FullscreenEntry"),
        (true, "FullscreenMode"),
        (true, "FullscreenSurfaceEntry"),
        (canvas.horse.is_some(), "HorseEntry"),
        (layers, "LayerEntry"),
        (layers, "LayerKind"),
        (any(&|f| !f.slots.is_empty() || f.controls.values().any(|control| control.tooltip.is_some())), "SlotEntry"),
        (any_slot(&|slot| slot.lines.is_some()), "SlotLinesEntry"),
        (switches, "SwitchCaseEntry"),
        (switches, "SwitchEntry"),
        (any_slot(&|slot| slot.overflow.is_some()), "TextOverflow"),
    ];
    let imports = imports.into_iter().filter(|(used, _)| *used).map(|(_, name)| format!("{MANIFEST_PACKAGE}.{name}"));
    let mut w = KotlinWriter::file(package_name, imports);
    w.doc("Compiled full-screen entries and canvas contract of this Window pack.");
    w.open("internal object WindowFullscreenEntries {");
    w.property("val canvas: FullscreenCanvasEntry", fullscreen_canvas_entry_expr(canvas, 2));
    w.blank();
    entry_functions(&mut w, "FullscreenEntry", &manifest.fullscreens, fullscreen_entry_expr);
    w.close("}");
    Some(OutputFile::text("WindowFullscreenEntries.kt", w.finish()))
}

fn fullscreen_entry_expr(fullscreen: &FullscreenEntry, level: usize) -> String {
    let inner = level + 1;
    let call = Call::new("FullscreenEntry", level)
        .arg("surface", fullscreen_surface_entry_expr(&fullscreen.surface, inner))
        .arg("static", kt_string(&fullscreen.static_text))
        .arg("staticMarker", kt_string(&fullscreen.static_marker))
        .arg("slots", string_map(&fullscreen.slots, inner, slot_entry_expr))
        .arg("controls", string_map(&fullscreen.controls, inner, control_entry_expr));
    let call = if fullscreen.switches.is_empty() {
        call
    } else {
        call.arg("switches", string_map(&fullscreen.switches, inner, switch_entry_expr))
    };
    let call = with_art(call, &fullscreen.art, &fullscreen.tints, inner);
    let call = if fullscreen.layers.is_empty() {
        call
    } else {
        call.arg("layers", layers_expr(&fullscreen.layers, inner))
            .arg("markers", strings_map(&fullscreen.markers, inner))
    };
    match &fullscreen.backdrop_marker {
        Some(marker) => call.arg("backdropMarker", kt_string(marker)),
        None => call,
    }
    .finish()
}
