//! Items as the client draws them in a slot: the item definition's model for the GUI, flat or 3D.
//!
//! Item definitions, models and textures come from the files the plugin supplies. [`Item::load`] reports the ones it
//! lacks, so the plugin can fetch them without knowing the formats. Models the client draws in code, such as chests
//! and heads, have no files to draw from.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::compose::Texture;
use crate::geometry::Point;
use crate::ir::Rgb;
use crate::{Error, Result};

use super::client::asset_path;
use super::{Canvas, multiply_rgba};

/// The GUI pixels an item covers in each direction.
const ITEM_SIZE: u32 = 16;
/// The most models a chain of parents may hold.
const MAX_PARENTS: usize = 64;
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

type Vec3 = [f32; 3];
/// The columns of a linear map, then its translation.
type Affine = [Vec3; 4];

const IDENTITY: Affine = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]];

/// Files by pack path, remembering which requested ones are absent.
pub(super) struct ItemFiles<'a> {
    files: &'a BTreeMap<String, Vec<u8>>,
    missing: RefCell<BTreeSet<String>>,
    /// The decoded textures by id, which many faces share.
    textures: RefCell<BTreeMap<String, Rc<Texture>>>,
}

impl<'a> ItemFiles<'a> {
    pub(super) fn new(files: &'a BTreeMap<String, Vec<u8>>) -> Self {
        Self { files, missing: RefCell::default(), textures: RefCell::default() }
    }

    pub(super) fn into_missing(self) -> BTreeSet<String> {
        self.missing.into_inner()
    }

    fn get(&self, path: &str) -> Option<&'a [u8]> {
        let file = self.files.get(path);
        if file.is_none() {
            self.missing.borrow_mut().insert(path.to_string());
        }
        file.map(Vec::as_slice)
    }

    fn json<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>> {
        let Some(bytes) = self.get(path) else { return Ok(None) };
        serde_json::from_slice(bytes)
            .map(Some)
            .map_err(|error| Error::Parse { path: path.to_string(), message: error.to_string() })
    }

    /// The texture `id`, or its first frame when it is animated. An absent one is the client's missing texture.
    fn texture(&self, id: &str) -> Result<Rc<Texture>> {
        if let Some(texture) = self.textures.borrow().get(id) {
            return Ok(texture.clone());
        }
        let path = asset_path(id, "textures", ".png");
        let texture = match self.get(&path) {
            Some(bytes) => {
                let texture = Texture::decode_png(bytes)
                    .map_err(|error| Error::Texture { path: path.clone(), message: error.to_string() })?;
                let metadata = self.json::<TextureMetadata>(&format!("{path}.mcmeta"))?;
                match metadata.and_then(|metadata| metadata.animation) {
                    Some(animation) => animation.first_frame(&texture),
                    None => texture,
                }
            }
            None => missing_texture(),
        };
        let texture = Rc::new(texture);
        self.textures.borrow_mut().insert(id.to_string(), texture.clone());
        Ok(texture)
    }
}

/// The magenta and black checkerboard the client draws in place of an absent texture.
fn missing_texture() -> Texture {
    let (black, magenta) = ([0, 0, 0, 255], [0xf8, 0, 0xf8, 255]);
    Texture { width: 2, height: 2, rgba: [black, magenta, magenta, black].concat() }
}

#[derive(Deserialize)]
struct TextureMetadata {
    animation: Option<Animation>,
}

