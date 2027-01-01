//! One file per window and HUD: its struct, what players can do in it, and the code that draws it.

use std::collections::BTreeMap;

use crate::ir::{Align, CLOSE_ACTION, HandleKind, HandleRole, Layer};
use crate::manifest::{
    ArtEntry, DialogEntry, HudEntry, Manifest, RegionEntry, SlotAreaEntry, SlotEntry, SlotRefEntry, SpriteSlotEntry,
    SwitchEntry, WindowEntry,
};
use crate::{Error, Result};

use super::handles::{Handles, element};
use super::{BloodWriter, Taken, color, markup, pack, pascal, string, strings};

pub(super) fn generate_window(
    name: &str,
    window: &WindowEntry,
    manifest: &Manifest,
    namespace: &str,
    taken: &mut Taken,
) -> Result<String> {
    let ty = pascal(name);
    taken.claim(&ty, format!("window `{name}`"))?;
    taken.claim(&format!("{ty}Act"), format!("what players do in window `{name}`"))?;
    let handles = Handles::new(ty, &window.handles, Some(window), taken)?;
    let mut painter = Painter::new(&handles, &window.switches)?;
    painter.window(window, manifest)?;

    let ty = &handles.ty;
    let mut w = BloodWriter::file(namespace);
    handles.declare(&mut w, format!("The `{name}` window. Show it with `window.Windows.show`."));
    handles.declare_acts(&mut w, &format!("the `{name}` window"));
    w.blank();
    w.open(format_args!("impl window.View for {ty} {{"));
    w.line(format_args!("fn name() -> str {{ {} }}", string(name)));
    let v = if painter.reads() { "v" } else { "_v" };
    w.open(format_args!("fn paint({v}: {ty}) -> window.Painted {{"));
    let surface = &window.surface;
    let (name, [width, height], origin) = (string(name), surface.size, surface.title_origin[0]);
    match &surface.dialog {
        Some(page) => {
            w.open(format_args!(
                "let d = window.Draw.dialog(Pack {{}}, {name}, ({width}, {height}), {origin}, window.Dialog {{"
            ));
            dialog(&mut w, page);
            w.close("})");
        }
        None => w.line(format_args!(
            "let d = window.Draw.new(Pack {{}}, {name}, mc.menu.{}, ({width}, {height}), {origin})",
            surface.container.to_uppercase(),
        )),
    }
    painter.write(&mut w);
    w.line("d.done()");
    w.close("}");
    w.close("}");
    declare_fits(&mut w, &handles, &window.slots);
    Ok(w.finish())
}

/// The fields of the runtime's `window.Dialog`.
fn dialog(w: &mut BloodWriter, page: &DialogEntry) {
    for (name, body) in [("top", &page.top), ("main", &page.main)] {
        w.line(format_args!("{name}: window.DialogBody {{ width: {}, end: {} }},", body.width, string(&body.end)));
    }
    if let Some(scene) = &page.scene {
        w.line(format_args!("scene: {},", string(scene)));
    }
    if let Some(footer) = &page.footer {
        w.line(format_args!("button: {},", footer.width));
    }
    w.line(format_args!("title_end: {},", string(&page.header.end)));
    w.open("cells: [");
    for cell in &page.cells {
        let mut fields = format!("lead: {}, hit: {}", string(&cell.lead), string(&cell.hit));
        if cell.above {
            fields.push_str(", above: true");
        }
        if !cell.models.is_empty() {
            fields.push_str(&format!(", models: {}", strings(&cell.models)));
        }
        if let Some(count) = &cell.count {
            let font = string(&count.font);
            fields.push_str(&format!(", count: .Some(window.DialogCount {{ right: {}, font: {font} }})", count.right));
        }
        w.line(format_args!("window.DialogCell {{ {fields} }},"));
    }
    w.close("],");
}

