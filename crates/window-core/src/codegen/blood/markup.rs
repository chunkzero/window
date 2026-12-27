//! Tooltips are written in MiniMessage, which the JVM runtime parses. For Blood, it becomes `mc.Text` here.

use super::string;

/// The look of text, and the tags that made it so, outermost first.
#[derive(Clone, Default, PartialEq)]
struct Style {
    color: Option<u32>,
    decorations: [Option<bool>; 5],
}

const DECORATIONS: [(&str, &[&str]); 5] = [
    ("bold", &["bold", "b"]),
    ("italic", &["italic", "em", "i"]),
    ("underlined", &["underlined", "u"]),
    ("strikethrough", &["strikethrough", "st"]),
    ("obfuscated", &["obfuscated", "obf"]),
];

const COLORS: [(&str, u32); 18] = [
    ("black", 0x000000),
    ("dark_blue", 0x0000aa),
    ("dark_green", 0x00aa00),
    ("dark_aqua", 0x00aaaa),
    ("dark_red", 0xaa0000),
    ("dark_purple", 0xaa00aa),
    ("gold", 0xffaa00),
    ("gray", 0xaaaaaa),
    ("grey", 0xaaaaaa),
    ("dark_gray", 0x555555),
    ("dark_grey", 0x555555),
    ("blue", 0x5555ff),
    ("green", 0x55ff55),
    ("aqua", 0x55ffff),
    ("red", 0xff5555),
    ("light_purple", 0xff55ff),
    ("yellow", 0xffff55),
    ("white", 0xffffff),
];

/// Tags that MiniMessage knows and Blood generation does not.
const UNSUPPORTED: &[&str] = &[
    "click",
    "hover",
    "key",
    "insert",
    "insertion",
    "rainbow",
    "gradient",
    "transition",
    "font",
    "selector",
    "sel",
    "score",
    "nbt",
    "data",
    "pride",
    "shadow",
    "!shadow",
    "sprite",
    "head",
    "lang_or",
    "tr_or",
    "translate_or",
];

/// The Blood expression for `template`. With `measured`, the server has to know how wide the text is, so the client
/// cannot translate it. An error ends a sentence that names the tooltip.
pub(super) fn text(template: &str, measured: bool) -> Result<String, String> {
    let mut parts: Vec<(Style, Content)> = Vec::new();
    let mut open: Vec<(String, Style)> = Vec::new();
    let mut literal = String::new();
    let mut rest = template;
    while let Some(c) = rest.chars().next() {
        if let Some(escaped) = rest.strip_prefix('\\').filter(|next| next.starts_with(['<', '\\'])) {
            literal.push_str(&escaped[..1]);
            rest = &escaped[1..];
            continue;
        }
        let tag = rest.strip_prefix('<').and_then(|tag| tag.split_once('>'));
        let style = open.last().map(|(_, style)| style.clone()).unwrap_or_default();
        let Some((effect, after)) = tag.and_then(|(tag, after)| Some((read(tag, &style)?, after))) else {
            literal.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        };
        let effect = effect?;
        if let Effect::Close(name) = &effect
            && !open.iter().any(|(known, _)| known == name)
        {
            // Nothing to close, so it is text.
            literal.push('<');
            rest = &rest[1..];
            continue;
        }
        if !literal.is_empty() && !matches!(effect, Effect::Newline) {
            parts.push((style.clone(), Content::Literal(std::mem::take(&mut literal))));
        }
        match effect {
            Effect::Open(name, style) => open.push((name, style)),
            Effect::Close(name) => while open.pop().is_some_and(|(known, _)| known != name) {},
            Effect::Reset => open.clear(),
            Effect::Newline => literal.push('\n'),
            Effect::Translate(_) if measured => {
                return Err("uses `<lang>` in a region with a hover, whose tooltip the server has to measure".into());
            }
            Effect::Translate(key) => parts.push((style, Content::Translate(key))),
        }
        rest = after;
    }
    if !literal.is_empty() {
        parts.push((open.pop().map(|(_, style)| style).unwrap_or_default(), Content::Literal(literal)));
    }
    let parts: Vec<String> = parts.iter().map(|(style, content)| expression(style, content)).collect();
    Ok(match parts.as_slice() {
        [] => "mc.Text {}".into(),
        [one] => one.clone(),
        _ => format!("mc.Text {{ extra: [{}] }}", parts.join(", ")),
    })
}