#[derive(Deserialize)]
struct Animation {
    width: Option<u32>,
    height: Option<u32>,
    #[serde(default)]
    frames: Vec<Frame>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
enum Frame {
    Index(u32),
    Timed { index: u32 },
}

impl Animation {
    fn first_frame(&self, sheet: &Texture) -> Texture {
        let (width, height) = match (self.width, self.height) {
            (None, None) => (sheet.width.min(sheet.height), sheet.width.min(sheet.height)),
            (width, height) => (width.unwrap_or(sheet.width), height.unwrap_or(sheet.height)),
        };
        let (width, height) = (width.clamp(1, sheet.width.max(1)), height.clamp(1, sheet.height.max(1)));
        let index = match self.frames.first() {
            Some(Frame::Index(index) | Frame::Timed { index }) => *index,
            None => 0,
        };
        let columns = (sheet.width / width).max(1);
        let (left, top) = (index % columns * width, (index / columns).saturating_mul(height));
        let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (left + x, top.saturating_add(y))));
        Texture { width, height, rgba: pixels.flat_map(|(x, y)| sheet.get(x, y)).collect() }
    }
}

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
#[serde(untagged)]
enum Transformation {
    /// Row by row.
    Matrix([f32; 16]),
    Parts {
        translation: Vec3,
        left_rotation: Rotation,
        scale: Vec3,
        right_rotation: Rotation,
    },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
enum Rotation {
    Quaternion([f32; 4]),
    /// A turn by `angle` radians around `axis`.
    AxisAngle {
        angle: f32,
        axis: Vec3,
    },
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

#[derive(Deserialize)]
struct Model {
    parent: Option<String>,
    #[serde(default)]
    textures: BTreeMap<String, TextureRef>,
    elements: Option<Vec<Element>>,
    #[serde(default)]
    display: BTreeMap<String, Display>,
    gui_light: Option<String>,
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
enum TextureRef {
    Id(String),
    Options { sprite: String },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(default)]
struct Display {
    rotation: Vec3,
    translation: Vec3,
    scale: Vec3,
}

impl Default for Display {
    fn default() -> Self {
        Self { rotation: [0.0; 3], translation: [0.0; 3], scale: [1.0; 3] }
    }
}

#[derive(Clone, Deserialize)]
struct Element {
    from: Vec3,
    to: Vec3,
    rotation: Option<ElementRotation>,
    faces: BTreeMap<Direction, ElementFace>,
}

#[derive(Clone, Deserialize)]
struct ElementRotation {
    origin: Vec3,
    axis: Option<String>,
    #[serde(default)]
    angle: f32,
    #[serde(default)]
    x: f32,
    #[serde(default)]
    y: f32,
    #[serde(default)]
    z: f32,
    #[serde(default)]
    rescale: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Direction {
    #[serde(alias = "bottom")]
    Down,
    #[serde(alias = "top")]
    Up,
    North,
    South,
    West,
    East,
}

#[derive(Clone, Deserialize)]
struct ElementFace {
    texture: String,
    uv: Option<[f32; 4]>,
    #[serde(default)]
    rotation: i32,
    #[serde(default = "no_tint")]
    tintindex: i32,
}

fn no_tint() -> i32 {
    -1
}

/// A model with everything its parents give it.
#[derive(Default)]
struct ResolvedModel {
    textures: BTreeMap<String, TextureRef>,
    elements: Option<Vec<Element>>,
    display: Option<Display>,
    gui_light: Option<String>,
    /// Whether the model is a flat sprite of its `layer` textures.
    generated: bool,
}

/// The id with its namespace, `minecraft` when it has none.
fn qualified(id: &str) -> String {
    if id.contains(':') { id.to_string() } else { format!("minecraft:{id}") }
}

fn is(kind: &str, name: &str) -> bool {
    kind.strip_prefix("minecraft:").unwrap_or(kind) == name
}

impl Item {
    /// The item `id`, or `None` when a file it needs is absent or the client draws it in code.
    pub(super) fn load(files: &ItemFiles<'_>, id: &str) -> Result<Option<Self>> {
        let Some(definition) = files.json::<ItemDefinition>(&asset_path(id, "items", ".json"))? else {
            return Ok(None);
        };
        let mut faces = Vec::new();
        let complete = add_item_model(files, &definition.model, &IDENTITY, &mut faces)?;
        Ok(complete.then_some(Self { faces }))
    }

    /// Whether `files` holds a definition of the item `id`.
    pub(super) fn exists(files: &BTreeMap<String, Vec<u8>>, id: &str) -> bool {
        files.contains_key(&asset_path(id, "items", ".json"))
    }

