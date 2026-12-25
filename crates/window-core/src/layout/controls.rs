use std::mem::{replace, take};

use super::Solver;
use super::flex::hover_conflict;
use super::target::LayoutTarget;
use crate::Result;
use crate::geometry::{Rect, Size};
use crate::inventory::{InventorySlotRef, SlotPattern, SlotRectClaim};
use crate::ir::{AnvilInputIr, CollectionIr, Hitbox, HoverIr, ItemIr, Layer, RegionIr};
use crate::model::{Element, Hover, Region};
use crate::surface::ContainerKind;

impl<T: LayoutTarget> Solver<'_, T> {
    /// Emits item `name` over `slots`, resolved from its slot source or its laid-out rect.
    pub(super) fn place_item(&mut self, name: &str, slots: Vec<InventorySlotRef>) -> Result<Size> {
        self.require_inventory(name)?;
        self.register_name(name)?;
        if slots.is_empty() {
            return Err(self.target.layout_err(format!("item `{name}` must define at least one slot")));
        }
        self.items.push(ItemIr { name: name.to_string(), slots });
        Ok(Size::new(0, 0))
    }

    /// Emits collection `name` with one cell per slot of `slots`, resolved from its slot source or its laid-out
    /// rect.
    pub(super) fn place_collection(
        &mut self,
        name: &str,
        slots: Vec<InventorySlotRef>,
        frame: Option<&str>,
        selected_sprite: Option<String>,
        action: bool,
    ) -> Result<Size> {
        self.require_inventory(name)?;
        self.register_name(name)?;
        if slots.is_empty() {
            return Err(self.target.layout_err(format!("collection `{name}` must define at least one slot")));
        }
        if let Some(frame) = frame {
            for slot in &slots {
                let rect = self.slot_rect(name, *slot)?.slot_box();
                self.emit_frame(frame, rect, None, &format!("collection `{name}` frame"))?;
            }
        }
        if selected_sprite.is_some() {
            self.layers.push(Layer::Collection(name.to_string()));
        }
        self.collections.push(CollectionIr { name: name.to_string(), slots, selected_sprite, action });
        Ok(Size::new(0, 0))
    }

    /// Emits `region` over `rect`. Its slots are `slots`, or else the inventory slots `rect` overlaps; a target
    /// without inventory slots gives it none.
    pub(super) fn place_region(
        &mut self,
        region: &Region,
        rect: Rect,
        slots: Option<Vec<InventorySlotRef>>,
    ) -> Result<()> {
        let name = match &region.name {
            Some(name) => name.clone(),
            None => {
                let name = format!("region~{}", self.next_region);
                self.next_region += 1;
                name
            }
        };
        self.require_interaction(&name)?;
        self.register_name(&name)?;
        let source = match &region.debug_name {
            Some(debug_name) => debug_name.clone(),
            None => format!("region `{name}`"),
        };
        self.check_inside_bounds(rect, &source)?;
        let hover = match &region.hover {
            Some(Hover::Content(children)) => Some(self.place_hover(children, rect, &source)?),
            Some(hover) => Some(self.hover_ir(hover, rect, &source)?),
            None => None,
        };
        if self.target.container_kind().is_none() && region.item_model.is_some() {
            return Err(self.target.layout_err(format!(
                "{source} sets `item_model`, which draws the hitbox item of inventory slots, and a {} has none",
                self.target.kind()
            )));
        }
        let hitbox = (region.tooltip.is_some() || region.item_model.is_some())
            .then(|| Hitbox { item_model: region.item_model.clone(), tooltip: region.tooltip.clone() });
        self.regions.push(RegionIr {
            action: region.name.clone(),
            name,
            rect,
            slots,
            unowned: false,
            default_action: region.default_action.clone(),
            hitbox,
            hover,
            source,
        });
        Ok(())
    }

    /// Lays out what the region at `rect` draws while hovered: its static draws and layers become the hover's own.
    fn place_hover(&mut self, children: &[Element], rect: Rect, source: &str) -> Result<HoverIr> {
        if self.target.container_kind().is_none() {
            return Err(self.target.layout_err(format!(
                "{source} has elements in its `hover`, which only container windows support; use hover art"
            )));
        }
        for child in children {
            if let Some(error) = hover_conflict(child) {
                return Err(self.target.layout_err(format!("{source} `hover`: {error}")));
            }
        }
        let outer = (take(&mut self.draws), take(&mut self.layers), take(&mut self.art_run));
        self.in_hover = true;
        let placed = self.place_children(children, rect);
        self.in_hover = false;
        let draws = replace(&mut self.draws, outer.0);
        let layers = replace(&mut self.layers, outer.1);
        self.art_run = outer.2;
        placed?;
        Ok(HoverIr::Content { draws, layers })
    }

    /// The inventory slots `rect` overlaps, for a slot-bound element laid out by a box.
    pub(super) fn slots_under(&self, name: &str, rect: Rect) -> Result<Vec<InventorySlotRef>> {
        let kind = self.target.container_kind().ok_or_else(|| self.target.interaction_err(name))?;
        Ok(kind.slot_refs_overlapping(&rect))
    }

    pub(super) fn place_anvil_input(&mut self, name: &str, initial: &str, item_model: Option<&str>) -> Result<Size> {
        if self.target.container_kind() != Some(ContainerKind::Anvil) {
            return Err(self.target.layout_err(format!("anvil_input `{name}` requires container `anvil`")));
        }
        if !self.inputs.is_empty() {
            return Err(self.target.layout_err("anvil surfaces support exactly one anvil_input"));
        }
        self.register_name(name)?;
        self.inputs.push(AnvilInputIr {
            name: name.to_string(),
            initial: initial.to_string(),
            item_model: item_model.map(str::to_string),
        });
        Ok(Size::new(0, 0))
    }

    /// Emits a claim-only region named `name` over the slots of `pattern`; `Unowned` claims only the slots no other
    /// control owns.
    pub(super) fn place_claim(
        &mut self,
        name: &str,
        source: &str,
        pattern: &SlotPattern,
        claim: SlotRectClaim,
    ) -> Result<()> {
        self.require_slot_patterns(name)?;
        self.register_name(name)?;
        let slots = self.resolve_pattern_slots(name, pattern)?;
        if slots.is_empty() {
            return Err(self.target.layout_err(format!("{source} resolved to no slots")));
        }
        let rect = self.target.container_kind().and_then(|kind| kind.slot_ref_bounds(&slots)).unwrap_or_default();
        self.regions.push(RegionIr {
            name: name.to_string(),
            rect,
            slots: Some(slots),
            unowned: claim == SlotRectClaim::Unowned,
            action: None,
            default_action: None,
            hitbox: None,
            hover: None,
            source: source.to_string(),
        });
        Ok(())
    }
}
