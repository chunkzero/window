use std::collections::BTreeSet;

use super::Solver;
use super::target::LayoutTarget;
use crate::Result;
use crate::error::Error;
use crate::geometry::Rect;
use crate::text_font::TextFont;

impl<T: LayoutTarget> Solver<'_, T> {
    pub(super) fn require_interaction(&self, name: &str) -> Result<()> {
        if self.target.allows_interaction() { Ok(()) } else { Err(self.target.interaction_err(name)) }
    }

    /// Requires inventory slots for `name`, which only container windows have.
    pub(super) fn require_inventory(&self, name: &str) -> Result<()> {
        self.require_interaction(name)?;
        if self.target.container_kind().is_some() { Ok(()) } else { Err(self.target.inventory_err(name)) }
    }

    pub(super) fn require_slot_patterns(&self, name: &str) -> Result<()> {
        if self.target.allows_interaction() { Ok(()) } else { Err(self.target.slot_pattern_err(name)) }
    }

    pub(super) fn require_sprite_slots(&self, name: &str) -> Result<()> {
        if self.target.allows_sprite_slots() { Ok(()) } else { Err(self.target.sprite_slot_err(name)) }
    }

    pub(super) fn warn_if_overflow(&mut self, rect: Rect, what: &str) {
        if !self.in_hover && !self.target.visual_bounds().contains(&rect) {
            self.warnings.push(self.target.overflow_warning(rect, what));
        }
    }

    pub(super) fn warn_if_static_text_overflow(
        &mut self,
        text: &str,
        visible_width: u32,
        reserved_width: u32,
        name: &str,
    ) {
        if visible_width > reserved_width {
            self.warnings.push(format!(
                "{} `{}`: label `{name}` text `{text}` is {visible_width}px wide but reserves {reserved_width}px",
                self.target.kind(),
                self.target.name(),
            ));
        }
    }

    pub(super) fn warn_if_unsupported_static_text(&mut self, text: &str, font: Option<&TextFont>, name: &str) {
        let unsupported: Vec<String> = text
            .chars()
            .filter(|&character| self.advance(font, character).is_none())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|character| format!("U+{:04X}", character as u32))
            .collect();
        if !unsupported.is_empty() {
            self.warnings.push(format!(
                "{} `{}`: label `{name}` uses unsupported shifted-font glyph(s) {}; use printable ASCII, window.text.small_caps, Window UI markers, or a sprite",
                self.target.kind(),
                self.target.name(),
                unsupported.join(", "),
            ));
        }
    }

    pub(super) fn check_inside_bounds(&self, rect: Rect, what: &str) -> Result<()> {
        if !self.target.bounds().contains(&rect) {
            return Err(self.target.outside_err(rect, what));
        }
        Ok(())
    }

    pub(super) fn check_text_constraints(&self, rect: Rect, name: &str, is_slot: bool) -> Result<()> {
        let kind = if is_slot { "slot" } else { "label" };
        if self.in_hover {
            return self.check_hover_reach(rect, &format!("{kind} `{name}`"));
        }
        self.check_inside_bounds(rect, &format!("{kind} `{name}`"))?;
        if rect.y < self.target.min_text_y() {
            return Err(self.target.text_limit_err(kind, name, rect.y));
        }
        Ok(())
    }

    /// Hover text encodes its position from the center of the GUI in 10 bits across and 9 down.
    fn check_hover_reach(&self, rect: Rect, what: &str) -> Result<()> {
        let gui = self.target.bounds().size();
        let (x, y) = ((gui.width / 2) as i32, (gui.height / 2) as i32);
        if Rect::new(x - 512, y - 256, 1024, 512).contains(&rect) {
            return Ok(());
        }
        Err(self.target.layout_err(format!(
            "{what} in a hover is at ({}, {}), too far from the middle of the window; hover text may reach 512 px left \
             or right of it and 256 px above or below",
            rect.x, rect.y
        )))
    }

    pub(super) fn next_label_name(&mut self) -> String {
        let name = format!("label_{}", self.next_label);
        self.next_label += 1;
        name
    }

    pub(super) fn register_name(&mut self, name: &str) -> Result<()> {
        if !self.names.insert(name.to_string()) {
            return Err(Error::Validation(format!(
                "duplicate name `{name}` in {} `{}` ({})",
                self.target.kind(),
                self.target.name(),
                self.target.duplicate_namespace()
            )));
        }
        Ok(())
    }
}
