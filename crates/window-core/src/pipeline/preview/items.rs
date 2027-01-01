//! Items as the client draws them in a slot: the item definition's model for the GUI, flat or 3D.
//!
//! Item definitions, models and textures come from the files the plugin supplies. [`Item::load`] reports the ones it
//! lacks, so the plugin can fetch them without knowing the formats. Models the client draws in code, such as chests
//! and heads, have no files to draw from.

use std::collections::BTreeMap;
use std::rc::Rc;

use serde::Deserialize;

use crate::Result;
use crate::compose::Texture;
use crate::geometry::Rect;
use crate::ir::Rgb;

use super::super::items::{
    Affine, Direction, Element, ElementFace, IDENTITY, ItemFiles, TextureRef, Transformation, Vec3, add, apply,
    compose, cross, definition_path, dot, is, missing_texture, normalize, resolve_model, sub, turn,
};
use super::{Canvas, multiply_rgba};

/// The opacity below which the client discards a pixel.
const ALPHA_CUTOFF: u8 = 26;
/// The directions of the two lights on a 3D item, in view space with y up.
const SIDE_LIGHTS: [Vec3; 2] = [[-0.9334, 0.2627, -0.2443], [-0.1036, 0.9766, 0.1884]];
/// The same for an item lit from the front, as flat ones are.
const FRONT_LIGHTS: [Vec3; 2] = [[-0.2225, 0.1715, 0.9597], [-0.2150, 0.9718, 0.0966]];
/// The most layers a flat item has.
const MAX_LAYERS: usize = 5;
const AMBIENT_LIGHT: f32 = 0.4;
const LIGHT_POWER: f32 = 0.6;

/// An item's textured faces, in the 16-unit space of its slot with y up and z toward the viewer.
pub(super) struct Item {
    faces: Vec<Face>,
}

struct Face {
    texture: Rc<Texture>,
    /// The position of texture coordinate (0, 0), and the change along each texture axis.
    origin: Vec3,
    u: Vec3,
    v: Vec3,
    /// The texture coordinates, from 0 to 1, at the face's edges: left, top, right, bottom.
    uv: [f32; 4],
    color: [u8; 4],
}

#[derive(Deserialize)]
struct ItemDefinition {
    model: ItemModel,
}

/// An item model, reduced to what decides its look in a slot of a plain, unused stack.
#[derive(Clone, Deserialize)]
struct ItemModel {
    #[serde(rename = "type")]
    kind: String,
    model: Option<serde_json::Value>,
    #[serde(default)]
    models: Vec<ItemModel>,
    #[serde(default)]
    tints: Vec<Tint>,
    property: Option<String>,
    on_true: Option<Box<ItemModel>>,
    on_false: Option<Box<ItemModel>>,
    #[serde(default)]
    cases: Vec<SelectCase>,
    #[serde(default)]
    entries: Vec<RangeEntry>,
    scale: Option<f32>,
    normalize: Option<bool>,
    fallback: Option<Box<ItemModel>>,
    transformation: Option<Transformation>,
}

#[derive(Clone, Deserialize)]
struct SelectCase {
    when: serde_json::Value,
    model: ItemModel,
}

#[derive(Clone, Deserialize)]
struct RangeEntry {
    threshold: f32,
    model: ItemModel,
}

#[derive(Clone, Deserialize)]
struct Tint {
    #[serde(rename = "type")]
    kind: String,
    value: Option<TintColor>,
    default: Option<TintColor>,
    #[serde(default)]
    temperature: f32,
    #[serde(default)]
    downfall: f32,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
enum TintColor {
    /// ARGB, as a signed or unsigned integer.
    Packed(i64),
    Channels(Vec3),
}

/// Where an item is drawn, which decides how the client lights and clips it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Place {
    /// An inventory slot, in which each item has its own lights and is cut off at the edges.
    Slot,
    /// A cell of a dialog, whose items are one item lit from the front.
    Cell,
}

impl Item {
    /// The item `id`, or `None` when a file it needs is absent or the client draws it in code.
    pub(super) fn load(files: &ItemFiles<'_>, id: &str, place: Place) -> Result<Option<Self>> {
        let Some(definition) = files.json::<ItemDefinition>(&definition_path(id))? else { return Ok(None) };
        let mut faces = Vec::new();
        let complete = add_item_model(files, &definition.model, &IDENTITY, place, &mut faces)?;
        Ok(complete.then_some(Self { faces }))
    }

