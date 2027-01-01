//! Dialogs end to end: cells, the glyphs taking their clicks, the header and the footer, and what a dialog cannot hold.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use window_core::codegen::{KotlinTarget, generate_blood, generate_kotlin};
use window_core::font::{GLYPH_BASE, GLYPH_END};
use window_core::manifest::{DialogCellEntry, DialogEntry, Manifest, SlotAreaEntry, WindowEntry};
use window_core::pipeline::{CompileInput, CompileOutput, OutputFile, compile_project_json};

fn dialog(children: Value) -> Value {
    json!({ "name": "market", "container": "dialog", "children": children })
}

fn compile(window: Value) -> Result<CompileOutput, String> {
    compile_with(window, &["minecraft/diamond", "example/gui/coin"])
}

/// Compiles `window` with a flat model for each of `items`, written as their namespace and path.
fn compile_with(window: Value, items: &[&str]) -> Result<CompileOutput, String> {
    let project = serde_json::to_vec(&json!({ "windows": [window] })).unwrap();
    let files = items.iter().flat_map(|item| {
        let (namespace, path) = item.split_once('/').unwrap();
        let id = format!("{namespace}:item/{path}");
        [
            ("items", path.to_string(), json!({ "model": { "type": "minecraft:model", "model": id } })),
            ("models", format!("item/{path}"), json!({ "parent": "minecraft:item/generated" })),
        ]
        .map(|(kind, path, json)| (format!("assets/{namespace}/{kind}/{path}.json"), json.to_string().into_bytes()))
    });
    compile_project_json(&project, &CompileInput::new(files.collect())).map_err(|error| error.to_string())
}

fn error(window: Value) -> String {
    compile(window).expect_err("the dialog is invalid")
}

fn market(output: &CompileOutput) -> (&WindowEntry, &DialogEntry) {
    let window = &output.manifest.windows["market"];
    (window, window.surface.dialog.as_ref().expect("a dialog has a dialog entry"))
}

fn action(id: &str) -> Value {
    json!({ "kind": "action", "id": id })
}

fn region(id: &str, x: i32, y: i32, width: u32, height: u32) -> Value {
    json!({
        "type": "flex", "x": x, "y": y, "style": { "width": width, "height": height },
        "children": [{ "type": "region", "on_click": action(id) }],
    })
}

fn at(x: i32, y: i32, child: Value) -> Value {
    json!({ "type": "flex", "x": x, "y": y, "children": [child] })
}

fn item(id: &str, size: u32) -> Value {
    json!({ "type": "item", "handle": { "kind": "items", "id": id }, "size": size, "models": ["diamond"] })
}

/// Every glyph of `text` with the left edge it draws at, in canvas pixels, and where the line ends.
fn walk(manifest: &Manifest, text: &str, start: i32, advances: &BTreeMap<char, i32>) -> (Vec<(char, i32)>, i32) {
    let mut cursor = start;
    let mut glyphs = Vec::new();
    for c in text.chars() {
        match manifest.spacers.get(&(c as u32)) {
            Some(advance) => cursor += advance,
            None => {
                assert!((GLYPH_BASE..GLYPH_END).contains(&(c as u32)), "{c:?} is a glyph");
                glyphs.push((c, cursor));
                cursor += advances[&c];
            }
        }
    }
    (glyphs, cursor)
}

/// The bitmap providers of the main font: each glyph's ascent and the size of its texture.
fn bitmaps(output: &CompileOutput) -> BTreeMap<char, (i64, u32, u32)> {
    let file = |path: &str| {
        let file = output.files.iter().find(|file| file.path == path).unwrap_or_else(|| panic!("{path} is emitted"));
        file.contents.as_bytes().to_vec()
    };
    let font: Value = serde_json::from_slice(&file("assets/window/font/ui.json")).unwrap();
    let providers = font["providers"].as_array().unwrap().iter().filter(|provider| provider["type"] == "bitmap");
    providers
        .map(|provider| {
            let glyph = provider["chars"][0].as_str().unwrap().chars().next().unwrap();
            let texture = provider["file"].as_str().unwrap().strip_prefix("window:").unwrap();
            let png = file(&format!("assets/window/textures/{texture}"));
            let png = window_core::compose::Texture::decode_png(&png).unwrap();
            (glyph, (provider["ascent"].as_i64().unwrap(), png.width, png.height))
        })
        .collect()
}

