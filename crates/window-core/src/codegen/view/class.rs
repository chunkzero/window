use crate::codegen::KotlinTarget;
use crate::codegen::naming;
use crate::codegen::writer::KotlinWriter;

use super::handles::{self, HandleMember};

/// The runtime base a typed view extends: `WindowView`, `HudView`, or `FullscreenView`.
pub(super) struct ViewBase {
    /// Prefix of the runtime `View` and `Scope` classes.
    pub(super) prefix: &'static str,
    /// Noun used in the class documentation.
    pub(super) noun: &'static str,
    /// Generated object holding the typed definitions.
    pub(super) definitions: &'static str,
    /// The host the view takes.
    pub(super) host: ViewHost,
}

/// The host a typed view is constructed with.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ViewHost {
    /// None: the view only composes content.
    None,
    /// A `WindowHost`; the `View` and `Scope` classes take its item type argument.
    Window,
    /// A `FullscreenHost`.
    Fullscreen,
}

pub(super) fn render(
    package_name: &str,
    base: &ViewBase,
    target: KotlinTarget,
    name: &str,
    class_name: &str,
    handles: &[HandleMember],
) -> String {
    let prefix = base.prefix;
    let item = target.item_type();
    let type_args = if base.host == ViewHost::Window { format!("<{item}>") } else { String::new() };
    let (type_params, params, host) = match (base.host, player_host(base, target)) {
        (ViewHost::None, _) => ("", String::new(), String::new()),
        (_, Some(host)) => {
            let simple = host.rsplit('.').next().unwrap_or(host);
            ("", "(protected val player: Player)".to_string(), format!(", {simple}(player)"))
        }
        (ViewHost::Window, None) => ("<I : Any>", "(host: WindowHost<I>)".to_string(), ", host".to_string()),
        (ViewHost::Fullscreen, None) => ("", "(host: FullscreenHost)".to_string(), ", host".to_string()),
    };
    let definition = format!("{}.{}", base.definitions, naming::definition_member(name));

    let mut w = KotlinWriter::file(package_name, imports(base, target, handles));
    w.doc(format_args!("Typed view for the `{name}` {}. Implement the abstract members.", base.noun));
    let empty = handles.iter().all(|handle| handle.member.is_empty());
    let keyword = if empty { "open" } else { "abstract" };
    let fullscreen = base.host == ViewHost::Fullscreen;
    if fullscreen {
        w.line("@ExperimentalFullscreenApi");
    }
    w.open(format_args!(
        "public {keyword} class {class_name}{type_params}{params} : {prefix}View{type_args}({definition}{host}) {{"
    ));
    for handle in handles {
        handle.declare(&mut w, item);
    }
    if fullscreen {
        w.doc("Handle a scroll of the wheel, as the signed steps the hotbar selection moved.");
        w.line("protected open fun onScroll(steps: Int) {}");
        w.blank();
        w.doc("Handle a right click anywhere on the canvas.");
        w.line("protected open fun onRightClick(click: FullscreenClick) {}");
        w.blank();
    }
    if !fullscreen && handles.iter().all(|handle| handle.handle.uses.is_empty()) {
        w.line(format_args!("final override fun {prefix}Scope{type_args}.bind() {{}}"));
    } else {
        w.open(format_args!("final override fun {prefix}Scope{type_args}.bind() {{"));
        handles::bind(&mut w, handles);
        if fullscreen {
            w.line("scroll(::onScroll)");
            w.line("rightClick(::onRightClick)");
        }
        w.close("}");
    }
    handles::constants(&mut w, handles);
    w.close("}");
    w.finish()
}

/// The fully qualified host class the view builds from a `Player`, or `None` when the caller supplies the host.
fn player_host(base: &ViewBase, target: KotlinTarget) -> Option<&'static str> {
    match base.host {
        ViewHost::None => None,
        ViewHost::Window => target.player_host(),
        ViewHost::Fullscreen => target.fullscreen_host(),
    }
}

fn imports(base: &ViewBase, target: KotlinTarget, handles: &[HandleMember]) -> Vec<String> {
    let prefix = base.prefix;
    let host = player_host(base, target);
    let mut imports: Vec<String> = [
        (base.host == ViewHost::Window && host.is_none(), "com.chunkzero.window.host.WindowHost"),
        (base.host == ViewHost::Fullscreen && host.is_none(), "com.chunkzero.window.host.FullscreenHost"),
        (base.host == ViewHost::Fullscreen, naming::EXPERIMENTAL_FULLSCREEN),
        (base.host == ViewHost::Fullscreen, "com.chunkzero.window.FullscreenClick"),
        (host.is_some(), "net.minestom.server.entity.Player"),
        (host.is_some() && base.host == ViewHost::Window, "net.minestom.server.item.ItemStack"),
    ]
    .into_iter()
    .filter_map(|(used, import)| used.then_some(import.to_string()))
    .chain([format!("com.chunkzero.window.{prefix}Scope"), format!("com.chunkzero.window.{prefix}View")])
    .chain(host.map(str::to_string))
    .chain(HandleMember::imports(handles).into_iter().map(str::to_string))
    .collect();
    imports.sort();
    imports.dedup();
    imports
}
