//! The types a surface's typed handles declare, and the expressions that read them.

use std::collections::BTreeMap;

use crate::ir::{Handle, HandleKind, HandleRole, HandleUse};
use crate::manifest::WindowEntry;
use crate::{Error, Result};

use super::{BloodWriter, Taken, color, is_identifier, pascal, string};

/// The runtime names this action when a window closes.
const CLOSED: &str = "window:closed";

/// The handles of the window or HUD whose struct is `ty`.
pub(super) struct Handles<'a> {
    pub(super) ty: String,
    handles: &'a BTreeMap<String, Handle>,
    /// None for a HUD.
    window: Option<&'a WindowEntry>,
}

impl<'a> Handles<'a> {
    /// Rejects handles whose names Blood cannot take, or that `taken`, the names of the namespace, already has.
    pub(super) fn new(
        ty: String,
        handles: &'a BTreeMap<String, Handle>,
        window: Option<&'a WindowEntry>,
        taken: &mut Taken,
    ) -> Result<Self> {
        let this = Self { ty, handles, window };
        let ty = &this.ty;
        let (mut fields, mut acts) = (Taken::default(), Taken::default());
        acts.claim("Closed", "closing the window".into())?;
        for (id, handle) in handles {
            let source = || format!("{} `{id}` of `{ty}`", handle.kind.id());
            let shape = match handle.kind {
                HandleKind::Toggle | HandleKind::Selection | HandleKind::Collection | HandleKind::Input => 0,
                _ => 2,
            };
            if handle.shape.len() > shape {
                return Err(Error::Validation(format!("{} has a shape Blood generation does not know", source())));
            }
            if has_field(handle.kind) {
                if !is_identifier(id) {
                    return Err(Error::Validation(format!("{} is a reserved word in Blood", source())));
                }
                fields.claim(id, source())?;
            }
            if handle.selectable {
                fields.claim(&format!("{id}_selected"), format!("the selected cell of {}", source()))?;
            }
            if this.acts_on(handle) {
                let variant = pascal(id);
                if !is_identifier(&variant) {
                    return Err(Error::Validation(format!("{} is a reserved word in Blood", source())));
                }
                acts.claim(&variant, source())?;
            }
            if !handle.values.is_empty() {
                taken.claim(&format!("{ty}{}", pascal(id)), source())?;
                let mut variants = Taken::default();
                for value in &handle.values {
                    variant(value)?;
                    variants.claim(&pascal(value), format!("value `{value}` of {}", source()))?;
                }
            }
            if !handle.only.is_empty() {
                taken.claim(&format!("{ty}{}Sprite", pascal(id)), source())?;
            }
        }
        Ok(this)
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (&'a String, &'a Handle)> {
        self.handles.iter()
    }

    pub(super) fn get(&self, id: &str) -> Option<&'a Handle> {
        self.handles.get(id)
    }

    /// The handle that `entry` uses as `role`, and how.
    pub(super) fn find(&self, role: HandleRole, entry: &str) -> Result<(&'a str, &'a Handle, &'a HandleUse)> {
        let mut uses =
            self.handles.iter().flat_map(|(id, handle)| handle.uses.iter().map(move |use_| (id, handle, use_)));
        uses.find(|(_, _, use_)| use_.role == role && use_.entry == entry)
            .map(|(id, handle, use_)| (id.as_str(), handle, use_))
            .ok_or_else(|| Error::Validation(format!("`{entry}` of `{}` has no typed handle to draw it with", self.ty)))
    }

