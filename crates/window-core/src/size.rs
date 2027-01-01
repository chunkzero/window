//! Output size accounting: which part of the compiler's output each emitted file belongs to, and the report an
//! author reads to decide what to cut.
//!
//! Sizes are the bytes of the compiler's pack files plus generated Kotlin and Blood, before the pack builder's later
//! optimization. Files are attributed whole; shared documents are reported as their own lines.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::manifest::{Manifest, SwitchEntry};
use crate::pipeline::{CompileOutput, OutputFile};

/// The kind of surface a pane is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PaneKind {
    Window,
    Dialog,
    Hud,
    Fullscreen,
}

impl PaneKind {
    /// The noun naming this kind in errors.
    pub(crate) fn noun(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Dialog => "dialog",
            Self::Hud => "HUD",
            Self::Fullscreen => "full-screen window",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Window => "win",
            Self::Dialog => "dialog",
            Self::Hud => "hud",
            Self::Fullscreen => "full",
        }
    }
}

/// The window, HUD, or full-screen window a file draws.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pane<'a> {
    pub(crate) kind: PaneKind,
    pub(crate) name: &'a str,
}

/// The part of the output one emitted file belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// A pane's static art texture.
    Static {
        kind: PaneKind,
        pane: String,
    },
    /// One baked switch case of a pane.
    SwitchCase {
        kind: PaneKind,
        pane: String,
    },
    /// One art layer of a pane.
    ArtLayer {
        kind: PaneKind,
        pane: String,
    },
    /// A sprite font document, labelled by its font name such as `sprite_y12`.
    SpriteFont(String),
    /// A text-row font document (a shifted label font or a text font's offset document), labelled by its name.
    TextRowFont(String),
    SpriteTexture,
    TextSheet,
    MainFont,
    Shader,
    Vanilla,
    Hitbox,
    Hover,
    /// The glyphs taking the clicks of dialog cells, shared by every dialog.
    Hit,
    /// The items drawing the items of dialogs.
    Scene,
    /// The full-screen canvas include and the built-in cursor and backdrop glyphs.
    Fullscreen,
    Debug,
    Kotlin,
    Blood,
}

impl Part {
    pub(crate) fn static_art(pane: Pane<'_>) -> Self {
        Self::Static { kind: pane.kind, pane: pane.name.into() }
    }

    pub(crate) fn switch_case(pane: Pane<'_>) -> Self {
        Self::SwitchCase { kind: pane.kind, pane: pane.name.into() }
    }

    pub(crate) fn art_layer(pane: Pane<'_>) -> Self {
        Self::ArtLayer { kind: pane.kind, pane: pane.name.into() }
    }
}

/// The byte size of every emitted file, tagged with its part.
#[derive(Clone, Debug, Default)]
pub struct SizeLedger {
    entries: Vec<(Part, u64)>,
}

impl SizeLedger {
    pub(crate) fn record(&mut self, part: Part, file: &OutputFile) {
        self.entries.push((part, file.contents.as_bytes().len() as u64));
    }
}

/// The size report of one build.
#[derive(Clone, Debug)]
pub struct SizeReport {
    /// Total bytes of the pack files and generated Kotlin and Blood.
    pub total: u64,
    budget: Option<u64>,
    text: String,
}

impl SizeReport {
    /// Summarizes `core`'s files, `kotlin`, and `blood` against `budget`.
    pub fn new(core: &CompileOutput, kotlin: &[OutputFile], blood: &[OutputFile], budget: Option<u64>) -> Self {
        let mut ledger = core.sizes.clone();
        for (part, files) in [(Part::Kotlin, kotlin), (Part::Blood, blood)] {
            files.iter().for_each(|file| ledger.record(part.clone(), file));
        }
        let total =
            core.files.iter().chain(kotlin).chain(blood).map(|file| file.contents.as_bytes().len() as u64).sum();
        let text = render(&ledger, &core.manifest, total, budget);
        Self { total, budget, text }
    }

    /// The report: a header with the total, then one line per pane and shared part, largest first.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The error for an output above the budget, or `None` when it fits or there is no budget.
    pub fn budget_error(&self) -> Option<String> {
        let budget = self.budget.filter(|&budget| self.total > budget)?;
        Some(format!(
            "Window output is {} bytes, {} bytes over the size.budget of {budget} bytes\n{}",
            self.total,
            self.total - budget,
            self.text
        ))
    }
}

#[derive(Default)]
struct PaneSizes {
    static_bytes: u64,
    cases: usize,
    case_bytes: u64,
    art: usize,
    art_bytes: u64,
}

impl PaneSizes {
    fn bytes(&self) -> u64 {
        self.static_bytes + self.case_bytes + self.art_bytes
    }
}

#[derive(Default)]
struct Group {
    count: u64,
    bytes: u64,
    largest: Option<(String, u64)>,
}