    /// Whether `files` holds a definition of the item `id`.
    pub(super) fn exists(files: &BTreeMap<String, Vec<u8>>, id: &str) -> bool {
        files.contains_key(&definition_path(id))
    }

    /// Draws the item in the square `slot` of the GUI, on a canvas scaled up `scale` times.
    pub(super) fn draw(&self, canvas: &mut Canvas, slot: &Rect, scale: u32, place: Place) {
        let size = slot.width * scale;
        let unit = size as f32 / 16.0;
        let left = (slot.x - canvas.origin.x) * scale as i32;
        let top = (slot.y - canvas.origin.y) * scale as i32;
        let area = match place {
            Place::Slot => Rect::new(0, 0, size, size),
            Place::Cell => Rect::new(-left, -top, canvas.texture.width, canvas.texture.height),
        };
        let mut fragments = BTreeMap::new();
        for face in &self.faces {
            face.rasterize(&area, unit, &mut fragments);
        }
        for ((y, x), mut pixel) in fragments {
            // Farthest first. The sort is stable, so of two faces in one plane the later one draws on top.
            pixel.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (x, y) = (left + x, top + y);
            if x >= 0 && y >= 0 {
                for (_, rgba) in pixel {
                    canvas.texture.blend(x as u32, y as u32, rgba);
                }
            }
        }
    }
}

/// The depth and color of everything an item draws on a pixel, by its row and column from the corner of the slot.
type Fragments = BTreeMap<(i32, i32), Vec<(f32, [u8; 4])>>;

/// Adds the faces of `model`. Returns `false` when some part of it cannot be drawn.
fn add_item_model(
    files: &ItemFiles<'_>,
    model: &ItemModel,
    parent: &Affine,
    place: Place,
    faces: &mut Vec<Face>,
) -> Result<bool> {
    let transform = match &model.transformation {
        Some(transformation) => compose(parent, &transformation.matrix()),
        None => *parent,
    };
    let kind = model.kind.as_str();
    let property = model.property.as_deref().unwrap_or_default();
    let chosen = if is(kind, "model") {
        let Some(serde_json::Value::String(id)) = &model.model else { return Ok(false) };
        return add_model(files, id, &model.tints, &transform, place, faces);
    } else if is(kind, "composite") {
        for part in &model.models {
            if !add_item_model(files, part, &transform, place, faces)? {
                return Ok(false);
            }
        }
        return Ok(true);
    } else if is(kind, "condition") {
        // Of the client's conditions, only this one holds for an unused stack in a slot.
        if is(property, "view_entity") { model.on_true.as_deref() } else { model.on_false.as_deref() }
    } else if is(kind, "select") {
        let value = match property.strip_prefix("minecraft:").unwrap_or(property) {
            "display_context" => Some("gui"),
            "charge_type" => Some("none"),
            "main_hand" => Some("right"),
            "context_entity_type" => Some("player"),
            _ => None,
        };
        let matches = |when: &serde_json::Value| when.as_str().zip(value).is_some_and(|(when, value)| is(when, value));
        let case = model.cases.iter().find(|case| match &case.when {
            serde_json::Value::Array(values) => values.iter().any(matches),
            when => matches(when),
        });
        case.map(|case| &case.model).or(model.fallback.as_deref())
    } else if is(kind, "range_dispatch") {
        let value = match is(property, "count") {
            // A single item, of a stack that holds 64.
            true if model.normalize.unwrap_or(true) => 1.0 / 64.0,
            true => 1.0,
            false => 0.0,
        };
        let value = value * model.scale.unwrap_or(1.0);
        let reached = model.entries.iter().filter(|entry| entry.threshold <= value);
        let entry = reached.max_by(|a, b| a.threshold.total_cmp(&b.threshold));
        entry.map(|entry| &entry.model).or(model.fallback.as_deref())
    } else {
        return Ok(is(kind, "empty") || is(kind, "bundle/selected_item"));
    };
    match chosen {
        Some(chosen) => add_item_model(files, chosen, &transform, place, faces),
        None => Ok(true),
    }
}