enum Content {
    Literal(String),
    Translate(String),
}

enum Effect {
    Open(String, Style),
    Close(String),
    Reset,
    Newline,
    Translate(String),
}

/// What `tag` does inside `style`, or none if it is not a tag.
fn read(tag: &str, style: &Style) -> Option<Result<Effect, String>> {
    if let Some(name) = tag.strip_prefix('/') {
        return Some(Ok(Effect::Close(canonical(name)?)));
    }
    let (name, args) = tag.split_once(':').map_or((tag, None), |(name, args)| (name, Some(args)));
    let mut style = style.clone();
    Some(Ok(match name {
        "reset" => Effect::Reset,
        "newline" | "br" => Effect::Newline,
        "lang" | "tr" | "translate" => match args.map(unquoted) {
            Some(key) if !key.is_empty() && !key.contains([':', '\'', '"']) => Effect::Translate(key.into()),
            _ => return Some(Err(format!("uses `<{tag}>`, but Blood generation takes only `<lang:key>`"))),
        },
        name if UNSUPPORTED.contains(&name) => {
            return Some(Err(format!("uses `<{name}>`, which Blood generation does not support")));
        }
        name => {
            let canonical = canonical(tag)?;
            if canonical == COLOR {
                style.color = Some(color_of(if is_color_tag(name) { args? } else { name })?);
            } else {
                let (on, name) = canonical.strip_prefix('!').map_or((true, canonical.as_str()), |name| (false, name));
                let on = on && args != Some("false");
                let at = DECORATIONS.iter().position(|(known, _)| *known == name)?;
                style.decorations[at] = Some(on);
            }
            Effect::Open(canonical, style)
        }
    }))
}

const COLOR: &str = "color";

fn is_color_tag(name: &str) -> bool {
    matches!(name, "color" | "colour" | "c")
}

/// The name a style tag is closed by, whichever way it is written.
fn canonical(tag: &str) -> Option<String> {
    let name = tag.split(':').next().unwrap_or(tag);
    if is_color_tag(name) || color_of(name).is_some() {
        // `<red>` is closed by `</red>`, and `<color:red>` by `</color>`.
        return Some(COLOR.into());
    }
    let (not, name) = name.strip_prefix('!').map_or(("", name), |name| ("!", name));
    DECORATIONS.iter().find(|(_, names)| names.contains(&name)).map(|(name, _)| format!("{not}{name}"))
}

fn color_of(name: &str) -> Option<u32> {
    match name.strip_prefix('#') {
        Some(hex) if hex.len() == 6 => u32::from_str_radix(hex, 16).ok(),
        Some(_) => None,
        None => COLORS.iter().find(|(known, _)| *known == name).map(|(_, color)| *color),
    }
}

fn unquoted(arg: &str) -> &str {
    let quoted = |quote| arg.strip_prefix(quote).and_then(|arg: &str| arg.strip_suffix(quote));
    quoted('\'').or_else(|| quoted('"')).unwrap_or(arg)
}

fn expression(style: &Style, content: &Content) -> String {
    let mut fields = vec![match content {
        Content::Literal(text) => format!("text: {}", string(text)),
        Content::Translate(key) => format!("translate: {}", string(key)),
    }];
    if let Some(color) = style.color {
        fields.push(format!("color: .Some({color:#08x})"));
    }
    for ((name, _), on) in DECORATIONS.iter().zip(style.decorations) {
        if let Some(on) = on {
            fields.push(format!("{name}: .Some({on})"));
        }
    }
    format!("mc.Text {{ {} }}", fields.join(", "))
}
