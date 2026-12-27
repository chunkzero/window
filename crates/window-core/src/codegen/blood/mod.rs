//! Generates typed Blood for bloodyhell servers from a [`Manifest`].
//!
//! A window becomes a struct of what it shows and an enum of what players can do in it. Its layout becomes the code that
//! draws the struct, so the Blood runtime needs no manifest: a switch is an `if`, and a layer is a call.

use std::collections::BTreeMap;

use crate::manifest::Manifest;
use crate::pipeline::OutputFile;
use crate::{Error, Result};

use super::naming::pascal;

mod handles;
mod markup;
mod pack;
mod surface;
#[cfg(test)]
mod tests;
mod writer;

use writer::BloodWriter;

/// Generates the Blood sources for `manifest` in `namespace`. Full-screen windows have none; see [`missing_in_blood`].
pub fn generate_blood(manifest: &Manifest, namespace: &str) -> Result<Vec<OutputFile>> {
    if namespace.is_empty() || !namespace.split('.').all(is_identifier) {
        return Err(Error::Validation(format!("Blood namespace `{namespace}` is invalid")));
    }
    let mut taken = Taken::default();
    for name in ["Pack", "Sprite", "Act"] {
        taken.claim(name, "the generated pack".into())?;
    }
    let mut files = vec![OutputFile::text("pack.blood", pack::generate(manifest, namespace))];
    for (name, window) in &manifest.windows {
        files.push(OutputFile::text(
            format!("{name}.blood"),
            surface::generate_window(name, window, manifest, namespace, &mut taken)?,
        ));
    }
    for (name, hud) in &manifest.huds {
        files.push(OutputFile::text(
            format!("{name}_hud.blood"),
            surface::generate_hud(name, hud, namespace, &mut taken)?,
        ));
    }
    let mut paths = Taken::default();
    for file in &files {
        paths.claim(&file.path, format!("file `{}`", file.path))?;
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// A warning about the parts of `manifest` that [`generate_blood`] leaves out.
pub fn missing_in_blood(manifest: &Manifest) -> Option<String> {
    let names: Vec<String> = manifest.fullscreens.keys().map(|name| format!("`{name}`")).collect();
    (!names.is_empty()).then(|| {
        format!("no Blood is generated for full-screen windows, which the Blood runtime lacks: {}", names.join(", "))
    })
}

/// The names one scope already has, with where each comes from.
#[derive(Default)]
struct Taken(BTreeMap<String, String>);

impl Taken {
    fn claim(&mut self, name: &str, source: String) -> Result<()> {
        match self.0.insert(name.to_string(), source.clone()) {
            Some(other) => {
                Err(Error::Validation(format!("{source} and {other} both map to `{name}` in generated Blood")))
            }
            None => Ok(()),
        }
    }
}

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !KEYWORDS.contains(&name)
}

/// Words that cannot name a field, a function, or part of a namespace.
const KEYWORDS: &[&str] = &[
    "break",
    "const",
    "continue",
    "else",
    "ensures",
    "enum",
    "false",
    "fn",
    "for",
    "if",
    "let",
    "loop",
    "match",
    "move",
    "mut",
    "namespace",
    "priv",
    "requires",
    "return",
    "self",
    "struct",
    "test",
    "true",
    "while",
    "Self",
];

/// `value` as a string literal.
fn string(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '$' => out.push_str("$$"),
            c if c.is_ascii_graphic() || c == ' ' => out.push(c),
            c => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
        }
    }
    out.push('"');
    out
}

fn strings<S: AsRef<str>>(values: &[S]) -> String {
    format!("[{}]", values.iter().map(|value| string(value.as_ref())).collect::<Vec<_>>().join(", "))
}

/// The manifest color `#rrggbb` as a number.
fn color(hex: &str) -> String {
    format!("0x{}", hex.trim_start_matches('#').to_lowercase())
}
