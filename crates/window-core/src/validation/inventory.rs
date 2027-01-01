use std::collections::BTreeMap;

use super::ValidationReport;
use crate::manifest::{
    CasePath, CasePaths, Manifest, RegionEntry, SlotAreaEntry, SlotRefEntry, WindowEntry, case_paths, exclusive_cases,
};
use crate::surface::{ContainerKind, DIALOG};

pub(super) fn validate_inventory(manifest: &Manifest, report: &mut ValidationReport) {
    for (window_name, window) in &manifest.windows {
        let kind = ContainerKind::parse(&window.surface.container);
        let container_slots = match (kind, &window.surface.dialog) {
            (Some(kind), None) => Some(kind.slot_count()),
            (None, Some(dialog)) if window.surface.container == DIALOG => Some(dialog.cells.len() as u32),
            _ => None,
        };
        let Some(container_slots) = container_slots else {
            report.push(
                "inventory.container.unknown",
                format!("manifest.windows.{window_name}.surface.container"),
                format!("unsupported container `{}`", window.surface.container),
            );
            continue;
        };
        let mut claims = SlotClaims {
            window_name,
            kind,
            container_slots,
            owners: BTreeMap::new(),
            fills: BTreeMap::new(),
            routes: BTreeMap::new(),
        };
        let paths = case_paths(&window.switches);
        for (name, item) in &window.items {
            let path = paths.items.get(name).map(Vec::as_slice).unwrap_or_default();
            claims.own(&format!("item `{name}`"), path, &item.slots, report);
        }
        validate_inputs(window, &mut claims, report);
        validate_collections(window, &paths, &mut claims, report);
        validate_regions(window, &paths, &mut claims, report);
    }
}

/// Slot ownership tracks the slot a control fills; routing is a separate, also-exclusive map so a region can route a
/// slot whose contents an item, collection, or anvil input owns. Regions in mutually exclusive switch cases may share both.
struct SlotClaims<'a> {
    window_name: &'a str,
    /// The inventory screen; `None` for a dialog.
    kind: Option<ContainerKind>,
    /// The slots of the container, or the cells of a dialog.
    container_slots: u32,
    owners: BTreeMap<SlotRefEntry, Vec<(String, CasePath)>>,
    fills: BTreeMap<SlotRefEntry, Vec<(String, CasePath)>>,
    routes: BTreeMap<SlotRefEntry, Vec<(String, CasePath)>>,
}

impl SlotClaims<'_> {
    fn check_bounds(&self, owner: &str, slot: &SlotRefEntry, report: &mut ValidationReport) {
        let valid = match slot.area {
            SlotAreaEntry::Container => slot.index < self.container_slots,
            SlotAreaEntry::Player => self.kind.is_some() && slot.index < 36,
        };
        if !valid {
            report.push(
                "inventory.slot.out_of_bounds",
                format!("manifest.windows.{}", self.window_name),
                format!("{owner} owns invalid {:?} slot {}", slot.area, slot.index),
            );
        }
    }

    /// A region's fill must not duplicate contents an owner holds whenever the region is active, nor another fill.
    fn fill(&mut self, owner: &str, path: &[(String, String)], slots: &[SlotRefEntry], report: &mut ValidationReport) {
        for slot in slots {
            self.check_bounds(owner, slot, report);
            let always = self.owners.get(slot).into_iter().flatten().find(|(_, other)| path.starts_with(other));
            let filled = self.fills.get(slot).into_iter().flatten().find(|(_, other)| !exclusive_cases(path, other));
            if let Some((previous, _)) = always.or(filled) {
                report.push(
                    "inventory.slot.duplicate_owner",
                    format!("manifest.windows.{}", self.window_name),
                    format!("{:?} slot {} is owned by both {previous} and {owner}", slot.area, slot.index),
                );
            }
            self.fills.entry(*slot).or_default().push((owner.to_string(), path.to_vec()));
        }
    }

    fn own(&mut self, owner: &str, path: &[(String, String)], slots: &[SlotRefEntry], report: &mut ValidationReport) {
        for slot in slots {
            self.check_bounds(owner, slot, report);
            let owners = self.owners.entry(*slot).or_default();
            if let Some((previous, _)) = owners.iter().find(|(_, other)| !exclusive_cases(path, other)) {
                report.push(
                    "inventory.slot.duplicate_owner",
                    format!("manifest.windows.{}", self.window_name),
                    format!("{:?} slot {} is owned by both {previous} and {owner}", slot.area, slot.index),
                );
            }
            owners.push((owner.to_string(), path.to_vec()));
        }
    }

    /// Route clicks on `slot` to `name`. `describe` renders `(previous, current)` router names for the
    /// duplicate-route finding.
    fn route(&mut self, slot: SlotRefEntry, path: &[(String, String)], name: &str, report: &mut ValidationReport) {
        let routes = self.routes.entry(slot).or_default();
        if let Some((previous, _)) = routes.iter().find(|(_, other)| !exclusive_cases(path, other)) {
            report.push(
                "inventory.slot.duplicate_route",
                format!("manifest.windows.{}", self.window_name),
                format!("{:?} slot {} routes clicks to both {previous} and {name}", slot.area, slot.index),
            );
        }
        routes.push((name.to_string(), path.to_vec()));
    }
}

