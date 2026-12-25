//! Minecraft's default font, read from the client files a project supplies.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::compose::Texture;
use crate::geometry::{Point, Rect};
use crate::{Error, Result};

use super::{Canvas, multiply_rgba};

const DEFAULT_FONT: &str = "minecraft:default";
/// The distance from the top of a line of text to its baseline.
const BASELINE: i32 = 7;
/// The height of a bitmap provider that states none.
const DEFAULT_HEIGHT: u32 = 8;

/// The bitmap glyphs of Minecraft's default font.
pub(super) struct ClientFont {
    sheets: Vec<Texture>,
    glyphs: BTreeMap<char, ClientGlyph>,
}

struct ClientGlyph {
    /// The index of its texture in [`ClientFont::sheets`].
    sheet: usize,
    source: Rect,
    /// The height the cell renders at.
    height: u32,
    ascent: i32,
}

#[derive(Deserialize)]
struct FontFile {
    providers: Vec<Provider>,
}

#[derive(Deserialize)]
struct Provider {
    #[serde(flatten)]
    kind: ProviderKind,
    #[serde(default)]
    filter: BTreeMap<String, bool>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ProviderKind {
    Reference {
        id: String,
    },
    Bitmap {
        file: String,
        #[serde(default)]
        height: Option<u32>,
        ascent: i32,
        chars: Vec<String>,
    },
    #[serde(other)]
    Other,
}

impl ClientFont {
    /// The font in `files`, keyed by their path in the client jar, or `None` without any files.
    pub(super) fn from_files(files: &BTreeMap<String, Vec<u8>>) -> Result<Option<Self>> {
        if files.is_empty() {
            return Ok(None);
        }
        let mut font = Self { sheets: Vec::new(), glyphs: BTreeMap::new() };
        font.add_font(files, DEFAULT_FONT, &mut BTreeSet::new())?;
        Ok(Some(font))
    }

    /// Adds the glyphs of font `id` that no earlier provider has. `seen` holds the fonts already added.
    fn add_font(&mut self, files: &BTreeMap<String, Vec<u8>>, id: &str, seen: &mut BTreeSet<String>) -> Result<()> {
        let path = asset_path(id, "font", ".json");
        if !seen.insert(path.clone()) {
            return Ok(());
        }
        let font: FontFile = serde_json::from_slice(client_file(files, &path)?)
            .map_err(|error| Error::Parse { path: path.clone(), message: error.to_string() })?;
        for Provider { kind, filter } in font.providers {
            // Providers filtered to an option, such as the player's Force Unicode setting, assume it is off.
            if filter.values().any(|wanted| *wanted) {
                continue;
            }
            match kind {
                ProviderKind::Reference { id } => self.add_font(files, &id, seen)?,
                ProviderKind::Bitmap { file, height, ascent, chars } => {
                    let sheet = Texture::decode_png(client_file(files, &asset_path(&file, "textures", ""))?)?;
                    self.add_bitmap(sheet, height.unwrap_or(DEFAULT_HEIGHT), ascent, &chars);
                }
                ProviderKind::Other => {}
            }
        }
        Ok(())
    }

    fn add_bitmap(&mut self, sheet: Texture, height: u32, ascent: i32, chars: &[String]) {
        let columns = chars.first().map_or(0, |line| line.chars().count()) as u32;
        if columns == 0 {
            return;
        }
        let (cell_width, cell_height) = (sheet.width / columns, sheet.height / chars.len() as u32);
        for (row, line) in (0..).zip(chars) {
            for (column, c) in (0..columns).zip(line.chars()).filter(|(_, c)| *c != '\0') {
                let source =
                    Rect::new((column * cell_width) as i32, (row * cell_height) as i32, cell_width, cell_height);
                let sheet = self.sheets.len();
                self.glyphs.entry(c).or_insert(ClientGlyph { sheet, source, height, ascent });
            }
        }
        self.sheets.push(sheet);
    }

    /// Draws `c` in `color` on the line whose top-left is `at`. Returns whether the font has a bitmap for it.
    pub(super) fn stamp(&self, canvas: &mut Canvas, c: char, at: Point, color: [u8; 4]) -> bool {
        let Some(glyph) = self.glyphs.get(&c) else { return false };
        let ClientGlyph { source, height, .. } = glyph;
        if source.height == 0 {
            return true;
        }
        let top = at.y + BASELINE - glyph.ascent;
        for dy in 0..*height {
            for dx in 0..source.width * height / source.height {
                let x = source.x as u32 + dx * source.height / height;
                let y = source.y as u32 + dy * source.height / height;
                let pixel = multiply_rgba(self.sheets[glyph.sheet].get(x, y), color);
                canvas.blend(at.x + dx as i32, top + dy as i32, pixel);
            }
        }
        true
    }
}

/// The jar path of the resource `id`, whose namespace defaults to `minecraft`.
fn asset_path(id: &str, directory: &str, extension: &str) -> String {
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    format!("assets/{namespace}/{directory}/{path}{extension}")
}

fn client_file<'a>(files: &'a BTreeMap<String, Vec<u8>>, path: &str) -> Result<&'a [u8]> {
    files
        .get(path)
        .map(Vec::as_slice)
        .ok_or_else(|| Error::Validation(format!("the client assets previews draw with have no `{path}`")))
}
