//! Reads the assets previews draw with from a Minecraft client jar, or from a directory laid out like one.

use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::Path;

use zip::ZipArchive;

#[cfg(target_family = "wasm")]
wit_bindgen::generate!({
    world: "client-assets",
    path: "wit",
});

#[cfg(target_family = "wasm")]
struct Component;

#[cfg(target_family = "wasm")]
impl Guest for Component {
    fn read_assets(source: String, directories: Vec<String>) -> Result<Vec<Asset>, String> {
        let files = self::read_assets(Path::new(&source), &directories)?;
        Ok(files.into_iter().map(|(path, contents)| Asset { path, contents }).collect())
    }
}

#[cfg(target_family = "wasm")]
export!(Component);

/// The path and contents of every file under each of `directories`, which end in `/`, sorted by path. Paths are
/// relative to the jar or directory `source`.
pub fn read_assets(source: &Path, directories: &[String]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let at = |path: &Path, error: &dyn std::fmt::Display| format!("cannot read `{}`: {error}", path.display());
    let mut files = Vec::new();
    if fs::metadata(source).map_err(|error| at(source, &error))?.is_dir() {
        for directory in directories {
            if source.join(directory).is_dir() {
                read_directory(source, directory, &mut files)?;
            }
        }
    } else {
        let file = File::open(source).map_err(|error| at(source, &error))?;
        let mut jar = ZipArchive::new(BufReader::new(file)).map_err(|error| at(source, &error))?;
        // Opening an entry reads its header from the file, so select by the names in the jar's directory first.
        let wanted = |path: &str| !path.ends_with('/') && directories.iter().any(|d| path.starts_with(d.as_str()));
        let mut selected = Vec::new();
        for index in 0..jar.len() {
            if let Some(path) = jar.name_for_index(index) {
                let path = path.map_err(|error| at(source, &error))?;
                if wanted(&path) {
                    selected.push((index, path.into_owned()));
                }
            }
        }
        for (index, path) in selected {
            let mut entry = jar.by_index(index).map_err(|error| at(source, &error))?;
            let mut contents = Vec::new();
            entry.read_to_end(&mut contents).map_err(|error| at(source, &error))?;
            files.push((path, contents));
        }
    }
    if let Some(missing) = directories.iter().find(|d| !files.iter().any(|(path, _)| path.starts_with(d.as_str()))) {
        return Err(format!(
            "`{}` has no files in `{missing}`; expected a Minecraft client jar or a directory extracted from one",
            source.display()
        ));
    }
    files.sort();
    Ok(files)
}

/// Appends the files under `source`/`directory`, where `directory` ends in `/`.
fn read_directory(source: &Path, directory: &str, files: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
    let error = |error| format!("cannot read `{}`: {error}", source.join(directory).display());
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