/// Where the client finds the glyphs of `cell` under the mouse, as `[x, y, width, height]` in canvas pixels.
fn hit_rects(output: &CompileOutput, cell: &DialogCellEntry) -> Vec<[i32; 4]> {
    let bitmaps = bitmaps(output);
    let advances = bitmaps.iter().map(|(glyph, (_, width, _))| (*glyph, *width as i32 + 1)).collect();
    let (x, y) = if cell.above { (-1, 4) } else { (2, 31) };
    let (_, start) = walk(&output.manifest, &cell.lead, x, &advances);
    let forward = |c: char| output.manifest.spacers.get(&(c as u32)).is_some_and(|advance| *advance > 0);
    assert!(!cell.hit.contains(forward), "the client finds spacers to the right under the mouse, as it does glyphs");
    let (glyphs, end) = walk(&output.manifest, &cell.hit, start, &advances);
    assert_eq!(end, x, "hit texts are net-zero");
    glyphs
        .into_iter()
        .map(|(glyph, left)| {
            let (ascent, width, height) = bitmaps[&glyph];
            [left, y + 7 - ascent as i32, width as i32, height as i32]
        })
        .collect()
}

#[test]
fn every_region_and_item_is_a_cell_whose_glyphs_cover_it() {
    let output = compile(dialog(json!([
        at(300, 100, item("prize", 32)),
        region("wide", 0, 40, 388, 20),
        region("tab", 4, 1, 40, 16),
        region("buy", 290, 90, 60, 60),
    ])))
    .unwrap();
    let (window, dialog) = market(&output);
    assert_eq!(window.surface.size, [388, 170]);
    let rects: Vec<_> =
        dialog.cells.iter().map(|cell| [cell.x, cell.y, cell.width as i32, cell.height as i32]).collect();
    assert_eq!(rects, [[4, 1, 40, 16], [0, 40, 388, 20], [290, 90, 60, 60], [300, 100, 32, 32]], "items come last");
    assert_eq!(hit_rects(&output, &dialog.cells[0]), [[4, 1, 40, 16]]);
    assert_eq!(hit_rects(&output, &dialog.cells[1]), [[0, 40, 256, 20], [256, 40, 132, 20]]);
    assert_eq!(hit_rects(&output, &dialog.cells[3]), [[300, 100, 32, 32]]);
    assert!(dialog.cells[0].above && !dialog.cells[1].above);

    assert_eq!(dialog.cells[3].models, ["minecraft:diamond"]);
    assert_eq!(dialog.cells[3].count.as_ref().unwrap().right, 331, "a count ends a pixel right of its item");
    assert_eq!(dialog.scene.as_deref(), Some("window:dialog/market"));

    let indexes = |slots: &[window_core::manifest::SlotRefEntry]| -> Vec<u32> {
        assert!(slots.iter().all(|slot| slot.area == SlotAreaEntry::Container));
        slots.iter().map(|slot| slot.index).collect()
    };
    assert_eq!(indexes(&window.items["prize"].slots), [3]);
    let buy = &window.regions["buy"];
    assert_eq!(indexes(&buy.slots), [2, 3], "a region takes the clicks on the items it covers");
    assert_eq!(indexes(buy.filled_slots()), [2]);
    assert!(buy.hitbox.is_some(), "a cell takes clicks by the item in it");
}

#[test]
fn lines_end_exactly_at_the_width_of_their_body() {
    let output = compile(dialog(json!([region("buy", 0, 40, 20, 20)]))).unwrap();
    let (_, dialog) = market(&output);
    let (top, main) = (&dialog.top, &dialog.main);
    for (body, lines) in [(top, 1), (main, 15)] {
        let (_, end) = walk(&output.manifest, body.end.trim_end_matches('\n'), 0, &BTreeMap::new());
        assert_eq!(end, body.width as i32 - 8, "the client pads a body's text by 4 px on each side");
        assert_eq!(body.end.split('\n').count(), lines);
    }
}

