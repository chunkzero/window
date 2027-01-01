//! The item that draws every item of a dialog page.
//!
//! Its model has, for every cell, the models the cell can show, of which the stack's `custom_model_data` picks one. A
//! model is the definition of the item it stands for, with each of its parts moved from the middle of a slot to the
//! cell. The client applies what the part itself says about menus last, so a part is moved by the map that has the
//! wanted effect after that: for the client's map `D` and the move `P`, that is `D⁻¹ P D`.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::compose::Texture;
use crate::dialog::{CANVAS, SCENE_CENTER};
use crate::geometry::Rect;
use crate::ir::{CellIr, DialogIr, LaidOutWindow};
use crate::size::Part;
use crate::{Error, Result};

use super::super::items::{
    Affine, IDENTITY, ItemFiles, Transformation, compose, definition_path, gui_display, invert, is, scale, translate,
};
use super::super::{CompileContext, OutputFile};

/// The item model drawing the items of the dialog `name`.
pub(super) fn id(namespace: &str, name: &str) -> String {
    format!("{namespace}:dialog/{name}")
}

/// Whether `dialog` shows items.
pub(super) fn drawn(dialog: &DialogIr) -> bool {
    dialog.cells.iter().any(|cell| !cell.models.is_empty())
}

/// The paths of the files `files` lacks to move the items `models` to their cells. Files name further files, so supply
/// these and ask again until none is new.
pub fn dialog_item_files(files: &BTreeMap<String, Vec<u8>>, models: &[String]) -> Result<Vec<String>> {
    let mut parts = Parts::new(files);
    for model in models {
        parts.item(model, &IDENTITY)?;
    }
    Ok(parts.files.into_missing().into_iter().collect())
}

/// Emits the item of every dialog in `windows` that shows items. `files` has the definitions and models they need.
pub(in crate::pipeline) fn emit_scenes(
    ctx: &mut CompileContext<'_>,
    windows: &[&LaidOutWindow],
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    let mut parts = Parts::new(files);
    let mut emitted = false;
    for window in windows {
        let Some(dialog) = window.dialog.as_ref().filter(|dialog| drawn(dialog)) else { continue };
        let mut models = vec![backdrop(ctx.namespace)];
        for (index, cell) in dialog.cells.iter().enumerate().filter(|(_, cell)| !cell.models.is_empty()) {
            models.push(cell_model(&mut parts, index, cell).map_err(|error| in_dialog(&window.name, error))?);
        }
        let item = json!({ "oversized_in_gui": true, "model": { "type": "minecraft:composite", "models": models } });
        let path = definition_path(&id(ctx.namespace, &window.name));
        ctx.push(Part::Scene, OutputFile::text(path, item.to_string()));
        emitted = true;
    }
    if emitted {
        emit_backdrop_model(ctx)?;
    }
    Ok(())
}

fn in_dialog(name: &str, error: Error) -> Error {
    match error {
        Error::Parse { path, message } => Error::Parse { path, message: format!("{message} (in dialog `{name}`)") },
        error => Error::Validation(format!("dialog `{name}`: {error}")),
    }
}

/// An invisible sheet over the canvas. As the first part of the scene it has the client light all of it from the front,
/// and it keeps the area the client draws the scene in the same, whichever items show: without it, a few small items
/// would count as one of the size of a slot and be cut off outside of it.
fn backdrop(namespace: &str) -> Value {
    let canvas = Rect::new(0, 0, CANVAS.width, CANVAS.height);
    let size = [canvas.width as f32 / 16.0, canvas.height as f32 / 16.0, 1.0];
    let stretched = compose(&scale(size), &translate([-0.5; 3]));
    let placed = compose(&to_center_of(&canvas), &stretched);
    // The model has no `display`, which centers its unit cube and no more.
    let transformation = compose(&translate([0.5; 3]), &placed);
    json!({
        "type": "minecraft:model", "model": format!("{namespace}:dialog_scene"), "transformation": matrix(&transformation),
    })
}

fn emit_backdrop_model(ctx: &mut CompileContext<'_>) -> Result<()> {
    let namespace = ctx.namespace;
    // The client collects the textures of items from this directory.
    let texture = format!("{namespace}:item/dialog_scene");
    let model = json!({
        "gui_light": "front",
        "textures": { "particle": texture, "blank": texture },
        "elements": [{ "from": [0, 0, 8], "to": [16, 16, 8], "faces": { "south": { "texture": "#blank" } } }],
    });
    ctx.push(Part::Scene, OutputFile::text(format!("assets/{namespace}/models/dialog_scene.json"), model.to_string()));
    let blank = Texture::transparent(16, 16).encode_png()?;
    ctx.push(Part::Scene, OutputFile::binary(format!("assets/{namespace}/textures/item/dialog_scene.png"), blank));
    Ok(())
}