pub(super) fn generate_hud(name: &str, hud: &HudEntry, namespace: &str, taken: &mut Taken) -> Result<String> {
    let ty = format!("{}Hud", pascal(name));
    taken.claim(&ty, format!("HUD `{name}`"))?;
    let handles = Handles::new(ty, &hud.handles, None, taken)?;
    let mut painter = Painter::new(&handles, &hud.switches)?;
    painter.hud = true;
    painter.placed = hud.shader.is_some();
    let scene = Scene { slots: &hud.slots, art: &hud.art, switches: &hud.switches, window: None };
    for layer in &hud.layers {
        painter.layer(layer, &scene, false)?;
    }

    let ty = &handles.ty;
    let place = match hud.surface.channel.as_str() {
        "bossbar" => "the name of a boss bar",
        "sidebar" => "a line of the sidebar",
        _ => "the action bar. Show it with `window.show_action_bar`",
    };
    let mut w = BloodWriter::file(namespace);
    handles.declare(&mut w, format!("The `{name}` HUD, for {place}."));
    w.blank();
    w.doc("The text that draws it.");
    let v = if painter.reads() { "v" } else { "_v" };
    w.open(format_args!("pub fn {ty}.text({v}: {ty}) -> mc.Text {{"));
    let marker =
        hud.shader.as_ref().map_or(".None".into(), |shader| format!(".Some({})", color(&shader.static_marker)));
    w.line(format_args!(
        "let d = window.HudDraw.new(Pack {{}}, {}, {marker}, {})",
        hud.surface.width,
        string(&hud.static_text)
    ));
    painter.write(&mut w);
    w.line("d.done()");
    w.close("}");
    declare_fits(&mut w, &handles, &hud.slots);
    Ok(w.finish())
}

/// A function for each text handle that shortens text to the narrowest slot showing it.
fn declare_fits(w: &mut BloodWriter, handles: &Handles, slots: &BTreeMap<String, SlotEntry>) {
    for (id, handle) in handles.iter().filter(|(_, handle)| handle.kind == HandleKind::Text) {
        let shown = handle.uses.iter().filter(|use_| use_.role == HandleRole::Slot);
        let one_line = shown.filter_map(|use_| slots.get(&use_.entry)).filter(|slot| slot.lines.is_none());
        if let Some(slot) = one_line.min_by_key(|slot| slot.width) {
            w.blank();
            w.doc(format_args!("Shortens text with an ellipsis so that it fits `{id}` with `suffix` after it."));
            w.open(format_args!(
                "pub fn {}.fit_{id}(text: mc.Text, suffix: mc.Text = mc.Text {{}}) -> mc.Text {{",
                handles.ty
            ));
            w.line(format_args!("window.fit(Pack {{}}, {}, text, suffix)", text_slot(slot)));
            w.close("}");
        }
    }
}

/// What the layers of a surface refer to.
struct Scene<'a> {
    slots: &'a BTreeMap<String, SlotEntry>,
    art: &'a BTreeMap<String, ArtEntry>,
    switches: &'a BTreeMap<String, SwitchEntry>,
    /// The window and the pack's sprites; HUDs have no sprites.
    window: Option<(&'a WindowEntry, &'a Manifest)>,
}

/// A switch and one of its cases.
type Case = (String, String);

/// Collects the calls that draw a surface, each with the case it takes to be active.
struct Painter<'a> {
    handles: &'a Handles<'a>,
    /// The case that each entry lies in, by the kind of entry and its name.
    homes: BTreeMap<(&'static str, String), Case>,
    /// The condition of each case, by itself.
    conditions: BTreeMap<Case, String>,
    calls: Vec<(Option<Case>, String)>,
    hud: bool,
    /// Whether the text shader moves the surface, which tells its parts by their colors.
    placed: bool,
}

impl<'a> Painter<'a> {
    fn new(handles: &'a Handles<'a>, switches: &BTreeMap<String, SwitchEntry>) -> Result<Self> {
        let (mut homes, mut conditions) = (BTreeMap::new(), BTreeMap::new());
        for (key, switch) in switches {
            for case in &switch.cases {
                let here = (key.clone(), case.value.clone());
                conditions.insert(here.clone(), handles.condition(key, &case.value)?);
                let entries = [
                    ("slot", &case.slots),
                    ("sprite", &case.sprite_slots),
                    ("region", &case.regions),
                    ("switch", &case.switches),
                    ("item", &case.items),
                    ("collection", &case.collections),
                    ("art", &case.art),
                ];
                for (kind, names) in entries {
                    homes.extend(names.iter().map(|name| ((kind, name.clone()), here.clone())));
                }
            }
        }
        Ok(Self { handles, homes, conditions, calls: Vec::new(), hud: false, placed: false })
    }

