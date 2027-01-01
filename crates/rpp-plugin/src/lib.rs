//! Window compiler WASM component.
//!
//! The rpp package in `plugin/` is TypeScript. It loads this component to compile the
//! TypeScript-authored project model into pack artifacts and optional Kotlin and Blood bindings.

use std::collections::BTreeMap;

use window_core::pipeline::{CompileInput, CompileOutput as CoreCompileOutput, OutputFile as CoreOutputFile};
use window_core::size::SizeReport;

#[cfg(target_family = "wasm")]
wit_bindgen::generate!({
    world: "window-compiler",
    path: "wit",
});

#[cfg(target_family = "wasm")]
struct Component;

/// Source file passed from the plugin to the compiler component.
#[derive(Clone, Debug)]
pub struct SourceFileInput {
    pub path: String,
    pub contents: Vec<u8>,
}

/// Where and for which server API to generate Kotlin bindings.
#[derive(Clone, Debug)]
pub struct KotlinBindings {
    pub package_name: String,
    pub target: window_core::codegen::KotlinTarget,
}

/// Pack and optional Kotlin and Blood artifacts produced by one compiler pass.
#[derive(Clone, Debug)]
pub struct PluginCompileOutput {
    /// Resource-pack artifacts and the typed in-memory manifest.
    pub core: CoreCompileOutput,
    /// Kotlin bindings generated from that exact manifest.
    pub kotlin_files: Vec<CoreOutputFile>,
    /// Blood bindings generated from the same manifest.
    pub blood_files: Vec<CoreOutputFile>,
    /// The size breakdown, when `size.report` is set.
    pub size_report: Option<String>,
}

/// Compile a TypeScript-authored Window project, with Blood bindings in the namespace `blood` if given. Fails when the
/// output exceeds `size.budget`.
pub fn compile_project(
    namespace: String,
    project_json: String,
    files: Vec<SourceFileInput>,
    kotlin: Option<KotlinBindings>,
    blood: Option<String>,
) -> Result<PluginCompileOutput, String> {
    let files = files.into_iter().map(|file| (file.path, file.contents)).collect::<BTreeMap<_, _>>();
    let input = CompileInput { namespace, files };
    let project =
        window_core::authoring::project_from_json(project_json.as_bytes()).map_err(|error| error.to_string())?;
    let mut core = window_core::pipeline::compile_project(&project, &input).map_err(|error| error.to_string())?;
    let kotlin_files = kotlin
        .map(|kotlin| window_core::codegen::generate_kotlin(&core.manifest, &kotlin.package_name, kotlin.target))
        .transpose()
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    if blood.is_some() {
        core.warnings.extend(window_core::codegen::missing_in_blood(&core.manifest));
    }
    let blood_files = blood
        .map(|namespace| window_core::codegen::generate_blood(&core.manifest, &namespace))
        .transpose()
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    let size = &project.options.size;
    let report = SizeReport::new(&core, &kotlin_files, &blood_files, size.budget);
    if let Some(error) = report.budget_error() {
        return Err(error);
    }
    let size_report = size.report.then(|| report.text().to_string());
    Ok(PluginCompileOutput { core, kotlin_files, blood_files, size_report })
}

/// Render the previews `previews_json` lists from a TypeScript-authored Window project, as `<name>.png` files.
/// `client_files` are the Minecraft client's font files and those [`preview_item_files`] asks for, if the project
/// supplies them.
pub fn render_previews(
    project_json: String,
    files: Vec<SourceFileInput>,
    client_files: Vec<SourceFileInput>,
    previews_json: String,
) -> Result<Vec<CoreOutputFile>, String> {
    let input = CompileInput::new(files.into_iter().map(|file| (file.path, file.contents)).collect());
    let client = client_files.into_iter().map(|file| (file.path, file.contents)).collect();
    let render = || {
        let project = window_core::authoring::project_from_json(project_json.as_bytes())?;
        let requests = window_core::pipeline::preview::requests_from_json(previews_json.as_bytes())?;
        window_core::pipeline::preview::render(&project, &input, &client, &requests)
    };
    render().map_err(|error| error.to_string())
}

/// The paths of the files `client_files` lacks to draw the items `previews_json` names.
pub fn preview_item_files(client_files: Vec<SourceFileInput>, previews_json: String) -> Result<Vec<String>, String> {
    let client = client_files.into_iter().map(|file| (file.path, file.contents)).collect();
    window_core::pipeline::preview::requests_from_json(previews_json.as_bytes())
        .and_then(|requests| window_core::pipeline::preview::item_files(&client, &requests))
        .map_err(|error| error.to_string())
}

/// The paths of the files `files` lacks to draw the item models `models` in a dialog.
pub fn dialog_item_files(files: Vec<SourceFileInput>, models: Vec<String>) -> Result<Vec<String>, String> {
    let files = files.into_iter().map(|file| (file.path, file.contents)).collect();
    window_core::pipeline::dialog_item_files(&files, &models).map_err(|error| error.to_string())
}