fn add_model(
    files: &ItemFiles<'_>,
    id: &str,
    tints: &[Tint],
    transform: &Affine,
    place: Place,
    faces: &mut Vec<Face>,
) -> Result<bool> {
    let Some(model) = resolve_model(files, id)? else { return Ok(false) };
    let colors = tints.iter().map(|tint| tint.color(files)).collect::<Result<Vec<_>>>()?;
    let view = compose(&model.display.unwrap_or_default().matrix(), transform);
    let front = place == Place::Cell || model.gui_light.as_deref() == Some("front");
    let lights = if front { &FRONT_LIGHTS } else { &SIDE_LIGHTS };
    let elements = match model.elements {
        Some(elements) => elements,
        None if model.generated => layers(&model.textures),
        None => return Ok(true),
    };
    for element in &elements {
        for (direction, face) in &element.faces {
            let texture = match texture_id(&model.textures, &face.texture) {
                Some(id) => files.texture(id)?,
                None => Rc::new(missing_texture()),
            };
            let tint = usize::try_from(face.tintindex).ok().and_then(|index| colors.get(index)).copied();
            faces.extend(place_face(element, *direction, face, texture, tint, &view, lights));
        }
    }
    Ok(true)
}

/// The texture id the reference `name` leads to.
fn texture_id<'a>(textures: &'a BTreeMap<String, TextureRef>, name: &'a str) -> Option<&'a str> {
    let mut name = name;
    for _ in 0..=textures.len() {
        // A face may omit the `#` of the texture it refers to.
        let key = name.strip_prefix('#').unwrap_or(name);
        name = match textures.get(key) {
            Some(TextureRef::Id(id) | TextureRef::Options { sprite: id }) => id,
            None => return None,
        };
        if !name.starts_with('#') {
            return Some(name);
        }
    }
    None
}

/// The flat sprites of a generated model, `layer0` first.
fn layers(textures: &BTreeMap<String, TextureRef>) -> Vec<Element> {
    let names = (0..MAX_LAYERS).map(|layer| format!("layer{layer}")).take_while(|name| textures.contains_key(name));
    (0..)
        .zip(names)
        .map(|(tintindex, name)| {
            let face = ElementFace { texture: format!("#{name}"), uv: None, rotation: 0, tintindex };
            Element {
                from: [0.0, 0.0, 7.5],
                to: [16.0, 16.0, 8.5],
                rotation: None,
                faces: BTreeMap::from([(Direction::South, face)]),
            }
        })
        .collect()
}

/// `face` of `element` seen through `view`, or `None` when it faces away.
fn place_face(
    element: &Element,
    direction: Direction,
    face: &ElementFace,
    texture: Rc<Texture>,
    tint: Option<Rgb>,
    view: &Affine,
    lights: &[Vec3; 2],
) -> Option<Face> {
    let ([x0, y0, z0], [x1, y1, z1]) = (element.from, element.to);
    // The corners at the face's top left, bottom left and top right, and its texture coordinates unless it has some.
    let (corners, uv) = match direction {
        Direction::Down => ([[x0, y0, z1], [x0, y0, z0], [x1, y0, z1]], [x0, 16.0 - z1, x1, 16.0 - z0]),
        Direction::Up => ([[x0, y1, z0], [x0, y1, z1], [x1, y1, z0]], [x0, z0, x1, z1]),
        Direction::North => ([[x1, y1, z0], [x1, y0, z0], [x0, y1, z0]], [16.0 - x1, 16.0 - y1, 16.0 - x0, 16.0 - y0]),
        Direction::South => ([[x0, y1, z1], [x0, y0, z1], [x1, y1, z1]], [x0, 16.0 - y1, x1, 16.0 - y0]),
        Direction::West => ([[x0, y1, z0], [x0, y0, z0], [x0, y1, z1]], [z0, 16.0 - y1, z1, 16.0 - y0]),
        Direction::East => ([[x1, y1, z1], [x1, y0, z1], [x1, y1, z0]], [16.0 - z1, 16.0 - y1, 16.0 - z0, 16.0 - y0]),
    };
    let corners = corners.map(|corner| element.rotation.as_ref().map_or(corner, |rotation| rotation.apply(corner)));
    let facing = nearest_axis(normal(corners));
    let corners = corners.map(|corner| apply(view, corner.map(|c| c / 16.0)).map(|c| c * 16.0));
    if normal(corners)[2] <= 1e-4 {
        return None;
    }
    let [top_left, bottom_left, top_right] = corners;
    let (mut origin, mut u, mut v) = (top_left, sub(top_right, top_left), sub(bottom_left, top_left));
    // The texture turns clockwise on the face.
    for _ in 0..face.rotation.rem_euclid(360) / 90 {
        (origin, u, v) = (add(origin, u), v, u.map(|c| -c));
    }
    let light = brightness(lights, normalize(turn(view, facing)));
    let tint = tint.unwrap_or(Rgb::new(255, 255, 255));
    let shade = |channel: u8| (f32::from(channel) * light).round() as u8;
    let color = [shade(tint.r), shade(tint.g), shade(tint.b), 255];
    Some(Face { texture, origin, u, v, uv: face.uv.unwrap_or(uv).map(|c| c / 16.0), color })
}