    fn call(&mut self, home: Option<Case>, call: String) {
        self.calls.push((home, call));
    }

    fn home(&self, kind: &'static str, name: &str) -> Option<Case> {
        self.homes.get(&(kind, name.to_string())).cloned()
    }

    /// Whether the calls read the struct at all.
    fn reads(&self) -> bool {
        self.calls.iter().any(|(case, call)| case.is_some() || call.contains("v."))
    }

    fn window(&mut self, window: &'a WindowEntry, manifest: &'a Manifest) -> Result<()> {
        if !window.static_text.is_empty() {
            self.call(None, format!("d.art({})", string(&window.static_text)));
        }
        let scene = Scene {
            slots: &window.slots,
            art: &window.art,
            switches: &window.switches,
            window: Some((window, manifest)),
        };
        for layer in &window.layers {
            self.layer(layer, &scene, false)?;
        }
        for (name, item) in &window.items {
            let (id, _, use_) = self.handles.find(HandleRole::Item, name)?;
            let all = format!("v.{id}");
            let stack = match use_.at.as_slice() {
                [] => all,
                at => format!("{} ?? bloodyhell.Stack {{}}", element(&all, at)),
            };
            self.call(self.home("item", name), format!("d.item({}, {stack})", slots(&item.slots)));
        }
        for (name, cells) in &window.collections {
            let (id, ..) = self.handles.find(HandleRole::Collection, name)?;
            let (home, slots) = (self.home("collection", name), slots(&cells.slots));
            self.call(home.clone(), format!("d.cells({slots}, v.{id})"));
            if cells.action {
                self.call(home, format!("d.press_cells({slots}, {})", string(id)));
            }
        }
        for (name, region) in &window.regions {
            self.region(name, region, &scene)?;
        }
        for (name, input) in &window.inputs {
            let (id, ..) = self.handles.find(HandleRole::Input, name)?;
            let model = input.item_model.as_ref().map_or(String::new(), |model| format!(", {}", string(model)));
            self.call(None, format!("d.field({}, {}, v.{id}{model})", input.slot.index, string(id)));
        }
        let Some(dialog) = &window.surface.dialog else { return Ok(()) };
        let header = &dialog.header;
        if !header.static_text.is_empty() || !header.layers.is_empty() {
            self.call(None, format!("d.header({}, {})", header.origin[0], string(&header.static_text)));
            for layer in &header.layers {
                self.layer(layer, &scene, false)?;
            }
        }
        if let Some(footer) = &dialog.footer {
            self.call(None, format!("d.footer({}, {})", footer.origin[0], string(&footer.static_text)));
            for layer in &footer.layers {
                self.layer(layer, &scene, false)?;
            }
        }
        Ok(())
    }