#[test]
fn a_collection_is_a_grid_of_cells_sized_like_slots() {
    let collection = json!({
        "type": "collection", "handle": { "kind": "collection", "id": "stock" },
        "columns": 2, "rows": 2, "size": 24, "gap": 4, "models": ["example:gui/coin", "minecraft:diamond"],
    });
    let output = compile(dialog(json!([at(10, 30, collection)]))).unwrap();
    let (window, dialog) = market(&output);
    let corners: Vec<_> = dialog.cells.iter().map(|cell| (cell.x, cell.y, cell.width)).collect();
    assert_eq!(corners, [(11, 31, 24), (41, 31, 24), (11, 61, 24), (41, 61, 24)]);
    assert_eq!(hit_rects(&output, &dialog.cells[1]), [[40, 30, 26, 26]], "a box is a pixel larger than its item");
    assert_eq!(window.collections["stock"].slots.len(), 4);
}

#[test]
fn a_footer_draws_from_its_own_origin() {
    let mut window = dialog(json!([{ "type": "label", "text": "Market", "x": 8, "y": 8 }]));
    window["footer"] = json!({
        "width": 150,
        "children": [{
            "type": "flex",
            "frame": { "art": "shape", "kind": "panel", "fill": "#202020" },
            "style": { "align": "center", "justify": "center" },
            "children": [{ "type": "label", "text": "Back", "color": "#ffffff" }],
        }],
    });
    let output = compile(window).unwrap();
    let (window, dialog) = market(&output);
    let footer = dialog.footer.as_ref().unwrap();
    assert_eq!((footer.width, footer.origin), (150, [194, 182]));
    let bitmaps = bitmaps(&output);
    let advances = bitmaps.iter().map(|(glyph, (_, width, _))| (*glyph, *width as i32 + 1)).collect();
    let (glyphs, end) = walk(&output.manifest, &footer.static_text, 194, &advances);
    assert_eq!((glyphs[0].1, end), (119, 194), "the art starts at the button and advances by nothing");
    assert_eq!(182 + 7 - bitmaps[&glyphs[0].0].0, 176, "the button starts 6 px below the canvas");

    assert_eq!(footer.layers.len(), 1, "the footer's label is its own");
    assert_eq!(window.layers.len(), 1, "the title does not draw it");
    let back = window.slots.values().find(|slot| slot.text.as_deref() == Some("Back")).unwrap();
    assert_eq!((back.y, back.font.as_str()), (182, "window:y0"));
}

#[test]
fn a_header_draws_above_the_canvas_and_the_title_always_spans_it() {
    let end = |dialog: &DialogEntry, output: &CompileOutput| {
        walk(&output.manifest, &dialog.header.end, 0, &BTreeMap::new()).1
    };
    let output = compile(dialog(json!([]))).unwrap();
    let (_, plain) = market(&output);
    assert_eq!((plain.header.static_text.as_str(), plain.header.layers.len()), ("", 0));
    assert_eq!(end(plain, &output), 358, "30 px are left for the client's gap and button");

    let mut window = dialog(json!([{ "type": "label", "text": "Market", "x": 8, "y": 8 }]));
    window["header"] = json!([{
        "type": "flex",
        "style": { "align": "center", "justify": "center" },
        "children": [{
            "type": "flex",
            "frame": { "art": "shape", "kind": "panel", "fill": "#202020" },
            "style": { "width": 100, "height": 21, "align": "center", "justify": "center" },
            "children": [{ "type": "slot", "handle": { "kind": "text", "id": "title" }, "width": 80 }],
        }],
    }]);
    let output = compile(window).unwrap();
    let (window, dialog) = market(&output);
    let header = &dialog.header;
    assert_eq!((header.origin, end(dialog, &output)), ([0, -20], 358));
    let bitmaps = bitmaps(&output);
    let advances = bitmaps.iter().map(|(glyph, (_, width, _))| (*glyph, *width as i32 + 1)).collect();
    let (glyphs, cursor) = walk(&output.manifest, &header.static_text, 0, &advances);
    assert_eq!((glyphs[0].1, cursor), (144, 0), "the art is centered on the canvas and advances by nothing");
    assert_eq!(header.layers.len(), 1, "the header's text is its own");
    assert_eq!(window.layers.len(), 1, "the first body does not draw it");
    let title = window.slots.values().find(|slot| slot.text.is_none()).unwrap();
    assert!(title.y >= -21 && title.y < 0, "{}", title.y);
}

