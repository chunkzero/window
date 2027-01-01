use std::collections::BTreeMap;

use super::ValidationReport;
use super::main_font::FontAdvances;
use crate::manifest::{ArtEntry, Manifest, SwitchEntry};

pub(super) fn validate_static_segments(manifest: &Manifest, metrics: &FontAdvances, report: &mut ValidationReport) {
    for (name, window) in &manifest.windows {
        let location = format!("manifest.windows.{name}");
        validate_segment(&window.static_text, 0, metrics, report, format!("{location}.static"));
        validate_cases(&window.switches, metrics, report, &location);
        validate_art(&window.art, metrics, report, &location);
        if let Some(dialog) = &window.surface.dialog {
            let location = format!("{location}.surface.dialog");
            for (index, cell) in dialog.cells.iter().enumerate() {
                let text = format!("{}{}", cell.lead, cell.hit);
                validate_segment(&text, 0, metrics, report, format!("{location}.cells.{index}.hit"));
            }
            validate_segment(&dialog.header.static_text, 0, metrics, report, format!("{location}.header.static"));
            if let Some(footer) = &dialog.footer {
                validate_segment(&footer.static_text, 0, metrics, report, format!("{location}.footer.static"));
            }
        }
    }
    for (name, hud) in &manifest.huds {
        let location = format!("manifest.huds.{name}");
        let expected = if hud.shader.is_some() { 0 } else { hud.surface.width as i32 };
        validate_segment(&hud.static_text, expected, metrics, report, format!("{location}.static"));
        validate_cases(&hud.switches, metrics, report, &location);
        validate_art(&hud.art, metrics, report, &location);
    }
    for (name, fullscreen) in &manifest.fullscreens {
        let location = format!("manifest.fullscreens.{name}");
        validate_segment(&fullscreen.static_text, 0, metrics, report, format!("{location}.static"));
        validate_cases(&fullscreen.switches, metrics, report, &location);
        validate_art(&fullscreen.art, metrics, report, &location);
    }
    if let Some(canvas) = &manifest.fullscreen_canvas {
        let location = "manifest.fullscreen_canvas";
        validate_segment(&canvas.cursor.text, 0, metrics, report, format!("{location}.cursor.text"));
        validate_segment(&canvas.backdrop, 0, metrics, report, format!("{location}.backdrop"));
    }
}

/// Art layer segments are net-zero.
fn validate_art(
    art: &BTreeMap<String, ArtEntry>,
    metrics: &FontAdvances,
    report: &mut ValidationReport,
    location: &str,
) {
    for (name, art) in art {
        validate_segment(&art.static_text, 0, metrics, report, format!("{location}.art.{name}.static"));
    }
}

/// Switch case segments are net-zero.
fn validate_cases(
    switches: &BTreeMap<String, SwitchEntry>,
    metrics: &FontAdvances,
    report: &mut ValidationReport,
    location: &str,
) {
    for (name, switch) in switches {
        for case in &switch.cases {
            let location = format!("{location}.switches.{name}.{}.static", case.value);
            validate_segment(&case.static_text, 0, metrics, report, location);
        }
    }
}

fn validate_segment(
    text: &str,
    expected: i32,
    metrics: &FontAdvances,
    report: &mut ValidationReport,
    location: String,
) {
    let mut actual = 0i64;
    for character in text.chars() {
        let Some(advance) = metrics.advances.get(&character) else {
            report.push(
                "segment.glyph.missing",
                &location,
                format!("glyph U+{:04X} is absent from the main font", character as u32),
            );
            continue;
        };
        actual += i64::from(*advance);
    }
    if actual != i64::from(expected) {
        report.push(
            "segment.advance.mismatch",
            location,
            format!("Minecraft cursor ends at {actual}px; expected {expected}px"),
        );
    }
}