fn validate_regions(window: &WindowEntry, paths: &CasePaths, claims: &mut SlotClaims, report: &mut ValidationReport) {
    for (name, region) in &window.regions {
        let path = paths.regions.get(name).map(Vec::as_slice).unwrap_or_default();
        let owner = format!("region `{name}`");
        claims.fill(&owner, path, region.filled_slots(), report);
        validate_fill_slots(claims.window_name, name, region, report);
        if region.action.is_some() || region.link.is_some() {
            for slot in &region.slots {
                claims.route(*slot, path, &owner, report);
            }
        }
    }
}

/// A region fills only slots it routes; it may fill none when content owners hold every slot it routes.
fn validate_fill_slots(window_name: &str, name: &str, region: &RegionEntry, report: &mut ValidationReport) {
    let Some(fill_slots) = &region.fill_slots else {
        return;
    };
    for slot in fill_slots {
        if !region.slots.contains(slot) {
            report.push(
                "inventory.slot.fill_not_routed",
                format!("manifest.windows.{window_name}.regions.{name}.fill_slots"),
                format!("region `{name}` fills {:?} slot {} that it does not route", slot.area, slot.index),
            );
        }
    }
}

fn validate_inputs(window: &WindowEntry, claims: &mut SlotClaims, report: &mut ValidationReport) {
    let window_name = claims.window_name;
    if window.inputs.len() > 1 {
        report.push(
            "inventory.input.too_many",
            format!("manifest.windows.{window_name}.inputs"),
            "anvil surfaces support at most one native text input",
        );
    }
    for (name, input) in &window.inputs {
        claims.own(&format!("anvil input `{name}`"), &[], &[input.slot], report);
        if claims.kind != Some(ContainerKind::Anvil) {
            report.push(
                "inventory.input.surface_mismatch",
                format!("manifest.windows.{window_name}.inputs.{name}"),
                "anvil input requires container `anvil`",
            );
        }
        let expected_slot = SlotRefEntry { area: SlotAreaEntry::Container, index: 0 };
        if input.slot != expected_slot {
            report.push(
                "inventory.input.slot_mismatch",
                format!("manifest.windows.{window_name}.inputs.{name}.slot"),
                "anvil input must own container slot 0",
            );
        }
    }
}

fn validate_collections(
    window: &WindowEntry,
    paths: &CasePaths,
    claims: &mut SlotClaims,
    report: &mut ValidationReport,
) {
    for (name, collection) in &window.collections {
        let path = paths.collections.get(name).map(Vec::as_slice).unwrap_or_default();
        // An action collection's clicks take precedence over a region routing the same slot.
        claims.own(&format!("collection `{name}`"), path, &collection.slots, report);
    }
}