#[test]
fn text_never_runs_past_its_slot() {
    let slot = json!({ "type": "slot", "handle": { "kind": "text", "id": "note" }, "x": 300, "y": 30, "width": 88 });
    let output = compile(dialog(json!([slot]))).unwrap();
    let (window, _) = market(&output);
    assert!(window.slots["note"].overflow.is_some(), "a longer line would wrap the page");

    let label = json!({ "type": "label", "text": "Far too long", "x": 380, "y": 30, "width": 8 });
    assert!(error(dialog(json!([label]))).contains("reserves 8px"));
}

#[test]
fn a_sprite_wider_than_its_image_stays_on_the_canvas() {
    let sprite =
        |width: u32| json!({ "art": "shape", "kind": "panel", "fill": "#ffffff", "width": width, "height": 16 });
    let shop = |x: i32, only: Value| {
        let handle = json!({ "kind": "sprite", "id": "icon", "only": only });
        let image = json!({ "type": "sprite_slot", "handle": handle, "x": x, "y": 30, "width": 16, "height": 16 });
        let sprites = json!({ "small": sprite(16), "wide": sprite(40) });
        let project = json!({ "sprites": sprites, "windows": [dialog(json!([image]))] });
        let input = CompileInput::new(BTreeMap::new());
        compile_project_json(&serde_json::to_vec(&project).unwrap(), &input).map_err(|error| error.to_string())
    };
    let message = shop(370, json!([])).unwrap_err();
    assert!(message.contains("sprite `wide` in `icon` would run past the right edge"), "{message}");
    shop(370, json!(["small"])).unwrap();
    shop(300, json!([])).unwrap();
}

#[test]
fn mistakes_say_what_to_do_instead() {
    let cases = [
        (region("tab", 0, 10, 40, 16), "takes no clicks in rows 17 to 26"),
        (region("tab", 380, 40, 40, 16), "outside the 388x170 canvas rect"),
        (json!({ "type": "section", "section": "container" }), "dialogs have no inventory slots. Use `<Box>` instead"),
        (
            json!({ "type": "item", "handle": { "kind": "items", "id": "prize" }, "slots": [1] }),
            "List the item `models` it can show",
        ),
        (json!({ "type": "item", "handle": { "kind": "items", "id": "prize" }, "size": 16 }), "lists no `models`"),
        (json!({ "type": "anvil_input", "handle": { "kind": "input", "id": "query" } }), "no anvil text field"),
    ];
    for (element, expected) in cases {
        let message = error(dialog(json!([element])));
        assert!(message.contains(expected), "{message}");
    }

    let message = error(dialog(json!([region("a", 0, 40, 40, 16), region("b", 30, 40, 40, 16)])));
    assert!(
        message.contains("`a` and region `b` overlap") || message.contains("`b` and region `a` overlap"),
        "{message}"
    );

    let mut window = dialog(json!([]));
    window["footer"] = json!({ "width": 150, "children": [region("back", 0, 0, 20, 20)] });
    assert!(error(window).contains("the footer is one button"));
    let mut window = dialog(json!([]));
    window["header"] = json!([region("logo", 0, 0, 20, 20)]);
    let message = error(window);
    assert!(message.contains("in the header of dialog `market`: the client takes no clicks there"), "{message}");
    let window = json!({ "name": "chest", "container": "generic_9x1", "header": [{ "type": "label", "text": "A" }] });
    assert!(error(window).contains("only dialogs have one"));

    let window = json!({ "name": "chest", "container": "generic_9x1", "children": [item("prize", 16)] });
    assert!(error(window).contains("`prize` sets `models`"));
}