    /// The struct, with a field for everything the game decides.
    pub(super) fn declare(&self, w: &mut BloodWriter, doc: String) {
        for (id, handle) in self.handles {
            self.declare_values(w, id, handle);
        }
        w.blank();
        w.doc(doc);
        let fields = self.handles.iter().filter(|(_, handle)| has_field(handle.kind)).collect::<Vec<_>>();
        if fields.is_empty() {
            w.line(format_args!("pub struct {} {{}}", self.ty));
            return;
        }
        w.open(format_args!("pub struct {} {{", self.ty));
        for (id, handle) in fields {
            let ty = &self.ty;
            let (doc, item, default) = match handle.kind {
                HandleKind::Flag => ("", "bool".into(), String::new()),
                HandleKind::Toggle => {
                    ("", "bool".into(), format!(" = {}", handle.initial.as_deref().unwrap_or("false")))
                }
                HandleKind::Value | HandleKind::Tint => ("", format!("{ty}{}", pascal(id)), String::new()),
                HandleKind::Selection => {
                    let initial = handle.initial.as_deref().map(|value| format!(" = .{}", pascal(value)));
                    ("", format!("{ty}{}", pascal(id)), initial.unwrap_or_default())
                }
                HandleKind::Text => ("", "mc.Text".into(), String::new()),
                HandleKind::Sprite if handle.only.is_empty() => ("", "Option<Sprite>".into(), String::new()),
                HandleKind::Sprite => ("", format!("Option<{ty}{}Sprite>", pascal(id)), String::new()),
                HandleKind::Items => ("", "bloodyhell.Stack".into(), String::new()),
                HandleKind::Collection => ("What its cells hold.", "Vec<bloodyhell.Stack>".into(), String::new()),
                HandleKind::Input => {
                    ("What its text field says.", "str".into(), format!(" = {}", string(self.initial_text(handle))))
                }
                HandleKind::Fraction => ("How full the bar is, from 0 to 1.", "f64".into(), String::new()),
                HandleKind::Tooltip => (
                    "A title and the lines under it. Without any there is no tooltip.",
                    "Vec<mc.Text>".into(),
                    String::new(),
                ),
                HandleKind::Link => (
                    "The http or https URL that a click opens. Without one there is nothing to click.",
                    "Option<str>".into(),
                    String::new(),
                ),
                HandleKind::Action | HandleKind::Builtin => unreachable!("has no field"),
            };
            if !doc.is_empty() {
                w.doc(doc);
            }
            match handle.shape.as_slice() {
                [] => w.line(format_args!("pub {id}: {item}{default}")),
                [len] => {
                    w.doc(format_args!("Has {len}."));
                    w.line(format_args!("pub {id}: Vec<{item}>"));
                }
                [rows, columns, ..] => {
                    w.doc(format_args!("Has {rows} rows of {columns}."));
                    w.line(format_args!("pub {id}: Vec<Vec<{item}>>"));
                }
            }
            if handle.selectable {
                w.doc("The cell that is marked.");
                w.line(format_args!("pub {id}_selected: Option<u32> = .None"));
            }
        }
        w.close("}");
    }

    /// What the text field of an input handle says at first.
    fn initial_text(&self, handle: &Handle) -> &str {
        let entry = handle.uses.first().and_then(|use_| self.window?.inputs.get(&use_.entry));
        entry.map_or("", |input| &input.initial)
    }

    /// Whether players do something with it, which not every handle takes clicks for.
    fn acts_on(&self, handle: &Handle) -> bool {
        match handle.kind {
            HandleKind::Action | HandleKind::Input => true,
            HandleKind::Toggle | HandleKind::Selection => handle.uses.iter().any(|use_| use_.role == HandleRole::Click),
            HandleKind::Collection => {
                let mut cells = handle.uses.iter().filter_map(|use_| self.window?.collections.get(&use_.entry));
                cells.any(|cells| cells.action)
            }
            _ => false,
        }
    }

    fn declare_values(&self, w: &mut BloodWriter, id: &str, handle: &Handle) {
        let ty = format!("{}{}", self.ty, pascal(id));
        if !handle.values.is_empty() {
            w.blank();
            w.line("@derive(Copy, Eq)");
            let variants: Vec<String> = handle.values.iter().map(|value| pascal(value)).collect();
            w.line(format_args!("pub enum {ty} {{ {} }}", variants.join(", ")));
        }
        if handle.kind == HandleKind::Tint {
            let colors = handle.values.iter().zip(&handle.colors);
            let arms: Vec<String> =
                colors.map(|(value, hex)| format!(".{} => {}", pascal(value), color(hex))).collect();
            w.blank();
            w.line(format_args!("fn {ty}.color(t: {ty}) -> u32 {{ match t {{ {} }} }}", arms.join(", ")));
        }
        if !handle.only.is_empty() {
            let sprites: Vec<String> = handle.only.iter().map(|sprite| pascal(sprite)).collect();
            let arms: Vec<String> = sprites.iter().map(|sprite| format!(".{sprite} => .{sprite}")).collect();
            w.blank();
            w.line("@derive(Copy, Eq)");
            w.line(format_args!("pub enum {ty}Sprite {{ {} }}", sprites.join(", ")));
            w.blank();
            w.line(format_args!(
                "fn {ty}Sprite.glyph(s: {ty}Sprite) -> window.Sprite {{ let sprite: Sprite = match s {{ {} }}; sprite.glyph() }}",
                arms.join(", ")
            ));
        }
    }

