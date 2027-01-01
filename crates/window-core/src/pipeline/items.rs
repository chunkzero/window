//! The item definitions and models of the pack, or else of the client, and how the client places them in a menu.
//!
//! Files come from whoever has them. [`ItemFiles`] remembers the ones it lacks, so they can be fetched without knowing
//! the formats.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::compose::Texture;
use crate::{Error, Result};

mod affine;

pub(super) use affine::*;

/// The most models a chain of parents may hold.
const MAX_PARENTS: usize = 64;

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

    /// One of the files that were requested and are absent.
    pub(super) fn first_missing(&self) -> Option<String> {
        self.missing.borrow().first().cloned()
    }

    fn get(&self, path: &str) -> Option<&'a [u8]> {
        let file = self.files.get(path);
        if file.is_none() {
            self.missing.borrow_mut().insert(path.to_string());
        }
        file.map(Vec::as_slice)
    }

    pub(super) fn json<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>> {
        let Some(bytes) = self.get(path) else { return Ok(None) };
        serde_json::from_slice(bytes)
            .map(Some)
            .map_err(|error| Error::Parse { path: path.to_string(), message: error.to_string() })
    }

    /// The texture `id`, or its first frame when it is animated. An absent one is the client's missing texture.
    pub(super) fn texture(&self, id: &str) -> Result<Rc<Texture>> {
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
pub(super) fn missing_texture() -> Texture {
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

/// The `transformation` of an item model, which moves it before the client places it.
#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub(super) enum Transformation {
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
pub(super) enum Rotation {
    Quaternion([f32; 4]),
    /// A turn by `angle` radians around `axis`.
    AxisAngle {
        angle: f32,
        axis: Vec3,
    },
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
pub(super) enum TextureRef {
    Id(String),
    Options { sprite: String },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(default)]
pub(super) struct Display {
    pub(super) rotation: Vec3,
    pub(super) translation: Vec3,
    pub(super) scale: Vec3,
}

impl Default for Display {
    fn default() -> Self {
        Self { rotation: [0.0; 3], translation: [0.0; 3], scale: [1.0; 3] }
    }
}

#[derive(Clone, Deserialize)]
pub(super) struct Element {
    pub(super) from: Vec3,
    pub(super) to: Vec3,
    pub(super) rotation: Option<ElementRotation>,
    pub(super) faces: BTreeMap<Direction, ElementFace>,
}

#[derive(Clone, Deserialize)]
pub(super) struct ElementRotation {
    pub(super) origin: Vec3,
    pub(super) axis: Option<String>,
    #[serde(default)]
    pub(super) angle: f32,
    #[serde(default)]
    pub(super) x: f32,
    #[serde(default)]
    pub(super) y: f32,
    #[serde(default)]
    pub(super) z: f32,
    #[serde(default)]
    pub(super) rescale: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Direction {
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
pub(super) struct ElementFace {
    pub(super) texture: String,
    pub(super) uv: Option<[f32; 4]>,
    #[serde(default)]
    pub(super) rotation: i32,
    #[serde(default = "no_tint")]
    pub(super) tintindex: i32,
}

fn no_tint() -> i32 {
    -1
}

/// A model with everything its parents give it.
#[derive(Default)]
pub(super) struct ResolvedModel {
    pub(super) textures: BTreeMap<String, TextureRef>,
    pub(super) elements: Option<Vec<Element>>,
    pub(super) display: Option<Display>,
    pub(super) gui_light: Option<String>,
    /// Whether the model is a flat sprite of its `layer` textures.
    pub(super) generated: bool,
}

/// The id with its namespace, `minecraft` when it has none.
pub(super) fn qualified(id: &str) -> String {
    if id.contains(':') { id.to_string() } else { format!("minecraft:{id}") }
}

pub(super) fn is(kind: &str, name: &str) -> bool {
    kind.strip_prefix("minecraft:").unwrap_or(kind) == name
}

/// The path of the file defining the item `id`.
pub(super) fn definition_path(id: &str) -> String {
    asset_path(id, "items", ".json")
}

/// The path of the resource `id`, whose namespace defaults to `minecraft`, in the pack or the client jar.
pub(super) fn asset_path(id: &str, directory: &str, extension: &str) -> String {
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    format!("assets/{namespace}/{directory}/{path}{extension}")
}

/// A model in a chain of parents.
enum Ancestor {
    File(Model),
    /// The flat sprite of the textures of its children.
    Generated,
    /// What the client draws in code.
    Entity,
    Missing,
}

impl Ancestor {
    fn load(files: &ItemFiles<'_>, id: &str) -> Result<Self> {
        let path = asset_path(id, "models", ".json");
        Ok(match id {
            "minecraft:builtin/generated" => Self::Generated,
            "minecraft:builtin/entity" => Self::Entity,
            // In a menu these add nothing to the above, so the flat items of a pack need no file of the client.
            "minecraft:item/generated" | "minecraft:item/handheld" if !files.files.contains_key(&path) => {
                Self::Generated
            }
            _ => files.json::<Model>(&path)?.map_or(Self::Missing, Self::File),
        })
    }
}

/// The id of the parent of `model`.
fn parent_of(model: &Model) -> Option<String> {
    model.parent.as_deref().filter(|parent| !parent.is_empty()).map(qualified)
}

fn cyclic(id: &str) -> Error {
    Error::Validation(format!("the parents of item model `{id}` form a cycle"))
}

/// The model `id` with its parents applied, or `None` when a file is absent or the client draws it in code.
pub(super) fn resolve_model(files: &ItemFiles<'_>, id: &str) -> Result<Option<ResolvedModel>> {
    let mut resolved = ResolvedModel::default();
    let mut next = Some(qualified(id));
    for _ in 0..MAX_PARENTS {
        let Some(id) = next else { return Ok(Some(resolved)) };
        let model = match Ancestor::load(files, &id)? {
            Ancestor::File(model) => model,
            Ancestor::Generated => {
                resolved.generated = resolved.elements.is_none();
                resolved.gui_light = resolved.gui_light.or(Some("front".to_string()));
                return Ok(Some(resolved));
            }
            Ancestor::Entity | Ancestor::Missing => return Ok(None),
        };
        next = parent_of(&model);
        for (name, texture) in model.textures {
            resolved.textures.entry(name).or_insert(texture);
        }
        resolved.elements = resolved.elements.or(model.elements);
        resolved.display = resolved.display.or(model.display.get("gui").copied());
        resolved.gui_light = resolved.gui_light.or(model.gui_light);
    }
    Err(cyclic(id))
}

/// How the client places the model `id` in a menu, or `None` when a file that could say so is absent.
pub(super) fn gui_display(files: &ItemFiles<'_>, id: &str) -> Result<Option<Display>> {
    let mut next = Some(qualified(id));
    for _ in 0..MAX_PARENTS {
        let Some(id) = next else { return Ok(Some(Display::default())) };
        let model = match Ancestor::load(files, &id)? {
            Ancestor::File(model) => model,
            Ancestor::Generated | Ancestor::Entity => return Ok(Some(Display::default())),
            Ancestor::Missing => return Ok(None),
        };
        if let Some(display) = model.display.get("gui") {
            return Ok(Some(*display));
        }
        next = parent_of(&model);
    }
    Err(cyclic(id))
}

impl Display {
    /// Maps the unit cube to the view, centered on the slot.
    pub(super) fn matrix(&self) -> Affine {
        let [x, y, z] = self.rotation.map(f32::to_radians);
        let rotation = compose(&rotate(0, x), &compose(&rotate(1, y), &rotate(2, z)));
        let translation = self.translation.map(|c| c.clamp(-80.0, 80.0) / 16.0);
        let scaled = compose(&rotation, &scale(self.scale.map(|c| c.clamp(-4.0, 4.0))));
        let centered = compose(&scaled, &translate([-0.5; 3]));
        compose(&translate(translation), &centered)
    }
}

impl Transformation {
    pub(super) fn matrix(&self) -> Affine {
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
    pub(super) fn apply(&self, point: Vec3) -> Vec3 {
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
