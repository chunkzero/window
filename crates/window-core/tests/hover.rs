//! Hovers: which regions draw an outline or art, what the pack gains for them, and the vanilla slot highlight override.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use window_core::codegen::{KotlinTarget, generate_kotlin};
use window_core::compose::Texture;
use window_core::font::spacers_for;
use window_core::pipeline::{CompileInput, CompileOutput, compile_project_json};

fn compile(children: Value, options: Value, pack_format: u32) -> window_core::Result<CompileOutput> {
    let window = json!({ "name": "shop", "container": "generic_9x3", "children": children });
    let project = json!({ "windows": [window], "options": options, "target": { "pack_format": pack_format } });
    let white = Texture { width: 4, height: 4, rgba: vec![0xff; 64] }.encode_png().unwrap();
    let files = BTreeMap::from([("white.png".to_string(), white)]);
    compile_project_json(project.to_string().as_bytes(), &CompileInput::new(files))
}

fn live(id: &str) -> Value {
    json!({ "kind": "tooltip", "id": id })
}

/// A 16x16 region over the container slot in column `column` of the first row, with `fields` added.
fn region(column: i32, fields: Value) -> Value {
    let mut region = json!({ "type": "region", "width": 16, "height": 16 });
    region.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    json!({ "type": "flex", "x": 8 + column * 18, "y": 18, "children": [region] })
}

fn click(id: &str) -> Value {
    json!({ "kind": "action", "id": id })
}

fn paths(output: &CompileOutput) -> Vec<&str> {
    output.files.iter().map(|file| file.path.as_str()).collect()
}