    /// The enum of what players can do, and how the runtime's action names read as it.
    pub(super) fn declare_acts(&self, w: &mut BloodWriter, title: &str) {
        let ty = &self.ty;
        let acts: Vec<_> = self.handles.iter().filter(|(_, handle)| self.acts_on(handle)).collect();
        w.blank();
        w.doc(format_args!("What players can do in {title}."));
        w.line("@derive(Eq)");
        w.open(format_args!("pub enum {ty}Act {{"));
        for (id, handle) in &acts {
            let name = pascal(id);
            match handle.kind {
                HandleKind::Toggle => {
                    w.doc("What it was switched to.");
                    w.line(format_args!("{name}(bool)"));
                }
                HandleKind::Selection => w.line(format_args!("{name}({ty}{name})")),
                HandleKind::Collection => {
                    w.doc("The cell, from 0.");
                    w.line(format_args!("{name}(u32)"));
                }
                HandleKind::Input => {
                    w.doc("What the text field says now.");
                    w.line(format_args!("{name}(str)"));
                }
                _ => match handle.shape.len() {
                    0 => w.line(&name),
                    _ => w.line(format_args!("{name}(u32)")),
                },
            }
        }
        w.doc("The player closed the window.");
        w.line("Closed");
        w.close("}");
        w.blank();
        w.open(format_args!("fn {ty}Act.read(action: str, at: u32, text: str) -> Option<{ty}Act> {{"));
        w.open("match action {");
        for (id, handle) in &acts {
            let name = pascal(id);
            let act = match handle.kind {
                HandleKind::Toggle => format!(".{name}(at == 1)"),
                HandleKind::Selection => {
                    for value in &handle.values {
                        let action = string(&selecting(id, value));
                        w.line(format_args!("{action} => .Some(.{name}(.{})),", pascal(value)));
                    }
                    continue;
                }
                HandleKind::Input => format!(".{name}(text.clone())"),
                HandleKind::Collection => format!(".{name}(at)"),
                _ => match handle.shape.as_slice() {
                    [] => format!(".{name}"),
                    _ => format!(".{name}(at)"),
                },
            };
            w.line(format_args!("{} => .Some({act}),", string(id)));
        }
        w.line(format_args!("{} => .Some(.Closed),", string(CLOSED)));
        w.line("_ => .None,");
        w.close("}");
        w.close("}");
    }

    /// Whether switch `key` shows its case `value`.
    pub(super) fn condition(&self, key: &str, value: &str) -> Result<String> {
        let (id, handle, use_) = self.find(HandleRole::Switch, key)?;
        let all = format!("v.{id}");
        let one = element(&all, &use_.at);
        let shaped = !use_.at.is_empty();
        let known = |value: &str| {
            if handle.values.iter().any(|known| known == value) {
                Ok(format!(".{}", pascal(value)))
            } else {
                Err(Error::Validation(format!("{} `{id}` of `{}` has no value `{value}`", handle.kind.id(), self.ty)))
            }
        };
        Ok(match (handle.kind, &use_.value) {
            (HandleKind::Flag | HandleKind::Toggle, _) if shaped => format!("{one} == .Some({value})"),
            (HandleKind::Flag | HandleKind::Toggle, _) if value == "true" => one,
            (HandleKind::Flag | HandleKind::Toggle, _) => format!("!{one}"),
            (_, Some(is)) => {
                let is = known(is)?;
                match (value == "true", shaped) {
                    (true, false) => format!("{one} == {is}"),
                    (false, false) => format!("{one} != {is}"),
                    (true, true) => format!("{one} == .Some({is})"),
                    // An entry that is missing shows neither case.
                    (false, true) => format!("({one} ?? {is}) != {is}"),
                }
            }
            (_, None) if shaped => format!("{one} == .Some({})", known(value)?),
            (_, None) => format!("{one} == {}", known(value)?),
        })
    }

    /// The action a click on a region with action `entry` names, and the expression telling its `at`.
    pub(super) fn click(&self, entry: &str) -> Result<Option<(String, String)>> {
        let (id, handle, use_) = self.find(HandleRole::Click, entry)?;
        let at = match handle.kind {
            HandleKind::Builtin => return Ok(None),
            HandleKind::Toggle => format!("if v.{id} {{ 0 }} else {{ 1 }}"),
            HandleKind::Selection => {
                let value = use_.value.as_ref().filter(|value| handle.values.contains(value));
                let value = value
                    .ok_or_else(|| Error::Validation(format!("`{entry}` of `{}` sets no value of `{id}`", self.ty)))?;
                return Ok(Some((selecting(id, value), "0".into())));
            }
            _ => match (handle.shape.as_slice(), use_.at.as_slice()) {
                ([_, columns], [row, column]) => (row * columns + column).to_string(),
                (_, [at]) => at.to_string(),
                _ => "0".into(),
            },
        };
        Ok(Some((id.to_string(), at)))
    }
}

/// The action of a click that sets the selection `id`. It names the value, so that windows that are open during a reload
/// still mean it when the list of values changed.
fn selecting(id: &str, value: &str) -> String {
    format!("{id}:{value}")
}

/// `list` at an index, an `Option` unless there is none.
pub(super) fn element(list: &str, at: &[u32]) -> String {
    match at {
        [] => list.to_string(),
        [at] => format!("{list}.get_cloned({at})"),
        [row, column, ..] => format!("window.at({list}, {row}, {column})"),
    }
}

fn has_field(kind: HandleKind) -> bool {
    !matches!(kind, HandleKind::Action | HandleKind::Builtin)
}

fn variant(value: &str) -> Result<()> {
    if is_identifier(&pascal(value)) {
        Ok(())
    } else {
        Err(Error::Validation(format!("value `{value}` cannot name a case of a Blood enum")))
    }
}