impl Group {
    fn add(&mut self, label: Option<&str>, bytes: u64) {
        self.count += 1;
        self.bytes += bytes;
        if let Some(label) = label
            && self.largest.as_ref().is_none_or(|(_, largest)| bytes > *largest)
        {
            self.largest = Some((label.into(), bytes));
        }
    }
}

/// One report line: its label, bytes, and trailing detail.
struct Row {
    label: String,
    bytes: u64,
    detail: String,
}

fn case_count(switches: &BTreeMap<String, SwitchEntry>) -> usize {
    switches.values().map(|switch| switch.cases.len()).sum()
}

fn render(ledger: &SizeLedger, manifest: &Manifest, total: u64, budget: Option<u64>) -> String {
    let mut panes: BTreeMap<(PaneKind, &str), PaneSizes> = BTreeMap::new();
    for (name, window) in &manifest.windows {
        let sizes = PaneSizes { cases: case_count(&window.switches), art: window.art.len(), ..Default::default() };
        let kind = if window.surface.dialog.is_some() { PaneKind::Dialog } else { PaneKind::Window };
        panes.insert((kind, name), sizes);
    }
    for (name, hud) in &manifest.huds {
        let sizes = PaneSizes { cases: case_count(&hud.switches), art: hud.art.len(), ..Default::default() };
        panes.insert((PaneKind::Hud, name), sizes);
    }
    for (name, fullscreen) in &manifest.fullscreens {
        let sizes =
            PaneSizes { cases: case_count(&fullscreen.switches), art: fullscreen.art.len(), ..Default::default() };
        panes.insert((PaneKind::Fullscreen, name), sizes);
    }
    let mut sprite_fonts = Group::default();
    let mut text_row_fonts = Group::default();
    let mut shared: BTreeMap<&str, Group> = BTreeMap::new();
    let mut attributed = 0;
    for (part, bytes) in &ledger.entries {
        let bytes = *bytes;
        attributed += bytes;
        let category = match part {
            Part::Static { kind, pane } => {
                panes.entry((*kind, pane)).or_default().static_bytes += bytes;
                continue;
            }
            Part::SwitchCase { kind, pane } => {
                panes.entry((*kind, pane)).or_default().case_bytes += bytes;
                continue;
            }
            Part::ArtLayer { kind, pane } => {
                panes.entry((*kind, pane)).or_default().art_bytes += bytes;
                continue;
            }
            Part::SpriteFont(label) => {
                sprite_fonts.add(Some(label), bytes);
                continue;
            }
            Part::TextRowFont(label) => {
                text_row_fonts.add(Some(label), bytes);
                continue;
            }
            Part::SpriteTexture => "sprite textures",
            Part::TextSheet => "text font sheets",
            Part::MainFont => "main font",
            Part::Shader => "shaders",
            Part::Vanilla => "vanilla overrides",
            Part::Hitbox => "hitbox item",
            Part::Hit => "dialog hit glyphs",
            Part::Scene => "dialog items",
            Part::Hover => "hovers",
            Part::Fullscreen => "full-screen contract",
            Part::Debug => "debug descriptor",
            Part::Kotlin => "kotlin",
            Part::Blood => "blood",
        };
        shared.entry(category).or_default().add(None, bytes);
    }

    let mut pane_rows: Vec<_> = panes.into_iter().collect();
    pane_rows.sort_by_key(|(_, sizes)| std::cmp::Reverse(sizes.bytes()));
    let mut rows: Vec<Row> = pane_rows
        .into_iter()
        .map(|((kind, name), sizes)| {
            let plural = |count: usize| if count == 1 { "" } else { "s" };
            let mut detail = format!(
                "static {} · {} switch case{} {}",
                size(sizes.static_bytes),
                sizes.cases,
                plural(sizes.cases),
                size(sizes.case_bytes)
            );
            if sizes.art > 0 {
                let _ = write!(detail, " · {} art layer{} {}", sizes.art, plural(sizes.art), size(sizes.art_bytes));
            }
            Row { label: format!("{} {name}", kind.label()), bytes: sizes.bytes(), detail }
        })
        .collect();
    for (label, group) in [("sprite fonts", sprite_fonts), ("text-row fonts", text_row_fonts)] {
        if group.count > 0 {
            rows.push(Row {
                label: format!("{label} ({})", group.count),
                bytes: group.bytes,
                detail: group
                    .largest
                    .map_or_else(String::new, |(name, bytes)| format!("largest {name} {}", size(bytes))),
            });
        }
    }
    let mut shared: Vec<_> = shared.into_iter().collect();
    shared.sort_by_key(|(_, group)| std::cmp::Reverse(group.bytes));
    for (label, group) in shared {
        let label = if group.count > 1 { format!("{label} ({})", group.count) } else { label.into() };
        rows.push(Row { label, bytes: group.bytes, detail: String::new() });
    }
    if total > attributed {
        rows.push(Row { label: "unattributed".into(), bytes: total - attributed, detail: String::new() });
    }

    let mut out = match budget {
        Some(budget) => format!("Window output: {} of {} budget", size(total), size(budget)),
        None => format!("Window output: {}", size(total)),
    };
    out.push_str(" (compiler output, before pack optimization)");
    let width = rows.iter().map(|row| row.label.chars().count()).max().unwrap_or(0);
    for Row { label, bytes, detail } in rows {
        let _ = write!(out, "\n  {label:<width$}  {:>9}", size(bytes));
        if !detail.is_empty() {
            let _ = write!(out, "   {detail}");
        }
    }
    out
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{:.1} KB", bytes as f64 / 1_000.0),
        _ => format!("{:.2} MB", bytes as f64 / 1_000_000.0),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::pipeline::{CompileInput, compile_project_json};

    fn compile() -> CompileOutput {
        let project = r##"{
          "windows":[{"name":"shop","container":"generic_9x3","children":[
            {"type":"slot","handle":{"kind":"text","id":"title"},"width":30,"x":9,"y":5},
            {"type":"flex","x":8,"y":0,"style":{"width":8,"height":8},"frame":{"art":"shape","kind":"panel",
              "fill":"#123456","border_width":0,"radius":0,"inset_depth":0}},
            {"type":"switch","handle":{"kind":"flag","id":"lamp","shape":[1],"at":[0]},"x":8,"y":20,"children":[
              {"type":"case","value":"true","children":[{"type":"sprite","art":{"art":"shape","kind":"panel",
                "fill":"#123456","border_width":0,"radius":0,"inset_depth":0,"width":4,"height":4}}]},
              {"type":"case","value":"false","children":[]}
            ]}
          ]}]
        }"##;
        compile_project_json(project.as_bytes(), &CompileInput::new(BTreeMap::new())).unwrap()
    }

    fn bytes(output: &CompileOutput, suffix: &str) -> u64 {
        output.files.iter().find(|file| file.path.ends_with(suffix)).unwrap().contents.as_bytes().len() as u64
    }

    #[test]
    fn report_attributes_files_and_totals_the_output() {
        let output = compile();
        let kotlin = [OutputFile::text("ShopView.kt", "class ShopView".into())];
        let blood = [OutputFile::text("shop.blood", "namespace ui".into())];
        let report = SizeReport::new(&output, &kotlin, &blood, None);

        let all: u64 = output.files.iter().map(|file| file.contents.as_bytes().len() as u64).sum();
        assert_eq!(report.total, all + 14 + 12);
        let text = report.text();
        let line = |label: &str| text.lines().find(|line| line.trim_start().starts_with(label)).unwrap_or(text);
        let case = bytes(&output, "shop_switch/lamp-0/true.png");
        assert!(line("win shop").contains(&format!("2 switch cases {}", size(case))), "{text}");
        assert!(line("win shop").contains(&format!("static {}", size(bytes(&output, "textures/font/shop.png")))));
        assert!(line("text-row fonts (1)").contains("largest y"), "{text}");
        assert!(line("kotlin").contains("14 B"), "{text}");
        assert!(line("blood").contains("12 B"), "{text}");
        assert!(!text.contains("unattributed"), "{text}");
    }

    #[test]
    fn text_only_panes_are_listed_with_no_bytes() {
        let project = r##"{
          "windows":[{"name":"menu","container":"generic_9x3","children":[
            {"type":"slot","handle":{"kind":"text","id":"title"},"width":30,"x":9,"y":5}]}],
          "huds":[{"name":"ticker","children":[
            {"type":"slot","handle":{"kind":"text","id":"line"},"width":30,"x":0,"y":0}]}]
        }"##;
        let output = compile_project_json(project.as_bytes(), &CompileInput::new(BTreeMap::new())).unwrap();
        let text = SizeReport::new(&output, &[], &[], None).text().to_owned();
        for pane in ["win menu", "hud ticker"] {
            let line = text.lines().find(|line| line.trim_start().starts_with(pane)).unwrap_or(&text);
            assert!(line.contains("0 B") && line.contains("0 switch cases 0 B"), "{text}");
        }
    }

    #[test]
    fn budget_error_reports_the_overage() {
        let output = compile();
        let total = SizeReport::new(&output, &[], &[], None).total;
        assert!(SizeReport::new(&output, &[], &[], Some(total)).budget_error().is_none());

        let error = SizeReport::new(&output, &[], &[], Some(total - 10)).budget_error().unwrap();
        assert!(error.contains(&format!("{total} bytes, 10 bytes over the size.budget of {} bytes", total - 10)));
        assert!(error.contains("win shop"), "{error}");
    }
}