/// What draws the item of cell `index`: nothing unless the stack names one of the models of `cell`.
fn cell_model(parts: &mut Parts<'_>, index: usize, cell: &CellIr) -> Result<Value> {
    let size = cell.rect.width as f32 / 16.0;
    let place = compose(&to_center_of(&cell.rect), &scale([size; 3]));
    let mut cases = Vec::with_capacity(cell.models.len());
    for model in &cell.models {
        let item = parts.item(model, &place)?;
        if let Some(path) = parts.files.first_missing() {
            return Err(Error::Validation(format!(
                "item model `{model}` needs `{path}`, which neither the pack nor the client has; add it to the pack, or \
                 set the Window plugin option `clientAssets` to a Minecraft client jar when it is an item of the game"
            )));
        }
        cases.push(json!({ "when": model, "model": item }));
    }
    Ok(json!({
        "type": "minecraft:select",
        "property": "minecraft:custom_model_data",
        "index": index,
        "cases": cases,
        "fallback": { "type": "minecraft:empty" },
    }))
}

/// The move from the middle of the scene to the middle of `rect`, in the units of an item, with y up.
fn to_center_of(rect: &Rect) -> Affine {
    let x = rect.x as f32 + rect.width as f32 / 2.0 - SCENE_CENTER.x as f32;
    let y = rect.y as f32 + rect.height as f32 / 2.0 - SCENE_CENTER.y as f32;
    translate([x / 16.0, -y / 16.0, 0.0])
}

/// The parts of item definitions, moved.
struct Parts<'a> {
    files: ItemFiles<'a>,
    definitions: BTreeMap<String, Value>,
    /// How the client places each model in a menu.
    views: BTreeMap<String, Affine>,
}

#[derive(Deserialize)]
struct Definition {
    model: Value,
}

impl<'a> Parts<'a> {
    fn new(files: &'a BTreeMap<String, Vec<u8>>) -> Self {
        Self { files: ItemFiles::new(files), definitions: BTreeMap::new(), views: BTreeMap::new() }
    }

    /// The model in the definition of the item `id`, moved by `place`. Absent files are left to [`Self::files`].
    fn item(&mut self, id: &str, place: &Affine) -> Result<Value> {
        let model = match self.definitions.get(id) {
            Some(model) => model.clone(),
            None => {
                let definition = self.files.json::<Definition>(&definition_path(id))?;
                let Some(Definition { model }) = definition else { return Ok(Value::Null) };
                self.definitions.insert(id.to_string(), model.clone());
                model
            }
        };
        self.part(model, &IDENTITY, place)
            .map_err(|message| Error::Validation(format!("item model `{id}` cannot be drawn in a dialog: {message}")))
    }

    /// `part` of a definition moved by `place`, where its parents move it by `parents`. Only the models at the ends
    /// of the definition keep a `transformation`.
    fn part(&mut self, part: Value, parents: &Affine, place: &Affine) -> std::result::Result<Value, String> {
        let Value::Object(mut part) = part else {
            return Err("its definition has a part that is not an object".into());
        };
        let kind = part.get("type").and_then(Value::as_str).unwrap_or_default().to_string();
        let own = match part.remove("transformation") {
            Some(own) => {
                let own: Transformation =
                    serde_json::from_value(own).map_err(|_| "it has an invalid `transformation`".to_string())?;
                compose(parents, &own.matrix())
            }
            None => *parents,
        };
        let model = if is(&kind, "model") { Some("model") } else { is(&kind, "special").then_some("base") };
        if let Some(key) = model {
            let Some(Value::String(id)) = part.get(key) else { return Err(format!("a `{kind}` part has no `{key}`")) };
            let view = self.view(id)?;
            let back = invert(&view).ok_or_else(|| format!("the gui display of model `{id}` has a scale of 0"))?;
            let moved = compose(&compose(&back, &compose(place, &view)), &own);
            part.insert("transformation".into(), matrix(&moved));
            return Ok(Value::Object(part));
        }
        for (key, value) in &mut part {
            match (key.as_str(), value) {
                ("on_true" | "on_false" | "fallback", value) => *value = self.part(value.take(), &own, place)?,
                ("models", Value::Array(models)) => {
                    for model in models {
                        *model = self.part(model.take(), &own, place)?;
                    }
                }
                ("cases" | "entries", Value::Array(cases)) => {
                    for case in cases {
                        if let Some(model) = case.get_mut("model") {
                            *model = self.part(model.take(), &own, place)?;
                        }
                    }
                }
                _ => {}
            }
        }
        // The client fills in a cube that shows an error, in the middle of the scene.
        if is(&kind, "select") || is(&kind, "range_dispatch") {
            part.entry("fallback").or_insert_with(|| json!({ "type": "minecraft:empty" }));
        }
        Ok(Value::Object(part))
    }

    fn view(&mut self, model: &str) -> std::result::Result<Affine, String> {
        if let Some(view) = self.views.get(model) {
            return Ok(*view);
        }
        let display = gui_display(&self.files, model).map_err(|error| error.to_string())?;
        let view = display.unwrap_or_default().matrix();
        self.views.insert(model.to_string(), view);
        Ok(view)
    }
}

/// `m` as the client reads it: 16 numbers, row by row.
fn matrix(m: &Affine) -> Value {
    let number = |value: f32| {
        let rounded = (f64::from(value) * 1e5).round() / 1e5;
        if rounded.fract() == 0.0 { json!(rounded as i64) } else { json!(rounded) }
    };
    let rows = (0..3).flat_map(|row| m.iter().map(move |column| column[row]));
    rows.chain([0.0, 0.0, 0.0, 1.0]).map(number).collect()
}

#[cfg(test)]
mod tests;
