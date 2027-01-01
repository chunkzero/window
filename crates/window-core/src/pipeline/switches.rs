//! Switch cases and art layers: the art of each baked as its own net-zero static segment.

use std::collections::BTreeMap;

use crate::Result;
use crate::bake;
use crate::compose::Composite;
use crate::dialog;
use crate::geometry::Point;
use crate::ir::{ArtIr, Layer, SwitchIr};
use crate::manifest::{ArtEntry, BarEntry, SwitchCaseEntry, SwitchEntry};
use crate::size::{Pane, Part};

use super::CompileContext;
use super::glyphs::{art_key, case_key};
use super::hover::HoverLayers;

/// Where the layers of one surface are baked.
#[derive(Clone, Copy)]
pub(super) struct Surface<'a> {
    pub(super) pane: Pane<'a>,
    /// Names the surface's glyph keys.
    pub(super) key_prefix: &'a str,
    /// Names the surface's glyph textures.
    pub(super) file_base: &'a str,
    /// The point layers are net-zero from.
    pub(super) origin: Point,
    /// The layers of a dialog's footer, which are net-zero from the footer's own origin.
    pub(super) footer: &'a [Layer],
    /// The layers a window draws in hovers, whose glyphs hold their place instead.
    pub(super) hovers: Option<&'a HoverLayers<'a>>,
}

impl Surface<'_> {
    fn origin_of(&self, layer: &Layer) -> Point {
        if self.footer.contains(layer) { dialog::FOOTER_ORIGIN } else { self.origin }
    }
}

impl CompileContext<'_> {
    /// Bakes every case of `switches`, where `cases` holds the composites indexed `[switch][case]`.
    pub(super) fn switch_entries(
        &mut self,
        surface: &Surface<'_>,
        switches: &[SwitchIr],
        cases: &[Vec<Composite>],
    ) -> Result<BTreeMap<String, SwitchEntry>> {
        let Surface { pane, key_prefix, file_base, hovers, .. } = *surface;
        let mut entries = BTreeMap::new();
        for (switch, comps) in switches.iter().zip(cases) {
            let origin = surface.origin_of(&Layer::Switch(switch.name.clone()));
            let hovers = hovers.filter(|hovers| hovers.has(&Layer::Switch(switch.name.clone())));
            let mut out = Vec::with_capacity(switch.cases.len());
            for (case, comp) in switch.cases.iter().zip(comps) {
                let static_text = if comp.has_content {
                    let file = format!("{file_base}_switch/{}/{}", path_segment(&switch.name), case.value);
                    let key = case_key(key_prefix, &switch.name, &case.value);
                    match hovers {
                        Some(hovers) => self.bake_hover_layer(hovers, pane, comp, &file, &key)?,
                        None => self.bake_composite(comp, origin, pane, &file, key, Part::switch_case(pane))?,
                    }
                } else {
                    bake::bake_empty()
                };
                out.push(SwitchCaseEntry {
                    value: case.value.clone(),
                    static_text,
                    slots: case.slots.clone(),
                    sprite_slots: case.sprite_slots.clone(),
                    regions: case.regions.clone(),
                    switches: case.switches.clone(),
                    items: case.items.clone(),
                    collections: case.collections.clone(),
                    art: case.art.clone(),
                });
            }
            let entry = SwitchEntry { source: switch.source.clone(), cases: out };
            entries.insert(switch.name.clone(), entry);
        }
        Ok(entries)
    }

    /// Bakes every art layer of `art`, where `comps` holds their composites in the same order: one glyph each, or the
    /// clips of a bar's fill outside a hover.
    pub(super) fn art_entries(
        &mut self,
        surface: &Surface<'_>,
        art: &[ArtIr],
        comps: &[Composite],
    ) -> Result<BTreeMap<String, ArtEntry>> {
        let Surface { pane, key_prefix, file_base, hovers, .. } = *surface;
        let mut entries = BTreeMap::new();
        for (art, comp) in art.iter().zip(comps) {
            let origin = surface.origin_of(&Layer::Art(art.name.clone()));
            let file = format!("{file_base}_{}", art.name);
            let key = art_key(key_prefix, &art.name);
            let hovers = hovers.filter(|hovers| hovers.has(&Layer::Art(art.name.clone())));
            let (static_text, bar) = match (&art.bar, hovers) {
                (bar, Some(hovers)) => {
                    let text = self.bake_hover_layer(hovers, pane, comp, &file, &key)?;
                    // The shader draws the columns of the whole fill, so there are no clips.
                    let bar =
                        bar.clone().map(|name| BarEntry { name, width: comp.texture.width, ..BarEntry::default() });
                    (text, bar)
                }
                (Some(bar), None) => {
                    let bar = self.bar_entry(bar, comp, pane, &key, &file, origin)?;
                    (bar.compose(bar.width), Some(bar))
                }
                (None, None) => (self.bake_composite(comp, origin, pane, &file, key, Part::art_layer(pane))?, None),
            };
            let entry = ArtEntry { static_text, bar, tint: art.tint.clone(), tint_markers: BTreeMap::new() };
            entries.insert(art.name.clone(), entry);
        }
        Ok(entries)
    }
}

/// `name` as a resource path segment that no authored name or other entry name collides with: an indexed entry
/// such as `lamp[2]` becomes `lamp-2`, a handle condition such as `mode?gear~2` becomes `mode-is-gear--2`, a
/// selection click such as `mode=gear` becomes `mode-set-gear`, and a runtime action such as `window:close` becomes
/// `window-close`.
pub(super) fn path_segment(name: &str) -> String {
    name.replace('[', "-")
        .replace(']', "")
        .replace('?', "-is-")
        .replace('=', "-set-")
        .replace('~', "--")
        .replace(':', "-")
}