    fn region(&mut self, name: &str, region: &RegionEntry, scene: &Scene) -> Result<()> {
        let home = self.home("region", name);
        let filled = slots(region.filled_slots());
        let hitbox = region.hitbox.as_ref();
        let mut told = None;
        if let Some(tooltip) = hitbox.and_then(|hitbox| hitbox.tooltip.as_ref()) {
            let lines = std::iter::once(&tooltip.title).chain(&tooltip.lines);
            let lines = lines
                .map(|line| markup::text(line, region.hover.is_some()))
                .collect::<std::result::Result<Vec<_>, _>>();
            let lines = lines.map_err(|error| {
                let source = region.source.as_deref().unwrap_or(name);
                Error::Validation(format!("the tooltip of {source} in `{}` {error}", self.handles.ty))
            })?;
            told = Some(format!("[{}]", lines.join(", ")));
        }
        let live = hitbox.and_then(|hitbox| hitbox.live_tooltip.as_ref());
        if let Some(entry) = live {
            let (id, _, use_) = self.handles.find(HandleRole::Tooltip, entry)?;
            let lines = element(&format!("v.{id}"), &use_.at);
            told = Some(if use_.at.is_empty() { lines } else { format!("{lines} ?? []") });
        }
        if let Some(font) = hitbox.and_then(|hitbox| hitbox.tooltip_font.as_ref()) {
            told = told.map(|lines| format!("window.in_font({lines}, {})", string(font)));
        }
        let mut looks = told.as_ref().map_or(String::new(), |lines| format!(", {lines}"));
        if let Some(model) = hitbox.and_then(|hitbox| hitbox.item_model.as_ref()) {
            looks = format!("{}, {}", if looks.is_empty() { ", []" } else { &looks }, string(model));
        }
        // In a dialog items lie on the region, and show its hover and its live tooltip.
        let mut items = Vec::new();
        if scene.window.is_some_and(|(window, _)| window.surface.dialog.is_some()) {
            items.extend(region.slots.iter().filter(|slot| !region.filled_slots().contains(slot)).copied());
        }
        let on_items = match &told {
            _ if items.is_empty() => None,
            Some(lines) if live.is_some() => Some(format!("d.hovered_items({}, .Some({lines}))", slots(&items))),
            _ => region.hover.as_ref().map(|_| format!("d.hovered_items({})", slots(&items))),
        };
        if let Some(hover) = &region.hover {
            self.call(home.clone(), format!("d.hover({})", string(&hover.text)));
            for layer in &hover.layers {
                self.layer(layer, scene, true)?;
            }
            on_items.into_iter().for_each(|call| self.call(home.clone(), call));
            self.call(home.clone(), format!("d.hovered_hitbox({filled}{looks})"));
        } else if hitbox.is_some() {
            on_items.into_iter().for_each(|call| self.call(home.clone(), call));
            self.call(home.clone(), format!("d.hitbox({filled}{looks})"));
        } else if !region.filled_slots().is_empty() {
            self.call(home.clone(), format!("d.item({filled}, bloodyhell.Stack {{}})"));
        }
        if let Some(entry) = &region.link {
            let (id, _, use_) = self.handles.find(HandleRole::Link, entry)?;
            let url = element(&format!("v.{id}"), &use_.at);
            let url = if use_.at.is_empty() { url } else { format!("{url} ?? .None") };
            self.call(home.clone(), format!("d.link({}, {}, {url})", slots(&region.slots), string(entry)));
        }
        if let Some(action) = &region.action {
            let click = if action == CLOSE_ACTION { None } else { self.handles.click(action)? };
            let click = match (click, &region.default_action) {
                (Some((id, at)), _) if at == "0" => Some(string(&id)),
                (Some((id, at)), _) => Some(format!("{}, {at}", string(&id))),
                (None, Some(default)) => Some(string(default)),
                (None, None) => None,
            };
            if let Some(click) = click {
                self.call(home, format!("d.press({}, {click})", slots(&region.slots)));
            }
        }
        Ok(())
    }