#[test]
fn regions_of_exclusive_cases_may_overlap() {
    let case =
        |value: &str, id: &str| json!({ "type": "case", "value": value, "children": [region(id, 0, 40, 40, 16)] });
    let switch = json!({
        "type": "switch", "handle": { "kind": "flag", "id": "open" }, "children": [case("true", "a"), case("false", "b")],
    });
    let output = compile(dialog(json!([switch]))).unwrap();
    assert_eq!(market(&output).1.cells.len(), 2);
}

#[test]
fn the_scene_picks_every_cells_item_by_the_index_of_the_cell() {
    let window =
        || dialog(json!([region("buy", 0, 40, 40, 16), at(60, 40, item("a", 32)), at(100, 40, item("b", 16))]));
    let output = compile(window()).unwrap();
    let file = output.files.iter().find(|file| file.path == "assets/window/items/dialog/market.json").unwrap();
    let scene: Value = serde_json::from_slice(file.contents.as_bytes()).unwrap();
    assert_eq!(scene["oversized_in_gui"], true);
    let parts = scene["model"]["models"].as_array().unwrap();
    assert_eq!(parts[0]["model"], "window:dialog_scene", "the first part lights the scene");
    let indexes: Vec<_> = parts[1..].iter().map(|part| part["index"].as_u64().unwrap()).collect();
    assert_eq!(indexes, [1, 2]);
    assert_eq!(parts[1]["cases"][0]["when"], "minecraft:diamond");

    let error = compile_with(window(), &[]).unwrap_err();
    for part in ["dialog `market`", "`minecraft:diamond`", "`assets/minecraft/items/diamond.json`", "`clientAssets`"] {
        assert!(error.contains(part), "{error}");
    }
}

#[test]
fn a_link_takes_the_clicks_of_its_region_and_the_items_on_it() {
    let store = |i: u32| {
        json!({
            "type": "flex", "x": 60 * i, "y": 40, "style": { "width": 40, "height": 40 },
            "children": [{ "type": "region", "on_click": { "kind": "link", "id": "store", "shape": [2], "at": [i] } }],
        })
    };
    let output = compile(dialog(json!([store(0), store(1), at(4, 44, item("prize", 16))]))).unwrap();
    let (window, _) = market(&output);
    let region = &window.regions["store[0]"];
    assert_eq!((region.link.as_deref(), &region.action), (Some("store[0]"), &None));
    assert_eq!(region.slots.len(), 2, "an item on a region takes its clicks");
    assert!(region.hitbox.is_some(), "a cell takes clicks by the item in it");

    let text = |file: &OutputFile| String::from_utf8(file.contents.as_bytes().to_vec()).unwrap();
    let kotlin = generate_kotlin(&output.manifest, "demo", KotlinTarget::Agnostic).unwrap();
    let view = text(kotlin.iter().find(|file| file.path == "MarketView.kt").unwrap());
    assert!(view.contains("protected abstract fun store(index: Int): String?"), "{view}");
    assert!(view.contains("link(\"store[$index]\") { store(index) }"), "{view}");
    let blood = generate_blood(&output.manifest, "ui").unwrap();
    let blood = text(blood.iter().find(|file| file.path == "market.blood").unwrap());
    for line in ["pub store: Vec<Option<str>>", "\"store[1]\", v.store.get_cloned(1) ?? .None)"] {
        assert!(blood.contains(line), "`{line}` is missing from {blood}");
    }
    assert!(!blood.contains("    Store"), "a game is not told of the click: {blood}");
}

#[test]
fn only_dialogs_have_links() {
    let region = json!({ "type": "region", "on_click": { "kind": "link", "id": "store" }, "width": 20, "height": 20 });
    let chest = json!({ "name": "chest", "container": "generic_9x1", "children": [
        { "type": "flex", "x": 8, "y": 18, "children": [region] },
    ] });
    let message = error(chest);
    assert!(message.contains("region `store` opens a link, which only dialogs support"), "{message}");
}
