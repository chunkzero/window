use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use window_client_assets::read_assets;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const FILES: [(&str, &str); 3] = [
    ("assets/minecraft/font/default.json", "default"),
    ("assets/minecraft/font/include/space.json", "space"),
    ("assets/minecraft/lang/en_us.json", "lang"),
];

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_jar_and_a_directory_extracted_from_it_read_alike() {
    let dir = scratch("alike");
    let jar = dir.join("client.jar");
    let mut writer = ZipWriter::new(File::create(&jar).unwrap());
    writer.add_directory("assets/minecraft/font", SimpleFileOptions::default()).unwrap();
    for (path, contents) in FILES {
        writer.start_file(path, SimpleFileOptions::default()).unwrap();
        writer.write_all(contents.as_bytes()).unwrap();
        let file = dir.join("extracted").join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, contents).unwrap();
    }
    writer.finish().unwrap();

    let fonts = ["assets/minecraft/font/".to_string()];
    let expected: Vec<_> = FILES[..2].iter().map(|(path, text)| (path.to_string(), text.as_bytes().to_vec())).collect();
    assert_eq!(read_assets(&jar, &fonts).unwrap(), expected);
    assert_eq!(read_assets(&dir.join("extracted"), &fonts).unwrap(), expected);
}

#[test]
fn a_missing_source_or_directory_is_named() {
    let dir = scratch("missing");
    let fonts = ["assets/minecraft/font/".to_string()];

    let error = read_assets(&dir, &fonts).unwrap_err();
    assert!(error.contains("has no files in `assets/minecraft/font/`"), "{error}");
    let error = read_assets(&dir.join("client.jar"), &fonts).unwrap_err();
    assert!(error.contains("client.jar"), "{error}");
}