    fn layer(&mut self, layer: &Layer, scene: &Scene, hover: bool) -> Result<()> {
        match layer {
            Layer::Slot(name) => {
                let slot = entry(scene.slots, name)?;
                self.slot(name, slot, hover)?;
            }
            Layer::Art(name) => self.art(name, entry(scene.art, name)?, hover)?,
            Layer::Switch(key) => {
                let draw = if hover { "d.hover_art" } else { "d.art" };
                let cases = entry(scene.switches, key)?.cases.iter().filter(|case| !case.static_text.is_empty());
                for case in cases {
                    let call = format!("{draw}({})", string(&case.static_text));
                    self.call(Some((key.clone(), case.value.clone())), call);
                }
            }
            Layer::SpriteSlot(name) => {
                let (window, manifest) = scene.window.ok_or_else(|| unknown(name))?;
                let slot = entry(&window.sprite_slots, name)?;
                let home = self.home("sprite", name);
                let tint = self.tint(slot.tint.as_deref(), &BTreeMap::new(), "")?;
                let place = sprite_slot(slot);
                if let Some(sprite) = &slot.sprite {
                    let sprite = pack::glyph(entry(&manifest.sprites, sprite)?);
                    self.call(home, format!("d.sprite({place}, {sprite}{tint})"));
                    return Ok(());
                }
                let (id, _, use_) = self.handles.find(HandleRole::SpriteSlot, name)?;
                let some = if use_.at.is_empty() { ".Some(x)" } else { ".Some(.Some(x))" };
                let sprite = element(&format!("v.{id}"), &use_.at);
                self.call(home, format!("if {sprite} is {some} {{ d.sprite({place}, x.glyph(){tint}) }}"));
            }
            Layer::Collection(name) => {
                let (window, manifest) = scene.window.ok_or_else(|| unknown(name))?;
                let cells = entry(&window.collections, name)?;
                let (id, ..) = self.handles.find(HandleRole::Collection, name)?;
                let home = self.home("collection", name);
                for (index, cell) in cells.selection.iter().enumerate() {
                    let Some(sprite) = &cell.sprite else { continue };
                    let sprite = pack::glyph(entry(&manifest.sprites, sprite)?);
                    let place = sprite_slot(cell);
                    self.call(
                        home.clone(),
                        format!("if v.{id}_selected == .Some({index}) {{ d.sprite({place}, {sprite}) }}"),
                    );
                }
            }
        }
        Ok(())
    }

    fn slot(&mut self, name: &str, slot: &SlotEntry, hover: bool) -> Result<()> {
        let home = self.home("slot", name);
        let own = slot.shader_marker.as_ref().or(slot.shader_color.as_ref()).unwrap_or(&slot.color);
        let ink = self.tint(slot.tint.as_deref(), &slot.tint_markers, own)?;
        let fonts = slot.lines.as_ref().map_or(String::new(), |lines| format!(", {}", strings(&lines.fonts)));
        let draw = if hover { "d.hover_text" } else { "d.text" };
        let place = text_slot(slot);
        if let Some(text) = &slot.text {
            self.call(home, format!("{draw}({place}{ink}, mc.Text {{ text: {} }}{fonts})", string(text)));
            return Ok(());
        }
        let (id, _, use_) = self.handles.find(HandleRole::Slot, name)?;
        let text = element(&format!("v.{id}"), &use_.at);
        self.call(
            home,
            match use_.at.is_empty() {
                true => format!("{draw}({place}{ink}, {text}{fonts})"),
                false => format!("if {text} is .Some(x) {{ {draw}({place}{ink}, x{fonts}) }}"),
            },
        );
        Ok(())
    }

    fn art(&mut self, name: &str, art: &ArtEntry, hover: bool) -> Result<()> {
        let home = self.home("art", name);
        let ink = self.tint(art.tint.as_deref(), &art.tint_markers, "")?;
        let Some(bar) = &art.bar else {
            let draw = if hover { "d.hover_art" } else { "d.art" };
            self.call(home, format!("{draw}({}{ink})", string(&art.static_text)));
            return Ok(());
        };
        let (id, _, use_) = self.handles.find(HandleRole::Bar, &bar.name)?;
        let share = element(&format!("v.{id}"), &use_.at);
        let share = if use_.at.is_empty() { share } else { format!("{share} ?? 0.0") };
        self.call(
            home,
            if hover {
                format!("d.hover_bar({}, {}, {share}{ink})", string(&art.static_text), bar.width)
            } else {
                let advances: Vec<String> =
                    bar.advances.iter().map(|(c, advance)| format!("({:#x}, {advance})", *c as u32)).collect();
                format!(
                    "d.bar(window.Bar {{ x: {}, width: {} }}, {}, [{}], {share}{ink})",
                    bar.x,
                    bar.width,
                    strings(&bar.levels),
                    advances.join(", ")
                )
            },
        );
        Ok(())
    }

