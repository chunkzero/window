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
/// The tallest glyph a provider may render, far above the game's 12 pixels.
const MAX_HEIGHT: u32 = 256;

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
    /// How far the client moves the cursor past the glyph.
    advance: i32,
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
    Space {
        advances: BTreeMap<char, f32>,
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
                ProviderKind::Space { advances } => {
                    for (c, advance) in advances {
                        let source = Rect::new(0, 0, 0, 0);
                        let glyph = ClientGlyph { sheet: 0, source, height: 0, ascent: 0, advance: advance as i32 };
                        self.glyphs.entry(c).or_insert(glyph);
                    }
                }
                ProviderKind::Bitmap { file, height, ascent, chars } => {
                    let texture = asset_path(&file, "textures", "");
                    let sheet = Texture::decode_png(client_file(files, &texture)?)
                        .map_err(|error| Error::Texture { path: texture, message: error.to_string() })?;
                    let height = height.unwrap_or(DEFAULT_HEIGHT);
                    if height > MAX_HEIGHT {
                        let message = format!("a bitmap font {height} pixels tall exceeds the limit of {MAX_HEIGHT}");
                        return Err(Error::Parse { path, message });
                    }
                    self.add_bitmap(sheet, height, ascent, &chars);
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
        // The first provider with a character draws it, from the last of its cells for it.
        let mut glyphs = BTreeMap::new();
        for (row, line) in (0..).zip(chars) {
            for (column, c) in (0..columns).zip(line.chars()).filter(|(_, c)| *c != '\0') {
                let source =
                    Rect::new((column * cell_width) as i32, (row * cell_height) as i32, cell_width, cell_height);
                let advance = advance(&sheet, &source, height);
                glyphs.insert(c, ClientGlyph { sheet: self.sheets.len(), source, height, ascent, advance });
            }
        }
        for (c, glyph) in glyphs {
            self.glyphs.entry(c).or_insert(glyph);
        }
        self.sheets.push(sheet);
    }

    /// How far the client moves the cursor past `c`, if the font has a bitmap for it.
    pub(super) fn advance(&self, c: char) -> Option<i32> {
        self.glyphs.get(&c).map(|glyph| glyph.advance)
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

/// The rendered width of the ink in the `source` cell of `sheet`, plus the pixel between glyphs.
fn advance(sheet: &Texture, source: &Rect, height: u32) -> i32 {
    let inked = |x: &u32| (0..source.height).any(|y| sheet.get(source.x as u32 + x, source.y as u32 + y)[3] != 0);
    let ink = (0..source.width).rev().find(inked).map_or(0, |x| x + 1);
    (0.5 + ink as f32 * height as f32 / source.height.max(1) as f32) as i32 + 1
}

/// The jar path of the resource `id`, whose namespace defaults to `minecraft`.
pub(super) fn asset_path(id: &str, directory: &str, extension: &str) -> String {
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    format!("assets/{namespace}/{directory}/{path}{extension}")
}

fn client_file<'a>(files: &'a BTreeMap<String, Vec<u8>>, path: &str) -> Result<&'a [u8]> {
    files
        .get(path)
        .map(Vec::as_slice)
        .ok_or_else(|| Error::Validation(format!("the client assets previews draw with have no `{path}`")))
}
