use std::collections::BTreeMap;

use crate::codegen::tests::{file_contents, handle, manifest, shop_window, status_hud, window};
use crate::ir::{HandleKind, HandleRole};
use crate::manifest::{Manifest, SwitchCaseEntry, SwitchEntry, WindowEntry};

use super::{generate_blood, markup};

fn shop(window: WindowEntry) -> Manifest {
    manifest(BTreeMap::from([("shop".into(), window)]), BTreeMap::new())
}

/// A shop with a value handle `name` that is one of `values`.
fn choice(name: &str, values: &[&str]) -> Manifest {
    let mut window = window("generic_9x3", [176, 166], [8, 6]);
    let cases = values.iter().map(|value| SwitchCaseEntry { value: value.to_string(), ..Default::default() }).collect();
    window.switches = BTreeMap::from([(name.into(), SwitchEntry { cases, ..Default::default() })]);
    let mut value = handle(HandleKind::Value, &[(HandleRole::Switch, name)]);
    value.values = values.iter().map(|value| value.to_string()).collect();
    window.handles = BTreeMap::from([(name.into(), value)]);
    shop(window)
}

fn error(manifest: &Manifest) -> String {
    generate_blood(manifest, "ui").unwrap_err().to_string()
}

#[test]
fn windows_become_a_struct_and_an_enum() {
    let mut manifest = shop(shop_window());
    manifest.huds = BTreeMap::from([("status".into(), status_hud())]);
    let files = generate_blood(&manifest, "game.ui").unwrap();
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["pack.blood", "shop.blood", "status_hud.blood"]);

    let shop = file_contents(&files, "shop.blood");
    for line in [
        "namespace game.ui",
        "    pub balance: mc.Text",
        "    pub egg_info: bloodyhell.Stack",
        "    pub entries: Vec<bloodyhell.Stack>",
        "    pub entries_selected: Option<u32> = .None",
        "    Buy",
        "    Entries(u32)",
        "    Closed",
    ] {
        assert!(shop.lines().any(|it| it == line), "`{line}` is missing from {shop}");
    }
    assert!(!shop.contains("label_0"), "{shop}");
    let hud = file_contents(&files, "status_hud.blood");
    assert!(hud.contains("pub struct StatusHud {\n    pub coins: mc.Text\n}"), "{hud}");
}

#[test]
fn values_become_enums() {
    let files = generate_blood(&choice("mode", &["buy", "sell_all"]), "ui").unwrap();
    let shop = file_contents(&files, "shop.blood");
    assert!(shop.contains("pub enum ShopMode { Buy, SellAll }"), "{shop}");
    assert!(shop.contains("    pub mode: ShopMode\n"), "{shop}");
}

#[test]
fn names_blood_cannot_have_are_rejected() {
    let reserved = error(&choice("match", &["a", "b"]));
    assert!(reserved.contains("`match`"), "{reserved}");
    let collision = error(&choice("mode", &["a_b", "a__b"]));
    assert!(collision.contains("both map to `AB`"), "{collision}");
    let windows = BTreeMap::from([("act".into(), shop_window())]);
    let window = error(&manifest(windows, BTreeMap::new()));
    assert!(window.contains("the generated pack both map to `Act`"), "{window}");
    for namespace in ["", "a..b", "my-ui", "ui.match"] {
        assert!(generate_blood(&shop(shop_window()), namespace).is_err(), "{namespace}");
    }
}

#[test]
fn tooltips_are_parsed_like_minimessage() {
    for (template, blood) in [
        ("", "mc.Text {}"),
        ("Cost: $5 \"é\"", r#"mc.Text { text: "Cost: $$5 \"\u{e9}\"" }"#),
        ("<gray>Search", r#"mc.Text { text: "Search", color: .Some(0xaaaaaa) }"#),
        ("<#FF8000><!i>Hot", r#"mc.Text { text: "Hot", color: .Some(0xff8000), italic: .Some(false) }"#),
        (
            "a<b>b</b>c",
            r#"mc.Text { extra: [mc.Text { text: "a" }, mc.Text { text: "b", bold: .Some(true) }, mc.Text { text: "c" }] }"#,
        ),
        ("1 < 2 <what> \\<red></red>", r#"mc.Text { text: "1 < 2 <what> <red></red>" }"#),
        (
            "<gray>of <white>10</gray> left",
            r#"mc.Text { extra: [mc.Text { text: "of ", color: .Some(0xaaaaaa) }, mc.Text { text: "10", color: .Some(0xffffff) }, mc.Text { text: " left" }] }"#,
        ),
        ("<RED>a</blue>b", r#"mc.Text { text: "a</blue>b", color: .Some(0xff5555) }"#),
        ("<lang:item.minecraft.apple>", r#"mc.Text { translate: "item.minecraft.apple" }"#),
    ] {
        assert_eq!(markup::text(template, false).unwrap(), blood, "{template}");
    }
    for template in ["<gradient:red:blue>x", "<click:run_command:/a>x", "<lang:a:b>"] {
        assert!(markup::text(template, false).is_err(), "{template}");
    }
    assert!(markup::text("<lang:item.minecraft.apple>", true).unwrap_err().contains("hover"));
}