/// The direction the front of a face with these top left, bottom left and top right corners points in.
fn normal([top_left, bottom_left, top_right]: [Vec3; 3]) -> Vec3 {
    normalize(cross(sub(bottom_left, top_left), sub(top_right, top_left)))
}

/// The axis direction closest to `normal`, by which the client lights a face however its element is rotated.
fn nearest_axis(normal: Vec3) -> Vec3 {
    let axes = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]].map(|axis| axis.map(|c| c as f32));
    // The first of equally close ones.
    axes.into_iter().fold([0.0; 3], |best, axis| if dot(axis, normal) > dot(best, normal) { axis } else { best })
}

/// How brightly the client's two `lights` light a surface facing `normal`.
fn brightness(lights: &[Vec3; 2], normal: Vec3) -> f32 {
    let lit: f32 = lights.iter().map(|light| dot(*light, normal).max(0.0)).sum();
    (AMBIENT_LIGHT + LIGHT_POWER * lit).min(1.0)
}

impl Face {
    /// Adds each pixel in `area`, measured from the corner of the slot, whose center the face covers. A unit of the
    /// slot is `unit` pixels wide.
    fn rasterize(&self, area: &Rect, unit: f32, fragments: &mut Fragments) {
        let determinant = self.u[0] * self.v[1] - self.u[1] * self.v[0];
        if determinant.abs() < 1e-6 {
            return;
        }
        let [left, top, right, bottom] = self.uv;
        // The pixels from the leftmost to the rightmost corner, or from the topmost to the bottommost.
        let span = |origin: f32, u: f32, v: f32, from: i32, to: i32| {
            let corners = [origin, origin + u, origin + v, origin + u + v].map(|c| (c + 8.0) * unit);
            let least = corners.iter().fold(f32::INFINITY, |least, c| least.min(*c));
            let most = corners.iter().fold(f32::NEG_INFINITY, |most, c| most.max(*c));
            (least.floor() as i32).max(from)..(most.ceil() as i32).min(to)
        };
        let columns = span(self.origin[0], self.u[0], self.v[0], area.x, area.right());
        for row in span(-self.origin[1], -self.u[1], -self.v[1], area.y, area.bottom()) {
            for column in columns.clone() {
                let x = (column as f32 + 0.5) / unit - 8.0 - self.origin[0];
                let y = 8.0 - (row as f32 + 0.5) / unit - self.origin[1];
                let s = (x * self.v[1] - y * self.v[0]) / determinant;
                let t = (y * self.u[0] - x * self.u[1]) / determinant;
                if !(0.0..1.0).contains(&s) || !(0.0..1.0).contains(&t) {
                    continue;
                }
                let texel = |from: f32, to: f32, at: f32, size: u32| {
                    let texel = ((from + (to - from) * at) * size as f32).floor();
                    texel.clamp(0.0, size.saturating_sub(1) as f32) as u32
                };
                let pixel = self
                    .texture
                    .get(texel(left, right, s, self.texture.width), texel(top, bottom, t, self.texture.height));
                if pixel[3] >= ALPHA_CUTOFF {
                    let depth = self.origin[2] + s * self.u[2] + t * self.v[2];
                    let fragment = (depth, multiply_rgba(pixel, self.color));
                    fragments.entry((row, column)).or_default().push(fragment);
                }
            }
        }
    }
}

impl Tint {
    /// The color of a stack without components.
    fn color(&self, files: &ItemFiles<'_>) -> Result<Rgb> {
        if is(&self.kind, "grass") {
            let map = files.texture("minecraft:colormap/grass")?;
            let temperature = self.temperature.clamp(0.0, 1.0);
            let downfall = self.downfall.clamp(0.0, 1.0) * temperature;
            let [r, g, b, _] = map.get(((1.0 - temperature) * 255.0) as u32, ((1.0 - downfall) * 255.0) as u32);
            return Ok(Rgb::new(r, g, b));
        }
        Ok(match self.value.or(self.default) {
            Some(TintColor::Packed(color)) => {
                let [_, r, g, b] = (color as u32).to_be_bytes();
                Rgb::new(r, g, b)
            }
            Some(TintColor::Channels(channels)) => {
                let [r, g, b] = channels.map(|c| (c * 255.0).round() as u8);
                Rgb::new(r, g, b)
            }
            None => Rgb::new(255, 255, 255),
        })
    }
}