    /// Draws the item in the slot whose GUI top-left is `at`, on a canvas scaled up `scale` times.
    pub(super) fn draw(&self, canvas: &mut Canvas, at: Point, scale: u32) {
        let size = ITEM_SIZE * scale;
        let left = (at.x - canvas.origin.x) * scale as i32;
        let top = (at.y - canvas.origin.y) * scale as i32;
        let mut fragments: Vec<Vec<(f32, [u8; 4])>> = vec![Vec::new(); (size * size) as usize];
        for face in &self.faces {
            face.rasterize(size, scale as f32, &mut fragments);
        }
        for (i, mut pixel) in (0..).zip(fragments) {
            // Farthest first. The sort is stable, so of two faces in one plane the later one draws on top.
            pixel.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (x, y) = (left + (i % size) as i32, top + (i / size) as i32);
            if x >= 0 && y >= 0 {
                for (_, rgba) in pixel {
                    canvas.texture.blend(x as u32, y as u32, rgba);
                }
            }
        }
    }
}

/// Adds the faces of `model`. Returns `false` when some part of it cannot be drawn.
fn add_item_model(files: &ItemFiles<'_>, model: &ItemModel, parent: &Affine, faces: &mut Vec<Face>) -> Result<bool> {
    let transform = match &model.transformation {
        Some(transformation) => compose(parent, &transformation.matrix()),
        None => *parent,
    };
    let kind = model.kind.as_str();
    let property = model.property.as_deref().unwrap_or_default();
    let chosen = if is(kind, "model") {
        let Some(serde_json::Value::String(id)) = &model.model else { return Ok(false) };
        return add_model(files, id, &model.tints, &transform, faces);
    } else if is(kind, "composite") {
        for part in &model.models {
            if !add_item_model(files, part, &transform, faces)? {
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
        Some(chosen) => add_item_model(files, chosen, &transform, faces),
        None => Ok(true),
    }
}

fn add_model(
    files: &ItemFiles<'_>,
    id: &str,
    tints: &[Tint],
    transform: &Affine,
    faces: &mut Vec<Face>,
) -> Result<bool> {
    let Some(model) = resolve_model(files, id)? else { return Ok(false) };
    let colors = tints.iter().map(|tint| tint.color(files)).collect::<Result<Vec<_>>>()?;
    let view = compose(&model.display.unwrap_or_default().matrix(), transform);
    let lights = if model.gui_light.as_deref() == Some("front") { &FRONT_LIGHTS } else { &SIDE_LIGHTS };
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

/// The model `id` with its parents applied, or `None` when a file is absent or the client draws it in code.
fn resolve_model(files: &ItemFiles<'_>, id: &str) -> Result<Option<ResolvedModel>> {
    let mut resolved = ResolvedModel::default();
    let mut next = Some(qualified(id));
    for _ in 0..MAX_PARENTS {
        let Some(id) = next else { return Ok(Some(resolved)) };
        match id.as_str() {
            "minecraft:builtin/generated" => {
                resolved.generated = resolved.elements.is_none();
                resolved.gui_light = resolved.gui_light.or(Some("front".to_string()));
                return Ok(Some(resolved));
            }
            "minecraft:builtin/entity" => return Ok(None),
            _ => {}
        }
        let Some(model) = files.json::<Model>(&asset_path(&id, "models", ".json"))? else { return Ok(None) };
        for (name, texture) in model.textures {
            resolved.textures.entry(name).or_insert(texture);
        }
        resolved.elements = resolved.elements.or(model.elements);
        resolved.display = resolved.display.or(model.display.get("gui").copied());
        resolved.gui_light = resolved.gui_light.or(model.gui_light);
        next = model.parent.as_deref().filter(|parent| !parent.is_empty()).map(qualified);
    }
    Err(Error::Validation(format!("the parents of item model `{id}` form a cycle")))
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
    /// Adds the depth and color of each pixel of a `size`-pixel square slot whose center the face covers.
    fn rasterize(&self, size: u32, scale: f32, fragments: &mut [Vec<(f32, [u8; 4])>]) {
        let determinant = self.u[0] * self.v[1] - self.u[1] * self.v[0];
        if determinant.abs() < 1e-6 {
            return;
        }
        let [left, top, right, bottom] = self.uv;
        for row in 0..size {
            for column in 0..size {
                let x = (column as f32 + 0.5) / scale - 8.0 - self.origin[0];
                let y = 8.0 - (row as f32 + 0.5) / scale - self.origin[1];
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
                    fragments[(row * size + column) as usize].push((depth, multiply_rgba(pixel, self.color)));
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

impl Display {
    /// Maps the unit cube to the view, centered on the slot.
    fn matrix(&self) -> Affine {
        let [x, y, z] = self.rotation.map(f32::to_radians);
        let rotation = compose(&rotate(0, x), &compose(&rotate(1, y), &rotate(2, z)));
        let translation = self.translation.map(|c| c.clamp(-80.0, 80.0) / 16.0);
        let scaled = compose(&rotation, &scale(self.scale.map(|c| c.clamp(-4.0, 4.0))));
        let centered = compose(&scaled, &translate([-0.5; 3]));
        compose(&translate(translation), &centered)
    }
}

impl Transformation {
    fn matrix(&self) -> Affine {
        match self {
            Self::Matrix(m) => std::array::from_fn(|column| std::array::from_fn(|row| m[row * 4 + column])),
            Self::Parts { translation, left_rotation, scale: by, right_rotation } => {
                let turned = compose(&scale(*by), &right_rotation.matrix());
                compose(&translate(*translation), &compose(&left_rotation.matrix(), &turned))
            }
        }
    }
}

impl Rotation {
    fn matrix(self) -> Affine {
        let [x, y, z, w] = match self {
            Self::Quaternion(quaternion) => quaternion,
            Self::AxisAngle { angle, axis } => {
                let (sin, cos) = (angle / 2.0).sin_cos();
                let [x, y, z] = normalize(axis).map(|c| c * sin);
                [x, y, z, cos]
            }
        };
        quaternion([x, y, z, w])
    }
}

impl ElementRotation {
    fn apply(&self, point: Vec3) -> Vec3 {
        let angles = match self.axis.as_ref().map(|axis| axis.to_ascii_lowercase()).as_deref() {
            Some("x") => [self.angle, 0.0, 0.0],
            Some("y") => [0.0, self.angle, 0.0],
            Some("z") => [0.0, 0.0, self.angle],
            _ => [self.x, self.y, self.z],
        };
        let [x, y, z] = angles.map(f32::to_radians);
        let rotation = compose(&rotate(2, z), &compose(&rotate(1, y), &rotate(0, x)));
        // Rescaling stretches each axis until the rotated unit cube fills the original one again.
        let rescale = |axis: usize| 1.0 / rotation[axis].iter().fold(0.0f32, |most, c| most.max(c.abs()));
        let stretch = if self.rescale { [rescale(0), rescale(1), rescale(2)] } else { [1.0; 3] };
        let local = sub(point, self.origin);
        add(apply(&rotation, std::array::from_fn(|i| local[i] * stretch[i])), self.origin)
    }
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] + b[i])
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn normalize(a: Vec3) -> Vec3 {
    let length = dot(a, a).sqrt();
    if length == 0.0 { a } else { a.map(|c| c / length) }
}

/// Applies the linear part of `m` to `p`.
fn turn(m: &Affine, p: Vec3) -> Vec3 {
    std::array::from_fn(|i| m[0][i] * p[0] + m[1][i] * p[1] + m[2][i] * p[2])
}

fn apply(m: &Affine, p: Vec3) -> Vec3 {
    add(turn(m, p), m[3])
}

/// The map applying `inner`, then `outer`.
fn compose(outer: &Affine, inner: &Affine) -> Affine {
    [turn(outer, inner[0]), turn(outer, inner[1]), turn(outer, inner[2]), apply(outer, inner[3])]
}

fn translate(by: Vec3) -> Affine {
    [IDENTITY[0], IDENTITY[1], IDENTITY[2], by]
}

fn scale([x, y, z]: Vec3) -> Affine {
    [[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z], [0.0; 3]]
}

/// A turn by `angle` radians around axis 0 (x), 1 (y) or 2 (z).
fn rotate(axis: usize, angle: f32) -> Affine {
    let (sin, cos) = angle.sin_cos();
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut m = IDENTITY;
    (m[a][a], m[a][b], m[b][a], m[b][b]) = (cos, sin, -sin, cos);
    m
}

fn quaternion([x, y, z, w]: [f32; 4]) -> Affine {
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)],
        [2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w)],
        [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)],
        [0.0; 3],
    ]
}