#[test]
fn clickable_regions_are_outlined_unless_they_opt_out() {
    let children = json!([
        region(0, json!({ "on_click": click("buy"), "tooltip": "Buy" })),
        region(1, json!({ "on_click": click("sell") })),
        region(2, json!({ "on_click": click("quiet"), "hover": false })),
        region(3, json!({ "tooltip": "Info" })),
        region(4, json!({ "tooltip": "More", "hover": true })),
        json!({ "type": "flex", "x": 8, "y": 36, "children": [
            { "type": "region", "on_click": click("wide"), "width": 34, "height": 16 }
        ] }),
    ]);
    let output = compile(children, json!({ "core_shaders": { "hover": true } }), 88).unwrap();
    window_core::validation::validate_compile_output(&output).assert_valid();
    let regions = &output.manifest.windows["shop"].regions;

    let buy = regions["buy"].hover.as_ref().expect("a clickable region is outlined");
    let glyph = buy.text.chars().next().unwrap();
    assert_eq!(buy.text, format!("{glyph}{}", spacers_for(-17)));
    assert!(regions["buy"].hitbox.as_ref().unwrap().tooltip.is_some());

    // Without a tooltip or item model the region has no hitbox entry; its hover entry alone makes the runtime fill it.
    let sell = regions["sell"].hover.as_ref().expect("a tooltip-less clickable region is outlined");
    assert_ne!(sell.text, buy.text, "a glyph holds its place, so the same outline elsewhere is another glyph");
    assert_eq!(regions["sell"].hitbox, None);

    assert_eq!(regions["quiet"].hover, None);
    let hover_only: Vec<bool> = regions
        .iter()
        .filter(|(_, region)| region.action.is_none())
        .map(|(_, region)| region.hover.is_some())
        .collect();
    assert_eq!(hover_only, [false, true], "a region without a click is outlined only when it asks");
    assert_ne!(regions["wide"].hover.as_ref().unwrap().text, buy.text);

    let files = paths(&output);
    let hover_files: Vec<&str> = files.iter().copied().filter(|path| path.contains("hover")).collect();
    assert_eq!(
        hover_files,
        [
            "assets/window/font/hover/box.json",
            "assets/window/font/hover/default.json",
            // generic_9x3 is 176x168, so the region at (8, 18) starts 80 px left of and 66 px above the GUI center.
            "assets/window/textures/font/hover/16x16/-62_-66.png",
            "assets/window/textures/font/hover/16x16/-80_-66.png",
            "assets/window/textures/font/hover/16x16/-8_-66.png",
            "assets/window/textures/font/hover/34x16/-80_-48.png",
            "assets/window/textures/font/hover/box_first.png",
            "assets/window/textures/font/hover/box_last.png",
            "assets/window/textures/font/hover/box_middle.png",
            "assets/window/textures/font/hover/box_single.png",
            "assets/window/textures/gui/sprites/tooltip/hover_background.png",
            "assets/window/textures/gui/sprites/tooltip/hover_frame.png",
        ]
    );
    let shaders: Vec<&str> = files.iter().copied().filter(|path| path.contains("/shaders/")).collect();
    assert_eq!(shaders, ["assets/minecraft/shaders/core/text.fsh", "assets/minecraft/shaders/core/text.vsh"]);
    let font = output.files.iter().find(|file| file.path == "assets/window/font/ui.json").unwrap();
    let font = String::from_utf8(font.contents.as_bytes().to_vec()).unwrap();
    assert!(font.contains(r#""file":"window:font/hover/16x16/-80_-66.png","height":18,"type":"bitmap""#), "{font}");

    let kotlin = generate_kotlin(&output.manifest, "demo", KotlinTarget::Agnostic).unwrap();
    let entries = kotlin.iter().find(|file| file.path == "WindowEntries.kt").unwrap();
    let entries = String::from_utf8(entries.contents.as_bytes().to_vec()).unwrap();
    assert!(entries.contains("import com.chunkzero.window.manifest.HoverEntry\n"));
    assert_eq!(entries.matches("hover = HoverEntry(").count(), 4);
}

#[test]
fn hover_needs_its_core_shader_option_and_a_supported_pack_format() {
    let hover = |value: bool| json!([region(0, json!({ "on_click": click("buy"), "hover": value }))]);
    for value in [true, false] {
        let err = compile(hover(value), json!({}), 88).unwrap_err().to_string();
        assert!(
            err.contains("window `shop`: region `buy` sets `hover`, but `coreShaders.hover` is off"),
            "hover={value}: {err}"
        );
    }

    let plain = json!([region(0, json!({ "on_click": click("buy") }))]);
    let off = compile(plain.clone(), json!({}), 88).unwrap();
    assert_eq!(off.manifest.windows["shop"].regions["buy"].hover, None);
    assert!(!paths(&off).iter().any(|path| path.contains("hover") || path.contains("/shaders/")));

    let err = compile(plain, json!({ "core_shaders": { "hover": true } }), 84).unwrap_err().to_string();
    assert!(err.contains("`coreShaders.hover` needs pack_format 85 through 88 or 104"), "{err}");

    let narrow = json!([{ "type": "flex", "x": 8, "y": 18, "children": [
        { "type": "region", "on_click": click("thin"), "width": 3, "height": 16 }
    ] }]);
    let thin = compile(narrow, json!({ "core_shaders": { "hover": true } }), 88).unwrap();
    let text = &thin.manifest.windows["shop"].regions["thin"].hover.as_ref().unwrap().text;
    assert!(text.ends_with(&spacers_for(-7)), "an outline narrower than the glyph's data rows is padded to 6 px");
}

/// A flat `fill` shape, `size` px square when it has a size of its own.
fn shape(fill: &str, size: Option<u32>) -> Value {
    let mut shape =
        json!({ "art": "shape", "kind": "panel", "fill": fill, "border_width": 0, "radius": 0, "inset_depth": 0 });
    if let Some(size) = size {
        shape.as_object_mut().unwrap().extend([("width".into(), json!(size)), ("height".into(), json!(size))]);
    }
    shape
}

#[test]
fn hover_art_stretches_over_its_region_unless_it_is_centered() {
    let children = json!([
        region(0, json!({ "on_click": click("frame"), "hover": shape("#ff0000", None) })),
        region(1, json!({ "on_click": click("sized"), "hover": shape("#ff0000", Some(19)) })),
        region(2, json!({ "on_click": click("texture"), "hover": { "art": "texture", "texture": "white.png" } })),
        region(
            3,
            json!({ "on_click": click("center"), "hover": { "art": shape("#00ff00", Some(19)), "fit": "center" } })
        ),
        region(5, json!({ "on_click": click("plain") })),
    ]);
    let output = compile(children, json!({ "core_shaders": { "hover": true } }), 88).unwrap();
    window_core::validation::validate_compile_output(&output).assert_valid();
    let regions = &output.manifest.windows["shop"].regions;
    let hover = |name: &str| regions[name].hover.as_ref().unwrap();

    let glyph = hover("center").text.chars().next().unwrap();
    assert_eq!(hover("center").text, format!("{glyph}{}", spacers_for(-20)));

    let glyphs: Vec<&str> = paths(&output)
        .into_iter()
        .filter(|path| path.contains("/textures/font/hover/") && !path.contains("/box_"))
        .collect();
    let glyph = |kind: &str, end: &str| {
        let start = format!("assets/window/textures/font/hover/{kind}");
        let found = glyphs.iter().find(|path| path.starts_with(&start) && path.ends_with(end));
        *found.unwrap_or_else(|| panic!("no {kind} glyph at {end}: {glyphs:?}"))
    };
    assert_eq!(glyphs.len(), 5);
    glyph("16x16", "/10_-66.png");
    // Stretched art covers its region, whatever size of its own it has.
    let frame = glyph("frame/art/", "/16x16/-80_-66.png");
    glyph("frame/art/", "/16x16/-62_-66.png");
    glyph("frame/art/", "/16x16/-44_-66.png");
    // The 19x19 art is centered on its 16x16 region, the odd pixel toward the top-left.
    glyph("image/art/", "/19x19/-28_-68.png");

    let file = output.files.iter().find(|file| file.path == frame).unwrap();
    let texture = Texture::decode_png(file.contents.as_bytes()).unwrap();
    assert_eq!((texture.width, texture.height), (16, 18), "the art sits between two data rows");
    let pixel = |x: usize, y: usize| &texture.rgba[(y * 16 + x) * 4..][..4];
    assert_eq!(pixel(0, 1), [0xff, 0, 0, 0xff]);
    assert_eq!(pixel(15, 16), [0xff, 0, 0, 0xff]);
    assert_eq!(pixel(1, 0), [15, 15, 0xa9, 0xff], "a data row holds the art's size minus one");
    assert_eq!(pixel(8, 17)[3], 0);
}

#[test]
fn hover_tint_is_baked_into_the_glyph_and_told_apart_by_color() {
    let white = json!({ "art": "texture", "texture": "white.png" });
    let tinted = |name: &str, column: i32, tint: &str| {
        region(column, json!({ "on_click": click(name), "hover": { "art": white, "tint": tint } }))
    };
    let children = json!([
        region(0, json!({ "on_click": click("white"), "hover": white })),
        tinted("gold", 1, "#ffcc00"),
        tinted("red", 3, "#ff0000"),
    ]);
    let output = compile(children, json!({ "core_shaders": { "hover": true } }), 88).unwrap();
    let regions = &output.manifest.windows["shop"].regions;
    let glyph = |name: &str| regions[name].hover.as_ref().unwrap().text.clone();
    assert_ne!(glyph("gold"), glyph("red"));
    assert_ne!(glyph("gold"), glyph("white"));

    let gold = output.files.iter().find(|file| file.path.contains("/ffcc00/16x16/")).expect("a gold glyph");
    let texture = Texture::decode_png(gold.contents.as_bytes()).unwrap();
    assert_eq!(texture.rgba[16 * 4..][..4], [0xff, 0xcc, 0, 0xff], "the art's white is multiplied by the tint");
}

#[test]
fn invalid_hovers_fail_naming_what_is_wrong() {
    let options = || json!({ "core_shaders": { "hover": true } });
    let err = |hover: Value| {
        let children = json!([region(0, json!({ "on_click": click("bad"), "hover": hover }))]);
        compile(children, options(), 88).unwrap_err().to_string()
    };

    let large = err(json!({ "art": shape("#ff0000", Some(260)), "fit": "center" }));
    assert!(large.contains("the hover art of region `bad` is 260x260 px, and may be at most 256x254 px"), "{large}");
    let unsized_art = err(json!({ "art": shape("#ff0000", None), "fit": "center" }));
    assert!(
        unsized_art.contains("region `bad` `hover`: `fit: \"center\"` draws the art at its own size"),
        "{unsized_art}"
    );
    let handle = err(json!({ "art": shape("#ff0000", None), "tint": { "id": "tone", "kind": "tint" } }));
    assert!(handle.contains("a `tint(...)` handle is not supported on a hover"), "{handle}");
    let fit = err(json!({ "art": shape("#ff0000", None), "fit": "cover" }));
    assert!(fit.contains("`hover` has unknown `fit` `cover`"), "{fit}");
    let color = err(json!("#ffffff"));
    assert!(
        color.contains("`hover` must be a boolean, an art value, `{ art, fit, tint }`, or a list of elements"),
        "{color}"
    );
}

#[test]
fn slot_highlight_is_blanked_or_replaced_by_a_catalog_sprite() {
    let back = "assets/minecraft/textures/gui/sprites/container/slot_highlight_back.png";
    let front = "assets/minecraft/textures/gui/sprites/container/slot_highlight_front.png";
    let pixels = |output: &CompileOutput, path: &str| {
        let file = output.files.iter().find(|file| file.path == path).unwrap_or_else(|| panic!("no file {path}"));
        Texture::decode_png(file.contents.as_bytes()).unwrap()
    };
    let project = |highlight: Value, pack_format: u32| {
        let ring = json!({ "art": "shape", "kind": "panel", "fill": "#ff0000", "border_width": 0, "radius": 0,
            "inset_depth": 0, "width": 24, "height": 24 });
        let project = json!({
            "sprites": { "ring": ring },
            "options": { "vanilla": { "slotHighlight": highlight } },
            "target": { "pack_format": pack_format },
        });
        compile_project_json(project.to_string().as_bytes(), &CompileInput::new(BTreeMap::new()))
    };

    let blank = project(json!(false), 88).unwrap();
    for path in [back, front] {
        let texture = pixels(&blank, path);
        assert_eq!((texture.width, texture.height), (24, 24));
        assert!(texture.rgba.iter().all(|&channel| channel == 0));
    }

    let sprite = project(json!("ring"), 88).unwrap();
    assert!(pixels(&sprite, back).rgba.iter().all(|&channel| channel == 0));
    assert_eq!(pixels(&sprite, front).rgba[..4], [0xff, 0, 0, 0xff]);

    assert!(!paths(&project(json!(true), 88).unwrap()).iter().any(|path| path.contains("slot_highlight")));
    let err = project(json!(false), 34).unwrap_err().to_string();
    assert!(err.contains("`vanilla.slotHighlight` replaces GUI sprites that need pack format 42"), "{err}");
}

/// The elements of a hover with a label, dynamic text, a bar, and a switch over a flat frame.
fn live_content() -> Value {
    json!([{ "type": "flex", "frame": shape("#101010", None), "children": [
        { "type": "label", "text": "Café 金", "color": "#ffffff" },
        { "type": "slot", "handle": { "kind": "text", "id": "stock" }, "width": 30, "font": "small_caps" },
        { "type": "bar", "handle": { "kind": "fraction", "id": "progress" }, "width": 20, "height": 4,
          "fill": shape("#00ff00", None) },
        { "type": "switch", "handle": { "kind": "flag", "id": "owned" }, "children": [
            { "type": "case", "value": "false" },
            { "type": "case", "value": "true", "children": [{ "type": "sprite", "art": shape("#ff0000", Some(4)) }] },
        ] },
    ] }])
}

#[test]
fn hover_elements_are_drawn_by_their_region_and_not_by_the_window() {
    let children = json!([
        { "type": "label", "text": "Shop", "x": 8, "y": 6 },
        region(0, json!({ "on_click": click("buy"), "tooltip": "Buy", "hover": live_content() })),
    ]);
    let output = compile(children, json!({ "core_shaders": { "hover": true } }), 88).unwrap();
    window_core::validation::validate_compile_output(&output).assert_valid();
    let window = &output.manifest.windows["shop"];
    let hover = window.regions["buy"].hover.as_ref().unwrap();
    assert_eq!(window.layers.len(), 1, "the window draws only its own label: {:?}", window.layers);
    let drawn = serde_json::to_value(&hover.layers).unwrap();
    assert_eq!(
        drawn,
        json!([
            { "kind": "slot", "name": "label_1" },
            { "kind": "slot", "name": "stock" },
            { "kind": "art", "name": "art/0" },
            { "kind": "switch", "name": "owned" },
        ])
    );
    assert!(hover.text.ends_with(&spacers_for(-17)), "the frame under the elements is one 16 px glyph");

    // Hover text has its own fonts, whose glyphs the runtime places one by one.
    assert_eq!(window.slots["label_1"].font, "window:hover/default");
    assert_eq!(window.slots["label_1"].width, 6 + 6 + 5 + 6 + 4 + 8, "every character of a hover label is measured");
    assert_eq!(window.slots["stock"].font, "window:hover/text/small_caps");
    let fonts = output.manifest.hover_fonts.as_ref().unwrap();
    assert!(fonts.fonts.contains_key("window:hover/text/small_caps"));
    assert!(!paths(&output).iter().any(|path| path.contains("font/small_caps/y")), "no shifted font is emitted");
    assert!(paths(&output).contains(&"assets/window/textures/font/text/small_caps.png"));

    // Bars and switch cases are glyphs that hold their place, so a bar is one glyph and has no clips.
    let bar = window.art["art/0"].bar.as_ref().unwrap();
    assert_eq!((bar.width, bar.levels.len()), (20, 0));
    assert!(window.art["art/0"].static_text.ends_with(&spacers_for(-21)));
    assert!(window.switches["owned"].cases[1].static_text.ends_with(&spacers_for(-7)));

    let kotlin = generate_kotlin(&output.manifest, "demo", KotlinTarget::Agnostic).unwrap();
    let file = |name: &str| {
        let file = kotlin.iter().find(|file| file.path == name).unwrap();
        String::from_utf8(file.contents.as_bytes().to_vec()).unwrap()
    };
    assert!(file("WindowEntries.kt").contains("LayerEntry(LayerKind.SLOT, \"stock\")"));
    assert!(file("WindowPackData.kt").contains("hoverFonts = WindowFonts.hover"));
}

#[test]
fn hover_elements_may_only_draw() {
    let error = |hover: Value| {
        let children = json!([region(0, json!({ "on_click": click("buy"), "hover": hover }))]);
        compile(children, json!({ "core_shaders": { "hover": true } }), 88).unwrap_err().to_string()
    };
    let nested = error(json!([{ "type": "flex", "children": [{ "type": "region", "on_click": click("inner") }] }]));
    assert!(nested.contains("region `buy` `hover`: region `inner` cannot be inside a hover"), "{nested}");
    let sprite =
        json!({ "type": "sprite_slot", "handle": { "kind": "sprite", "id": "icon" }, "width": 8, "height": 8 });
    let sprite = error(json!([sprite]));
    assert!(sprite.contains("show one of several images with a switch"), "{sprite}");
    let far = error(json!([{ "type": "label", "text": "Far", "x": 0, "y": 400 }]));
    assert!(far.contains("too far from the middle of the window"), "{far}");
}

#[test]
fn hover_elements_do_not_count_as_title_changes_of_an_anvil_window() {
    let compile = |children: Value| {
        let window = json!({ "name": "rename", "container": "anvil", "children": children });
        let options = json!({ "core_shaders": { "hover": true } });
        let project = json!({ "windows": [window], "options": options, "target": { "pack_format": 88 } });
        compile_project_json(project.to_string().as_bytes(), &CompileInput::new(BTreeMap::new()))
    };
    let input = json!({ "type": "anvil_input", "handle": { "kind": "input", "id": "query" } });
    let result = json!({ "type": "flex", "x": 134, "y": 47, "children": [
        { "type": "region", "width": 16, "height": 16, "on_click": click("done"), "hover": live_content() }
    ] });
    let output = compile(json!([input, result])).unwrap();
    assert_eq!(output.manifest.windows["rename"].regions["done"].hover.as_ref().unwrap().layers.len(), 4);

    let ready = json!({ "type": "switch", "handle": { "kind": "flag", "id": "ready" }, "children": [
        { "type": "case", "value": "false" },
        { "type": "case", "value": "true", "children": [result] },
    ] });
    compile(json!([input, ready])).unwrap();

    let err = compile(json!([input, live_content()[0]])).unwrap_err().to_string();
    assert!(err.contains("`stock` changes the title of an anvil input window"), "{err}");
}

#[test]
fn a_dialog_and_a_container_draw_the_same_hover_at_the_same_place_with_their_own_glyphs() {
    // Both regions start 10 px right of and 48 px above the middle of their window.
    let window = |name: &str, container: &str, x: i32, y: i32| {
        let region = json!({ "type": "region", "on_click": click("buy"), "width": 16, "height": 16 });
        let children = json!([{ "type": "flex", "x": x, "y": y, "children": [region] }]);
        json!({ "name": name, "container": container, "children": children })
    };
    let compile = |windows: Value| {
        let options = json!({ "core_shaders": { "hover": true } });
        let project = json!({ "windows": windows, "options": options, "target": { "pack_format": 104 } });
        compile_project_json(project.to_string().as_bytes(), &CompileInput::new(BTreeMap::new())).unwrap()
    };
    // generic_9x3 is 176x168.
    let chest = window("chest", "generic_9x3", 98, 36);
    let output = compile(json!([chest, window("market", "dialog", 204, 37)]));
    let text = |name: &str| output.manifest.windows[name].regions["buy"].hover.as_ref().unwrap().text.clone();
    assert_ne!(text("chest"), text("market"));
    let files = paths(&output);
    assert!(files.contains(&"assets/window/textures/font/hover/16x16/10_-48.png"), "{files:?}");
    assert!(files.contains(&"assets/window/textures/font/hover/16x16/dialog_10_-48.png"), "{files:?}");
    assert!(files.contains(&"assets/minecraft/shaders/core/gui.fsh"));
    assert!(
        !paths(&compile(json!([window("chest", "generic_9x3", 98, 36)]))).iter().any(|path| path.contains("core/gui"))
    );
}

/// A shop whose region has a tooltip, in a pack with `files`.
fn with_tooltip_sprites(files: BTreeMap<String, Vec<u8>>) -> window_core::Result<CompileOutput> {
    let children = json!([region(0, json!({ "on_click": click("buy"), "tooltip": "Buy" }))]);
    let project = json!({
        "windows": [{ "name": "shop", "container": "generic_9x3", "children": children }],
        "options": { "core_shaders": { "hover": true } },
        "target": { "pack_format": 88 },
    });
    compile_project_json(project.to_string().as_bytes(), &CompileInput::new(files))
}

const SPRITES: &str = "assets/minecraft/textures/gui/sprites/tooltip";

/// A 40x40 sprite, clear for 5 px and then in rings: 5 px of `ring`, and `middle` inside.
fn framed(ring: [u8; 4], middle: [u8; 4]) -> Vec<u8> {
    let color = |x: usize, y: usize| match x.min(y).min(39 - x).min(39 - y) {
        0..5 => [0; 4],
        5..10 => ring,
        _ => middle,
    };
    let rgba = (0..40).flat_map(|y| (0..40).flat_map(move |x| color(x, y))).collect();
    Texture { width: 40, height: 40, rgba }.encode_png().unwrap()
}

fn pixel(texture: &Texture, x: u32, y: u32) -> [u8; 4] {
    let at = (y * texture.width + x) as usize * 4;
    texture.rgba[at..at + 4].try_into().unwrap()
}

#[test]
fn the_tooltip_box_looks_like_the_packs_own_sprites() {
    const RING: [u8; 4] = [200, 100, 0, 255];
    const MIDDLE: [u8; 4] = [10, 20, 30, 255];
    let scaling = br#"{ "gui": { "scaling": { "type": "nine_slice", "width": 40, "height": 40, "border": 10 } } }"#;
    let files = BTreeMap::from([
        (format!("{SPRITES}/background.png"), framed([0; 4], MIDDLE)),
        (format!("{SPRITES}/background.png.mcmeta"), scaling.to_vec()),
        (format!("{SPRITES}/frame.png"), framed(RING, [0; 4])),
        (format!("{SPRITES}/frame.png.mcmeta"), scaling.to_vec()),
    ]);
    let output = with_tooltip_sprites(files).unwrap();
    window_core::validation::validate_compile_output(&output).assert_valid();
    let fonts = output.manifest.hover_fonts.as_ref().unwrap();
    assert_eq!((fonts.box_edges, fonts.box_tinted), ([12, 12], false));

    let sheet = |line: &str| {
        let path = format!("assets/window/textures/font/hover/box_{line}.png");
        let file = output.files.iter().find(|file| file.path == path).unwrap();
        Texture::decode_png(file.contents.as_bytes()).unwrap()
    };
    // Each sheet has the background above the frame, and the left edge, the right edge and a middle 64 px apart.
    let (left, right, middle) = (0, 64, 128);
    let single = sheet("single");
    let frame = single.height / 2;
    assert_eq!(pixel(&single, left + 4, frame + 16), [0; 4]);
    assert_eq!(pixel(&single, left + 5, frame + 16), RING);
    assert_eq!(pixel(&single, left + 10, frame + 16), [0; 4]);
    assert_eq!(pixel(&single, left + 10, 16), MIDDLE);
    assert_eq!(pixel(&single, right + 6, frame + 16), RING);
    assert_eq!(pixel(&single, right + 7, frame + 16), [0; 4]);
    assert_eq!(
        [4, 5, 9, 10, 21, 22, 26, 27].map(|y| pixel(&single, middle, frame + y)[3]),
        [0, 255, 255, 0, 0, 255, 255, 0]
    );

    let edges = |line: &str| {
        let sheet = sheet(line);
        let frame = sheet.height / 2;
        (0..frame).filter(|y| pixel(&sheet, middle, frame + y)[3] > 0).collect::<Vec<_>>()
    };
    assert_eq!(edges("first"), [5, 6, 7, 8, 9]);
    assert!(edges("middle").is_empty());
    assert_eq!(edges("last"), [10, 11, 12, 13, 14]);

    // Vanilla's box is 4 px around the text, without its corner pixels, and its frame 1 px inside.
    let vanilla = with_tooltip_sprites(BTreeMap::new()).unwrap();
    let fonts = vanilla.manifest.hover_fonts.as_ref().unwrap();
    assert!(fonts.box_tinted);
    assert_eq!(['\u{e000}', '\u{e001}', '\u{e01b}', '\u{e01c}'].map(|edge| fonts.box_advances[&edge]), [13, 5, 13, 4]);
}

#[test]
fn tooltip_sprites_whose_borders_leave_no_middle_are_rejected() {
    let scaling = br#"{ "gui": { "scaling": { "type": "nine_slice", "width": 40, "height": 40, "border": 20 } } }"#;
    let files = BTreeMap::from([
        (format!("{SPRITES}/frame.png"), framed([1; 4], [0; 4])),
        (format!("{SPRITES}/frame.png.mcmeta"), scaling.to_vec()),
    ]);
    let err = with_tooltip_sprites(files).unwrap_err().to_string();
    assert!(err.contains("frame.png.mcmeta`: the nine-slice borders leave no middle"), "{err}");
}

#[test]
fn live_tooltips_are_bound_by_name_and_shared_by_regions() {
    let children = json!([
        region(0, json!({ "on_click": click("buy"), "tooltip": live("offer") })),
        region(1, json!({ "tooltip": live("offer") })),
    ]);
    let output = compile(children, json!({}), 88).unwrap();
    let hitboxes: Vec<_> =
        output.manifest.windows["shop"].regions.values().map(|region| region.hitbox.as_ref().unwrap()).collect();
    assert_eq!(hitboxes.len(), 2);
    for hitbox in hitboxes {
        assert_eq!((hitbox.live_tooltip.as_deref(), &hitbox.tooltip), (Some("offer"), &None));
    }
    let kotlin = generate_kotlin(&output.manifest, "demo", KotlinTarget::Agnostic).unwrap();
    let view = kotlin.iter().find(|file| file.path == "ShopView.kt").unwrap();
    let view = String::from_utf8(view.contents.as_bytes().to_vec()).unwrap();
    assert!(view.contains("protected abstract fun offer(): Tooltip?"), "{view}");
    assert_eq!(view.matches("tooltip(\"offer\") { offer() }").count(), 1, "{view}");
}
