//! Reads the assets dialogs and previews draw with from a Minecraft client jar, or from a directory laid out like one.

use std::fmt::Display;
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use zip::ZipArchive;

#[cfg(target_family = "wasm")]
wit_bindgen::generate!({
    world: "client-assets",
    path: "wit",
});

#[cfg(target_family = "wasm")]
struct Component;

#[cfg(target_family = "wasm")]
thread_local! {
    /// The source of the last call, kept open because listing a jar's entries takes longer than reading a few.
    static OPEN: std::cell::RefCell<Option<(String, ClientAssets)>> = const { std::cell::RefCell::new(None) };
}

#[cfg(target_family = "wasm")]
impl Guest for Component {
    fn read_assets(source: String, paths: Vec<String>) -> Result<Vec<Asset>, String> {
        OPEN.with_borrow_mut(|open| {
            if open.as_ref().is_none_or(|(opened, _)| *opened != source) {
                let assets = ClientAssets::open(Path::new(&source))?;
                *open = Some((source, assets));
            }
            let Some((_, assets)) = open else { return Ok(Vec::new()) };
            let files = assets.read(&paths)?;
            Ok(files.into_iter().map(|(path, contents)| Asset { path, contents }).collect())
        })
    }
}

#[cfg(target_family = "wasm")]
export!(Component);

/// A Minecraft client jar, or a directory laid out like one.
pub struct ClientAssets {
    source: PathBuf,
    /// The opened jar; `None` for a directory.
    jar: Option<ZipArchive<BufReader<File>>>,
}

impl ClientAssets {
    pub fn open(source: &Path) -> Result<Self, String> {
        let error = |error: &dyn Display| cannot_read(source, error);
        let jar = if fs::metadata(source).map_err(|e| error(&e))?.is_dir() {
            None
        } else {
            let file = File::open(source).map_err(|e| error(&e))?;
            Some(ZipArchive::new(BufReader::new(file)).map_err(|e| error(&e))?)
        };
        Ok(Self { source: source.to_path_buf(), jar })
    }

    /// The path and contents of the files at `paths`, sorted by path. A path ending in `/` reads every file under it
    /// and fails when there is none; an absent file is left out.
    pub fn read(&mut self, paths: &[String]) -> Result<Vec<(String, Vec<u8>)>, String> {
        let mut files = match &mut self.jar {
            Some(jar) => read_jar(&self.source, jar, paths)?,
            None => {
                let mut files = Vec::new();
                for path in paths {
                    let at = self.source.join(path);
                    if path.ends_with('/') && at.is_dir() {
                        read_directory(&self.source, path, &mut files)?;
                    } else if at.is_file() {
                        files.push((path.clone(), fs::read(&at).map_err(|error| cannot_read(&at, &error))?));
                    }
                }
                files
            }
        };
        let empty = |path: &&String| path.ends_with('/') && !files.iter().any(|(file, _)| file.starts_with(*path));
        if let Some(missing) = paths.iter().find(empty) {
            return Err(format!(
                "`{}` has no files in `{missing}`; expected a Minecraft client jar or a directory extracted from one",
                self.source.display()
            ));
        }
        files.sort();
        Ok(files)
    }
}

fn cannot_read(path: &Path, error: &dyn Display) -> String {
    format!("cannot read `{}`: {error}", path.display())
}

fn read_jar(
    source: &Path,
    jar: &mut ZipArchive<BufReader<File>>,
    paths: &[String],
) -> Result<Vec<(String, Vec<u8>)>, String> {
    // Opening an entry reads its header from the file, so select by the names in the jar's directory first.
    let wanted = |name: &str| {
        !name.ends_with('/') && paths.iter().any(|path| name == path || path.ends_with('/') && name.starts_with(path))
    };
    let mut selected = Vec::new();
    for index in 0..jar.len() {
        if let Some(name) = jar.name_for_index(index) {
            let name = name.map_err(|error| cannot_read(source, &error))?;
            if wanted(&name) {
                selected.push((index, name.into_owned()));
            }
        }
    }
    let mut files = Vec::with_capacity(selected.len());
    for (index, path) in selected {
        let mut entry = jar.by_index(index).map_err(|error| cannot_read(source, &error))?;
        let mut contents = Vec::new();
        entry.read_to_end(&mut contents).map_err(|error| cannot_read(source, &error))?;
        files.push((path, contents));
    }
    Ok(files)
}

/// Appends the files under `source`/`directory`, where `directory` ends in `/`.
fn read_directory(source: &Path, directory: &str, files: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
    let error = |error| cannot_read(&source.join(directory), &error);
    for entry in fs::read_dir(source.join(directory)).map_err(error)? {
        let entry = entry.map_err(error)?;
        let path = format!("{directory}{}", entry.file_name().to_string_lossy());
        if entry.file_type().map_err(error)?.is_dir() {
            read_directory(source, &format!("{path}/"), files)?;
        } else {
            files.push((path, fs::read(entry.path()).map_err(error)?));
        }
    }
    Ok(())
}