#[cfg(target_family = "wasm")]
fn source_files(files: Vec<SourceFile>) -> Vec<SourceFileInput> {
    files.into_iter().map(|file| SourceFileInput { path: file.path, contents: file.contents }).collect()
}

#[cfg(target_family = "wasm")]
impl Guest for Component {
    fn compile(
        namespace: String,
        project_json: String,
        files: Vec<SourceFile>,
        kotlin: Option<KotlinOptions>,
        blood: Option<BloodOptions>,
    ) -> Result<CompileOutput, String> {
        let files = source_files(files);
        let kotlin = kotlin.map(|kotlin| KotlinBindings {
            package_name: kotlin.package_name,
            target: match kotlin.target {
                KotlinTarget::Agnostic => window_core::codegen::KotlinTarget::Agnostic,
                KotlinTarget::Minestom => window_core::codegen::KotlinTarget::Minestom,
            },
        });
        compile_project(namespace, project_json, files, kotlin, blood.map(|blood| blood.namespace))
            .map(to_wit_compile_output)
    }

    fn render_previews(
        project_json: String,
        files: Vec<SourceFile>,
        client_files: Vec<SourceFile>,
        previews_json: String,
    ) -> Result<Vec<OutputFile>, String> {
        render_previews(project_json, source_files(files), source_files(client_files), previews_json)
            .map(|files| files.into_iter().map(to_wit_output_file).collect())
    }

    fn preview_item_files(client_files: Vec<SourceFile>, previews_json: String) -> Result<Vec<String>, String> {
        preview_item_files(source_files(client_files), previews_json)
    }

    fn dialog_item_files(files: Vec<SourceFile>, models: Vec<String>) -> Result<Vec<String>, String> {
        dialog_item_files(source_files(files), models)
    }
}

#[cfg(target_family = "wasm")]
fn to_wit_compile_output(output: PluginCompileOutput) -> CompileOutput {
    CompileOutput {
        files: output.core.files.into_iter().map(to_wit_output_file).collect(),
        kotlin_files: output.kotlin_files.into_iter().map(to_wit_output_file).collect(),
        blood_files: output.blood_files.into_iter().map(to_wit_output_file).collect(),
        warnings: output.core.warnings,
        size_report: output.size_report,
    }
}

#[cfg(target_family = "wasm")]
fn to_wit_output_file(file: CoreOutputFile) -> OutputFile {
    let contents = match file.contents {
        window_core::pipeline::FileContents::Text(text) => FileContents::Text(text),
        window_core::pipeline::FileContents::Binary(bytes) => FileContents::Binary(bytes),
    };
    OutputFile { path: file.path, contents }
}

#[cfg(target_family = "wasm")]
export!(Component);

#[cfg(test)]
mod tests {
    use window_core::codegen::KotlinTarget;

    use super::*;

    #[test]
    fn generates_bindings_from_project() {
        let project = r##"{
          "windows": [
            {
              "name": "shop",
              "container": "generic_9x3",
              "children": [
                {
                  "type": "slot",
                  "handle": { "kind": "text", "id": "balance" },
                  "x": 8,
                  "y": 24,
                  "width": 160,
                  "align": "center",
                  "color": "#ffffff"
                }
              ]
            }
          ]
        }"##;

        let output = compile_project(
            "window".into(),
            project.into(),
            Vec::new(),
            Some(KotlinBindings {
                package_name: "com.chunkzero.window.example.generated".into(),
                target: KotlinTarget::Minestom,
            }),
            Some("ui".into()),
        )
        .unwrap();
        assert!(output.kotlin_files.iter().any(|file| file.path == "WindowPackData.kt"));
        assert!(output.kotlin_files.iter().any(|file| file.path == "WindowFonts.kt"));
        assert!(output.kotlin_files.iter().any(|file| file.path == "ShopView.kt"));
        assert!(output.blood_files.iter().any(|file| file.path == "shop.blood"));
    }

    #[test]
    fn omits_bindings_that_are_not_asked_for() {
        let output = compile_project("window".into(), r#"{"windows":[]}"#.into(), Vec::new(), None, None).unwrap();
        assert!(output.kotlin_files.is_empty() && output.blood_files.is_empty());
    }

    #[test]
    fn full_screen_windows_are_left_out_of_blood_with_a_warning() {
        let project = r#"{"windows":[],"fullscreens":[{"name":"menu","children":[]}],"target":{"pack_format":104}}"#;
        let compile = |blood| compile_project("window".into(), project.into(), Vec::new(), None, blood).unwrap();
        let warned = |output: &PluginCompileOutput| output.core.warnings.iter().any(|it| it.contains("`menu`"));
        assert!(!warned(&compile(None)));
        let output = compile(Some("ui".into()));
        assert!(warned(&output), "{:?}", output.core.warnings);
        assert_eq!(output.blood_files.len(), 1);
    }
}