    /// The color argument of a call: what a tint says, else `own`, else none at all.
    fn tint(&self, tint: Option<&str>, markers: &BTreeMap<String, String>, own: &str) -> Result<String> {
        let Some(id) = tint else {
            return Ok(if own.is_empty() { String::new() } else { format!(", {}", color(own)) });
        };
        let handle = self.handles.get(id).ok_or_else(|| unknown(id))?;
        let ink = if self.placed {
            let arms = handle
                .values
                .iter()
                .map(|value| Ok(format!(".{} => {}", pascal(value), color(entry(markers, value)?))));
            format!("match v.{id} {{ {} }}", arms.collect::<Result<Vec<_>>>()?.join(", "))
        } else {
            format!("v.{id}.color()")
        };
        // Art of a HUD without a color is drawn like the static art.
        Ok(if self.hud && own.is_empty() { format!(", .Some({ink})") } else { format!(", {ink}") })
    }

    /// Writes the calls, those in a row that take the same case as one block.
    fn write(&self, w: &mut BloodWriter) {
        let mut names: BTreeMap<Case, String> = BTreeMap::new();
        for (case, _) in &self.calls {
            if let Some(case) = case {
                self.name_case(w, case, &mut names);
            }
        }
        for run in self.calls.chunk_by(|a, b| a.0 == b.0) {
            match &run[0].0 {
                None => run.iter().for_each(|(_, call)| w.line(call)),
                Some(case) => {
                    w.open(format_args!("if {} {{", names[case]));
                    run.iter().for_each(|(_, call)| w.line(call));
                    w.close("}");
                }
            }
        }
    }

    /// Declares whether `case` shows, after the case around it.
    fn name_case(&self, w: &mut BloodWriter, case: &Case, names: &mut BTreeMap<Case, String>) -> String {
        if let Some(name) = names.get(case) {
            return name.clone();
        }
        let outer = self.home("switch", &case.0).map(|outer| self.name_case(w, &outer, names));
        let name = format!("case_{}", names.len());
        let condition = &self.conditions[case];
        match outer {
            Some(outer) => w.line(format_args!("let {name} = {outer} && {condition}")),
            None => w.line(format_args!("let {name} = {condition}")),
        }
        names.insert(case.clone(), name.clone());
        name
    }
}

fn unknown(name: &str) -> Error {
    Error::Manifest(format!("a layer names `{name}`, which the surface does not have"))
}

fn entry<'a, T>(entries: &'a BTreeMap<String, T>, name: &str) -> Result<&'a T> {
    entries.get(name).ok_or_else(|| unknown(name))
}

fn slots(slots: &[SlotRefEntry]) -> String {
    let slots = slots.iter().map(|slot| match slot.area {
        SlotAreaEntry::Container => format!(".Window({})", slot.index),
        SlotAreaEntry::Player => format!(".Own({})", slot.index),
    });
    format!("[{}]", slots.collect::<Vec<_>>().join(", "))
}

fn align(align: Align) -> &'static str {
    match align {
        Align::Left => "",
        Align::Center => ", align: .Center",
        Align::Right => ", align: .Right",
    }
}

fn sprite_slot(slot: &SpriteSlotEntry) -> String {
    let SpriteSlotEntry { x, width, font, .. } = slot;
    format!("window.SpriteSlot {{ x: {x}, width: {width}{}, font: {} }}", align(slot.align), string(font))
}

fn text_slot(slot: &SlotEntry) -> String {
    let SlotEntry { x, y, width, font, .. } = slot;
    let mut out =
        format!("window.TextSlot {{ x: {x}, y: {y}, width: {width}{}, font: {}", align(slot.align), string(font));
    let flags = [
        ("shadow", slot.shadow),
        ("bold", slot.bold),
        ("italic", slot.italic),
        ("underlined", slot.underlined),
        ("strikethrough", slot.strikethrough),
        ("obfuscated", slot.obfuscated),
        ("ellipsis", slot.overflow.is_some()),
    ];
    for (name, _) in flags.iter().filter(|(_, on)| *on) {
        out.push_str(&format!(", {name}: true"));
    }
    if let Some(lines) = &slot.lines {
        out.push_str(&format!(", lines: {}, line_height: {}", lines.count, lines.line_height));
    }
    out + " }"
}
