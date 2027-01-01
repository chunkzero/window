use serde_json::{Value, json};

use super::*;

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

fn solid(rgba: [u8; 4]) -> Vec<u8> {
    Texture { width: 4, height: 4, rgba: rgba.repeat(16) }.encode_png().unwrap()
}

/// Renders one preview of a `generic_9x1` window `shop` with `children` and returns its pixels.
fn preview(children: Value, state: Value) -> Result<Texture> {
    let project = json!({ "windows": [{ "name": "shop", "container": "generic_9x1", "children": children }] });
    let request = json!({ "name": "shot", "target": { "kind": "window", "name": "shop" }, "state": state });
    render_one(project, request)
}

/// Renders one preview request of `project` and returns its pixels.
fn render_one(project: Value, request: Value) -> Result<Texture> {
    render_with(project, request, Vec::new(), BTreeMap::new())
}

/// Like [`render_one`], with `extra` textures beside the solid 4x4 ones and the Minecraft `client` files.
fn render_with(
    project: Value,
    request: Value,
    extra: Vec<(&str, Texture)>,
    client: BTreeMap<String, Vec<u8>>,
) -> Result<Texture> {
    let project = crate::authoring::project_from_json(project.to_string().as_bytes())?;
    let files = [("red.png", RED), ("green.png", GREEN), ("blue.png", BLUE)];
    let mut files: Vec<(String, Vec<u8>)> =
        files.into_iter().map(|(path, rgba)| (path.to_string(), solid(rgba))).collect();
    files.extend(extra.into_iter().map(|(path, texture)| (path.to_string(), texture.encode_png().unwrap())));
    let input = CompileInput::new(files.into_iter().collect());
    let files = render(&project, &input, &client, &requests_from_json(json!([request]).to_string().as_bytes())?)?;
    Texture::decode_png(files[0].contents.as_bytes())
}

/// The columns holding a pixel of `rgba`, as `(leftmost, rightmost)`.
fn columns(texture: &Texture, rgba: [u8; 4]) -> Option<(u32, u32)> {
    let holds = |x: &u32| (0..texture.height).any(|y| texture.get(*x, y) == rgba);
    Some(((0..texture.width).find(holds)?, (0..texture.width).rev().find(holds)?))
}

fn image(texture: &str) -> Value {
    json!({ "type": "sprite", "art": { "art": "texture", "texture": texture } })
}

#[test]
fn a_preview_draws_the_active_case_of_each_switch() {
    let mode = json!({ "kind": "selection", "id": "mode", "values": ["buy", "sell"], "initial": "buy" });
    let lit = json!({ "type": "switch", "handle": { "kind": "flag", "id": "lit" }, "children": [
        { "type": "case", "value": "true", "children": [image("green.png")] },
        { "type": "case", "value": "false", "children": [] }
    ] });
    let children = json!([{ "type": "switch", "handle": mode, "x": 10, "y": 20, "children": [
        { "type": "case", "value": "buy", "children": [image("red.png")] },
        { "type": "case", "value": "sell", "children": [image("blue.png"), lit] }
    ] }]);
    let shows = |state: Value| {
        let shot = preview(children.clone(), state).unwrap();
        [RED, GREEN, BLUE].map(|rgba| columns(&shot, rgba).is_some())
    };

    assert_eq!(shows(json!([])), [true, false, false], "a selection starts at its initial value");
    assert_eq!(
        shows(json!([{ "handle": "lit", "value": true }])),
        [true, false, false],
        "a hidden case hides its switches"
    );
    assert_eq!(shows(json!([{ "handle": "mode", "value": "sell" }])), [false, false, true]);
    let both = json!([{ "handle": "mode", "value": "sell" }, { "handle": "lit", "value": true }]);
    assert_eq!(shows(both), [false, true, true]);
}

#[test]
fn text_is_aligned_and_ellipsized_in_its_slot_like_the_runtime() {
    let slot = |overflow: Option<&str>| {
        json!([{ "type": "slot", "handle": { "kind": "text", "id": "title" }, "x": 20, "y": 30, "width": 40,
                 "align": "right", "color": "#ff0000", "shadow": false, "overflow": overflow }])
    };
    let ink = |overflow, text: &str| {
        let shot = preview(slot(overflow), json!([{ "handle": "title", "value": text }])).unwrap();
        columns(&shot, RED).unwrap()
    };

    // "Hi" advances 6 + 2 pixels, the last of them a gap, so its 7 pixels of ink end at the slot's right edge.
    let (left, right) = ink(None, "Hi");
    assert!(left >= 53 && right == 59, "{left}..{right}");
    let (left, right) = ink(None, "Overflowing words");
    assert!(left < 20 && right <= 59, "unfitted text keeps its alignment and spills: {left}..{right}");
    let (left, right) = ink(Some("ellipsis"), "Overflowing words");
    assert!(left >= 20 && right == 59, "ellipsized text stays in the slot: {left}..{right}");
}

#[test]
fn state_for_an_unknown_handle_or_of_the_wrong_kind_names_the_preview_and_handle() {
    let children = json!([
        { "type": "slot", "handle": { "kind": "text", "id": "title" }, "x": 8, "y": 30, "width": 40 },
        { "type": "switch", "handle": { "kind": "value", "id": "mode", "values": ["buy", "sell"] }, "x": 8, "y": 40,
          "children": [{ "type": "case", "value": "buy", "children": [] }, { "type": "case", "value": "sell", "children": [] }] }
    ]);
    let error = |state: Value| preview(children.clone(), state).unwrap_err().to_string();

    assert_eq!(
        error(json!([{ "handle": "titel", "value": "Shop" }])),
        "preview `shot`: window `shop` has no handle `titel`; its handles: mode, title"
    );
    assert_eq!(
        error(json!([{ "handle": "title", "value": true }])),
        "preview `shot`: handle `title` is a text and takes a string; got true"
    );
    assert_eq!(
        error(json!([{ "handle": "mode", "value": "rent" }])),
        "preview `shot`: handle `mode` is a value and takes one of buy, sell; got \"rent\""
    );
    assert_eq!(
        error(json!([{ "handle": "title", "at": [1], "value": "Shop" }])),
        "preview `shot`: `title[1]` does not name a member of handle `title`, which is not indexed"
    );
}

#[test]
fn an_image_over_the_pixel_limit_fails_before_it_is_allocated() {
    let project = json!({ "huds": [{ "name": "huge", "width": 65536, "height": 65536, "children": [] }] });
    let request = json!({ "name": "big", "target": { "kind": "hud", "name": "huge" }, "scale": 16 });
    let error = render_one(project, request).unwrap_err().to_string();

    assert_eq!(error, "preview `big`: its 65536x65536 image at scale 16 exceeds the limit of 16777216 pixels");
}

#[test]
fn sprite_state_takes_the_authored_camel_case_name() {
    let lamp = json!({ "art": "texture", "texture": "green.png" });
    let handle = json!({ "kind": "sprite", "id": "lamp", "only": ["lampOn"] });
    let project = json!({
        "sprites": { "lampOn": lamp },
        "windows": [{ "name": "shop", "container": "generic_9x1", "children": [
            { "type": "sprite_slot", "handle": handle, "x": 10, "y": 10, "width": 4, "height": 4 },
        ] }],
    });
    let request = json!({
        "name": "shot", "target": { "kind": "window", "name": "shop" }, "state": [{ "handle": "lamp", "value": "lampOn" }],
    });

    assert_eq!(columns(&render_one(project, request).unwrap(), GREEN), Some((10, 13)));
}

#[test]
fn a_runtime_sprite_keeps_its_aspect_ratio_at_the_authored_height() {
    let wide = json!({ "art": "texture", "texture": "red.png", "width": 8, "height": 4 });
    let handle = json!({ "kind": "sprite", "id": "icon" });
    let project = json!({
        "sprites": { "icon": wide },
        "windows": [{ "name": "shop", "container": "generic_9x1", "children": [
            { "type": "sprite_slot", "handle": handle, "x": 10, "y": 10, "width": 20, "height": 4 },
        ] }],
    });
    let request = json!({
        "name": "shot", "target": { "kind": "window", "name": "shop" }, "state": [{ "handle": "icon", "value": "icon" }],
    });

    assert_eq!(columns(&render_one(project, request).unwrap(), RED), Some((10, 13)));
}

#[test]
fn legacy_codes_are_consumed_with_bold_and_color_drawn() {
    let slot = json!([{ "type": "slot", "handle": { "kind": "text", "id": "title" }, "x": 20, "y": 30, "width": 60,
                        "color": "#ff0000", "shadow": false }]);
    let shot = |text: &str| preview(slot.clone(), json!([{ "handle": "title", "value": text }])).unwrap();
    let plain = shot("Hi");

    for consumed in ["§kHi", "§oHi", "§zHi", "Hi§", "§rHi"] {
        assert_eq!(shot(consumed).rgba, plain.rgba, "{consumed:?} draws as plain text");
    }
    let bold = shot("§lHi");
    assert_ne!(bold.rgba, plain.rgba);
    assert_eq!(columns(&bold, RED), columns(&shot("§LHi"), RED));
    assert_eq!(columns(&shot("§l§rHi"), RED), columns(&plain, RED), "`§r` restores the slot's style");
    let blue = shot("§9Hi");
    assert!(columns(&blue, RED).is_none() && columns(&blue, [0x55, 0x55, 0xff, 255]).is_some());
    assert!(columns(&shot("§9§rHi"), RED).is_some(), "`§r` restores the slot's color");
}

/// A `width` x `height` texture whose columns `opaque` are red and the rest transparent.
fn striped(width: u32, height: u32, opaque: std::ops::Range<u32>) -> Texture {
    let mut texture = Texture::transparent(width, height);
    for y in 0..height {
        for x in opaque.clone() {
            let i = ((y * width + x) * 4) as usize;
            texture.rgba[i..i + 4].copy_from_slice(&RED);
        }
    }
    texture
}

/// Previews `generic_9x1` window `shop` holding a sprite slot at (`x`, 10) of `slot` size, showing sprite `icon`.
fn runtime_sprite(art: Value, texture: Texture, x: u32, slot: (u32, u32)) -> Result<Texture> {
    let handle = json!({ "kind": "sprite", "id": "icon" });
    let project = json!({
        "sprites": { "icon": art },
        "windows": [{ "name": "shop", "container": "generic_9x1", "children": [
            { "type": "sprite_slot", "handle": handle, "x": x, "y": 10, "width": slot.0, "height": slot.1 },
        ] }],
    });
    let request = json!({
        "name": "shot", "target": { "kind": "window", "name": "shop" }, "state": [{ "handle": "icon", "value": "icon" }],
    });
    render_with(project, request, vec![("icon.png", texture)], BTreeMap::new())
}

#[test]
fn a_runtime_sprite_wider_than_its_slot_grows_the_canvas() {
    let art = json!({ "art": "texture", "texture": "icon.png", "width": 32, "height": 4 });
    let shot = runtime_sprite(art, striped(32, 4, 0..32), 160, (16, 4)).unwrap();

    assert_eq!(shot.width, 192);
    assert_eq!(columns(&shot, RED), Some((160, 191)));
}

#[test]
fn a_padded_runtime_sprite_paints_the_columns_its_metrics_report() {
    let art = json!({ "art": "texture", "texture": "icon.png", "width": 5, "height": 5 });
    let shot = runtime_sprite(art, striped(9, 9, 1..8), 10, (20, 5)).unwrap();

    // `x_offset` 1 and `glyph_width` 3, with the ink starting at the slot's left edge.
    assert_eq!(columns(&shot, RED), Some((10, 12)));
}

#[test]
fn a_runtime_sprite_resampled_past_the_pixel_limit_fails_without_allocating() {
    let art = json!({ "art": "texture", "texture": "icon.png", "width": 131072, "height": 512 });
    let error = runtime_sprite(art, striped(256, 1, 0..256), 10, (16, 16)).unwrap_err().to_string();

    assert!(error.starts_with("preview `shot`: its 1310"), "{error}");
    assert!(error.contains("exceeds the limit"), "{error}");
}

#[test]
fn generated_runtime_sprites_past_the_pixel_limit_fail_before_they_are_rendered() {
    let art = json!({ "art": "shape", "kind": "panel", "width": 8192, "height": 4096 });
    let error = runtime_sprite(art, striped(1, 1, 0..1), 10, (16, 16)).unwrap_err().to_string();

    assert_eq!(error, "preview `shot`: its generated sprites exceed the limit of 16777216 pixels at sprite `icon`");
}

#[test]
fn a_sprite_at_an_extreme_position_fails_instead_of_overflowing() {
    let children = json!([{ "type": "sprite", "x": i32::MIN, "y": 0, "art": { "art": "texture", "texture": "red.png", "width": 1, "height": 1 } }]);
    let error = preview(children, json!([])).unwrap_err().to_string();

    assert!(error.starts_with("preview `shot`: its ") && error.contains("exceeds the limit"), "{error}");
}

#[test]
fn a_preview_of_an_unknown_target_names_the_preview_and_target() {
    let project = json!({ "windows": [{ "name": "shop", "container": "generic_9x1", "children": [] }] });
    let request = json!({ "name": "shot", "target": { "kind": "window", "name": "bank" } });

    assert_eq!(render_one(project, request).unwrap_err().to_string(), "preview `shot`: there is no window `bank`");
}

#[test]
fn a_full_screen_preview_draws_the_canvas_over_its_backdrop() {
    let red = json!({ "type": "sprite", "art": { "art": "texture", "texture": "red.png" }, "x": 100, "y": 50 });
    let project = json!({ "fullscreens": [{ "name": "menu", "backdrop": "#102030", "children": [red] }] });
    let request = json!({ "name": "shot", "target": { "kind": "fullscreen", "name": "menu" } });
    let texture = render_one(project, request).unwrap();

    assert_eq!((texture.width, texture.height), (480, 270));
    assert_eq!(texture.get(0, 0), [0x10, 0x20, 0x30, 0xff]);
    assert_eq!(texture.get(100, 50), RED);
    assert_eq!(texture.get(104, 50), [0x10, 0x20, 0x30, 0xff]);
}

#[test]
fn long_text_ellipsizes_to_the_longest_fitting_prefix() {
    let slot = json!([{ "type": "slot", "handle": { "kind": "text", "id": "title" }, "x": 20, "y": 30, "width": 40,
                        "color": "#ff0000", "shadow": false, "overflow": "ellipsis" }]);
    let shot = |text: &str| preview(slot.clone(), json!([{ "handle": "title", "value": text }])).unwrap();
    let short = shot("Overflowing");

    assert_eq!(shot(&"Overflowing".repeat(2000)).rgba, short.rgba);
}

const TONE: [&str; 2] = ["#ff0000", "#0000ff"];

fn tone() -> Value {
    json!({ "kind": "tint", "id": "tone", "values": ["hot", "cold"], "colors": TONE })
}

/// A white 8x4 image at (`x`, 10) with `tint`.
fn white(x: u32, tint: Value) -> Value {
    json!({ "type": "sprite", "art": { "art": "texture", "texture": "white.png" }, "tint": tint, "x": x, "y": 10 })
}

fn preview_white(children: Value, state: Value) -> Result<Texture> {
    let project = json!({ "windows": [{ "name": "shop", "container": "generic_9x1", "children": children }] });
    let request = json!({ "name": "shot", "target": { "kind": "window", "name": "shop" }, "state": state });
    let white = Texture { width: 8, height: 4, rgba: [255; 128].to_vec() };
    render_with(project, request, vec![("white.png", white)], BTreeMap::new())
}

#[test]
fn tinted_art_and_text_take_the_previewed_palette_entry_and_default_to_the_first() {
    let children = json!([
        white(10, tone()),
        white(20, json!("#00ff00")),
        { "type": "label", "text": "Hi", "x": 40, "y": 10, "color": tone(), "shadow": false },
    ]);
    let shot = |state: Value| preview_white(children.clone(), state).unwrap();

    let first = shot(json!([]));
    assert_eq!(first.get(10, 10), RED);
    assert_eq!(first.get(20, 10), GREEN, "a fixed tint is baked into the art");
    assert!(columns(&first, RED).unwrap().1 >= 40, "tinted text takes the palette color");
    assert_eq!(shot(json!([{ "handle": "tone", "value": "hot" }])).rgba, first.rgba);

    let cold = shot(json!([{ "handle": "tone", "value": "cold" }]));
    assert_eq!(cold.get(10, 10), BLUE);
    assert_eq!(cold.get(20, 10), GREEN);
    assert_eq!(columns(&cold, RED), None);
    assert!(columns(&cold, BLUE).unwrap().1 >= 40);
}

#[test]
fn an_unknown_palette_entry_names_the_preview_the_tint_and_its_entries() {
    let error = preview_white(json!([white(10, tone())]), json!([{ "handle": "tone", "value": "warm" }]));

    assert_eq!(
        error.unwrap_err().to_string(),
        "preview `shot`: handle `tone` is a tint and takes one of hot, cold; got \"warm\""
    );
}

#[test]
fn untinted_art_over_tinted_art_draws_above_it_unmultiplied() {
    let green = json!({ "art": "texture", "texture": "green.png" });
    let children = json!([
        white(10, tone()),
        { "type": "sprite", "art": green, "x": 12, "y": 10 },
        white(14, tone()),
    ]);
    let shot = preview_white(children, json!([{ "handle": "tone", "value": "cold" }])).unwrap();

    assert_eq!(columns(&shot, GREEN), Some((12, 13)), "the later tinted art covers the untinted art over the first");
    assert_eq!(columns(&shot, BLUE), Some((10, 21)));
}

/// A 4x4 untinted `texture` sprite at (`x`, 10).
fn box_at(texture: &str, x: u32) -> Value {
    json!({ "type": "sprite", "art": { "art": "texture", "texture": texture }, "x": x, "y": 10 })
}

#[test]
fn untinted_art_authored_after_text_draws_above_it() {
    let children = json!([
        white(10, tone()),
        box_at("red.png", 12),
        { "type": "label", "text": "HHHH", "x": 10, "y": 10, "color": "#00ff00", "shadow": false },
        box_at("blue.png", 12),
    ]);
    let shot = preview_white(children, json!([])).unwrap();

    for (x, y) in (12..16).flat_map(|x| (10..14).map(move |y| (x, y))) {
        assert_eq!(shot.get(x, y), BLUE, "({x}, {y})");
    }
}

#[test]
fn untinted_art_after_a_switch_draws_above_the_tinted_art_inside_its_case() {
    let lit = json!({ "type": "switch", "handle": { "kind": "flag", "id": "lit" }, "children": [
        { "type": "case", "value": "true", "children": [white(10, tone())] },
        { "type": "case", "value": "false", "children": [] }
    ] });
    let children = json!([lit, box_at("blue.png", 10)]);
    let shot = preview_white(children, json!([{ "handle": "lit", "value": true }])).unwrap();

    assert_eq!(shot.get(10, 10), BLUE);
}

#[test]
fn tinted_art_outside_the_surface_grows_the_canvas_within_the_pixel_limit() {
    let shot = preview_white(json!([white(200, tone())]), json!([])).unwrap();
    assert_eq!(shot.width, 208);
    assert_eq!(columns(&shot, RED), Some((200, 207)));

    let far = json!({ "type": "sprite", "art": { "art": "texture", "texture": "white.png" }, "tint": tone(),
                      "x": i32::MIN, "y": 0 });
    let error = preview_white(json!([far]), json!([])).unwrap_err().to_string();
    assert!(error.starts_with("preview `shot`: its ") && error.contains("exceeds the limit"), "{error}");
}

#[test]
fn a_bar_draws_the_previewed_fraction_of_its_fill_and_defaults_to_full() {
    let bar = json!({ "type": "bar", "handle": { "kind": "fraction", "id": "hp" }, "tint": tone(), "x": 10, "y": 10,
        "width": 100, "height": 4,
        "fill": { "art": "texture", "texture": "white.png" }, "track": { "art": "texture", "texture": "green.png" } });
    let shot = |state: Value| preview_white(json!([bar.clone()]), state);

    assert_eq!(columns(&shot(json!([])).unwrap(), RED), Some((10, 109)));
    let partial = shot(json!([{ "handle": "hp", "value": 0.42 }, { "handle": "tone", "value": "cold" }])).unwrap();
    assert_eq!(columns(&partial, BLUE), Some((10, 51)));
    assert_eq!(columns(&partial, GREEN), Some((52, 109)), "the track shows past the fill");
    assert_eq!(columns(&shot(json!([{ "handle": "hp", "value": 0 }])).unwrap(), RED), None);
    assert_eq!(
        shot(json!([{ "handle": "hp", "value": 1.5 }])).unwrap_err().to_string(),
        "preview `shot`: handle `hp` is a fraction and takes a number from 0 to 1; got 1.5"
    );
}

#[test]
fn default_font_text_draws_the_clients_glyphs_and_falls_back_without_one() {
    // `Ж` and `i` are 8x12 cells around a blank one for the space, solid in their left 7 and 1 columns, whose top is 3
    // pixels above the line. The runtime has no width for `Ж` and measures it as 6 pixels, but the client moves on by
    // 8, then by the 4 the space provider gives the space.
    let row = (0..24).flat_map(|x| if x < 7 || x == 16 { [255; 4] } else { [0; 4] }).collect::<Vec<u8>>();
    let sheet = Texture { width: 24, height: 12, rgba: row.repeat(12) };
    let reference = json!({ "providers": [
        { "type": "space", "advances": { " ": 4 } },
        { "type": "bitmap", "file": "minecraft:font/missing.png", "ascent": 7, "chars": ["i"], "filter": { "uniform": true } },
        { "type": "reference", "id": "minecraft:include/default", "filter": { "uniform": false } }
    ] });
    let bitmap = json!({ "providers": [
        { "type": "bitmap", "file": "minecraft:font/sheet.png", "height": 12, "ascent": 10, "chars": ["Ж i"] }
    ] });
    let client = BTreeMap::from([
        ("assets/minecraft/font/default.json".to_string(), reference.to_string().into_bytes()),
        ("assets/minecraft/font/include/default.json".to_string(), bitmap.to_string().into_bytes()),
        ("assets/minecraft/textures/font/sheet.png".to_string(), sheet.encode_png().unwrap()),
    ]);
    let shot = |text: &str, client: &BTreeMap<String, Vec<u8>>| {
        let project = json!({ "windows": [{ "name": "shop", "container": "generic_9x1", "children": [
            { "type": "slot", "handle": { "kind": "text", "id": "title" }, "x": 20, "y": 30, "width": 40,
              "color": "#ff0000", "shadow": false }
        ] }] });
        let request = json!({ "name": "shot", "target": { "kind": "window", "name": "shop" },
                              "state": [{ "handle": "title", "value": text }] });
        render_with(project, request, Vec::new(), client.clone())
    };

    let drawn = shot("Ж i", &client).unwrap();
    let red: Vec<(u32, u32)> = (0..drawn.height)
        .flat_map(|y| (0..drawn.width).map(move |x| (x, y)))
        .filter(|(x, y)| drawn.get(*x, *y) == RED)
        .collect();
    let expected: Vec<(u32, u32)> = (27..39).flat_map(|y| (20..27).chain([32]).map(move |x| (x, y))).collect();
    assert_eq!(red, expected);

    let none = BTreeMap::new();
    assert_eq!(shot("x", &client).unwrap().rgba, shot("x", &none).unwrap().rgba, "an unmapped character");

    let mut incomplete = client.clone();
    incomplete.remove("assets/minecraft/textures/font/sheet.png");
    let error = shot("Жi", &incomplete).unwrap_err().to_string();
    assert!(error.contains("have no `assets/minecraft/textures/font/sheet.png`"), "{error}");
}

/// Client files by path, from JSON for `.json` paths and a texture otherwise.
fn client_files(json: &[(&str, Value)], textures: &[(&str, Texture)]) -> BTreeMap<String, Vec<u8>> {
    let json = json.iter().map(|(path, value)| (format!("assets/{path}.json"), value.to_string().into_bytes()));
    let textures = textures.iter().map(|(path, texture)| (format!("assets/{path}.png"), texture.encode_png().unwrap()));
    let font = json!({ "providers": [] }).to_string().into_bytes();
    json.chain(textures).chain([("assets/minecraft/font/default.json".to_string(), font)]).collect()
}

fn square(size: u32, rgba: impl Fn(u32, u32) -> [u8; 4]) -> Texture {
    let pixels = (0..size * size).flat_map(|i| rgba(i % size, i / size)).collect();
    Texture { width: size, height: size, rgba: pixels }
}

/// Renders a `generic_9x1` window whose first slot, at (8, 18), holds `item`, at `scale`.
fn preview_item(item: &str, scale: u32, client: BTreeMap<String, Vec<u8>>) -> Result<Texture> {
    let project = json!({ "windows": [{ "name": "shop", "container": "generic_9x1", "children": [
        { "type": "item", "handle": { "kind": "items", "id": "icon" },
          "slots": [{ "area": "container", "first": 0, "last": 0 }] }
    ] }] });
    let request = json!({ "name": "shot", "target": { "kind": "window", "name": "shop" }, "scale": scale,
                          "state": [{ "handle": "icon", "value": { "item": item } }] });
    render_with(project, request, Vec::new(), client)
}

fn model(id: &str) -> Value {
    json!({ "type": "minecraft:model", "model": id })
}

#[test]
fn an_item_draws_the_gui_model_of_its_definition_in_tinted_layers() {
    let definition = json!({ "model": {
        "type": "select", "property": "display_context", "fallback": model("absent"),
        "cases": [{ "when": ["gui", "fixed"], "model": {
            "type": "condition", "property": "using_item", "on_true": model("absent"), "on_false": {
                "type": "model", "model": "window:item/gem", "tints": [{ "type": "constant", "value": -16776961 }]
            }
        } }]
    } });
    // The first frame of an animation whose left half is white and whose second frame is opaque, under a red dot.
    let mut base = square(16, |x, _| if x < 8 { [255; 4] } else { [0; 4] });
    base.height = 32;
    base.rgba.extend([255; 4 * 16 * 16]);
    let dot = square(16, |x, y| if (x, y) == (3, 4) { RED } else { [0; 4] });
    let gem = json!({ "parent": "item/generated", "textures": { "layer0": "window:item/gem", "layer1": "#dot", "dot": "window:item/dot" } });
    let client = client_files(
        &[
            ("window/items/gem", definition),
            ("window/models/item/gem", gem),
            ("minecraft/models/item/generated", json!({ "parent": "builtin/generated", "gui_light": "front" })),
        ],
        &[("window/textures/item/gem", base), ("window/textures/item/dot", dot)],
    );
    let animation = json!({ "animation": { "frametime": 2 } }).to_string().into_bytes();
    let mut animated = client.clone();
    animated.insert("assets/window/textures/item/gem.png.mcmeta".to_string(), animation);
    let shot = preview_item("window:gem", 1, animated).unwrap();

    assert_eq!(columns(&shot, BLUE), Some((8, 15)), "tint 0 colors layer 0");
    assert_eq!(shot.get(8 + 3, 18 + 4), RED, "layer 1 has no tint");
    assert_eq!(shot.get(8, 17)[3], 0);
    assert_eq!(shot.get(8, 34)[3], 0);

    let still = preview_item("window:gem", 1, client).unwrap();
    assert_eq!(columns(&still, BLUE), Some((8, 23)), "a tall texture without an animation is drawn whole");
}

#[test]
fn a_block_item_draws_its_lit_faces_at_the_scale_of_the_image() {
    let face = |texture: &str| json!({ "texture": texture });
    let block = json!({
        "display": { "gui": { "rotation": [30, 225, 0], "scale": [0.625, 0.625, 0.625] } },
        "textures": { "red": "red", "green": "green", "blue": "blue" },
        "elements": [{ "from": [0, 0, 0], "to": [16, 16, 16], "faces": {
            "up": face("#red"), "north": face("#green"), "east": face("#blue"),
            "down": face("#hidden"), "south": face("#red"), "west": face("#red")
        } }]
    });
    let mut block = block;
    block["textures"]["hidden"] = json!("green");
    let client = client_files(
        &[("minecraft/items/crate", json!({ "model": model("crate") })), ("minecraft/models/crate", block)],
        &[
            ("minecraft/textures/red", square(1, |_, _| RED)),
            ("minecraft/textures/green", square(1, |_, _| GREEN)),
            ("minecraft/textures/blue", square(1, |_, _| BLUE)),
        ],
    );
    let shot = preview_item("crate", 4, client).unwrap();
    let at = |x: u32, y: u32| shot.get((8 * 4) + x, (18 * 4) + y);

    // The slot is 64 pixels wide. The client lights the top fully, the left side at 65% and the right side at 40%.
    assert_eq!(at(32, 16), RED);
    assert_eq!(at(16, 40), [0, 0, 166, 255]);
    assert_eq!(at(48, 40), [0, 102, 0, 255]);
    assert_eq!(at(1, 1)[3], 0, "the corner of the slot stays empty");
}

#[test]
fn an_item_draws_every_form_the_client_accepts_with_the_values_of_a_plain_stack() {
    let quad = |uv: Value, rotation: i32| {
        let face = json!({ "texture": "#all", "uv": uv, "rotation": rotation });
        json!({ "gui_light": "front", "parent": "", "textures": { "all": "sheet" },
                "elements": [{ "from": [0, 0, 8], "to": [16, 16, 8], "faces": { "south": face } }] })
    };
    // Four quadrants: red and green over blue and transparent.
    let sheet = square(2, |x, y| [RED, GREEN, BLUE, [0; 4]][(y * 2 + x) as usize]);
    let halved = |transformation: Value| json!({ "type": "model", "model": "whole", "transformation": transformation });
    let half = [0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let still = json!({ "angle": 0.0, "axis": [0.0, 1.0, 0.0] });
    let parts = json!({ "translation": [0.0, 0.0, 0.0], "scale": [0.5, 0.5, 1.0],
                        "left_rotation": still, "right_rotation": [0.0, 0.0, 0.0, 1.0] });
    let single = json!({ "type": "range_dispatch", "property": "count", "normalize": false, "fallback": model("turned"),
                         "entries": [{ "threshold": 1, "model": model("whole") }] });
    let uncharged = json!({ "type": "select", "property": "charge_type", "fallback": model("turned"),
                            "cases": [{ "when": "none", "model": model("whole") }] });
    let white = json!({ "type": "model", "model": "flat", "tints": [{ "type": "dye", "default": 4278255360u32 }] });
    let item = |model: Value| json!({ "model": model });
    let mut broken = quad(json!([0, 0, 16, 16]), 0);
    broken["textures"] = json!({});
    let client = client_files(
        &[
            ("minecraft/items/whole", item(model("whole"))),
            ("minecraft/items/turned", item(model("turned"))),
            ("minecraft/items/matrix", item(halved(json!(half)))),
            ("minecraft/items/parts", item(halved(parts))),
            ("minecraft/items/single", item(single)),
            ("minecraft/items/uncharged", item(uncharged)),
            ("minecraft/items/tinted", item(white)),
            ("minecraft/items/broken", item(model("broken"))),
            ("minecraft/models/whole", quad(json!([0, 0, 16, 16]), 0)),
            ("minecraft/models/turned", quad(json!([0, 0, 16, 16]), -90)),
            ("minecraft/models/broken", broken),
            ("minecraft/models/flat", json!({ "parent": "builtin/generated", "textures": { "layer0": "white" } })),
        ],
        &[("minecraft/textures/sheet", sheet), ("minecraft/textures/white", square(1, |_, _| [255; 4]))],
    );
    let shot = |item: &str| preview_item(item, 1, client.clone()).unwrap();
    let corners = |shot: &Texture| [(8, 18), (23, 18), (8, 33), (23, 33)].map(|(x, y)| shot.get(x, y));
    let empty = [0; 4];

    let whole = shot("whole");
    assert_eq!(corners(&whole), [RED, GREEN, BLUE, empty]);
    assert_eq!(corners(&shot("turned")), [GREEN, empty, RED, BLUE], "a quarter turn counterclockwise");
    assert_eq!(corners(&shot("matrix")), [empty, empty, BLUE, empty], "the lower left quarter of the slot");
    assert_eq!(shot("parts").rgba, shot("matrix").rgba);
    assert_eq!(shot("single").rgba, whole.rgba);
    assert_eq!(shot("uncharged").rgba, whole.rgba);
    assert_eq!(corners(&shot("tinted")), [GREEN; 4]);
    let (black, magenta) = ([0, 0, 0, 255], [0xf8, 0, 0xf8, 255]);
    assert_eq!(corners(&shot("broken")), [black, magenta, magenta, black], "an unresolved texture");
}

#[test]
fn item_files_are_asked_for_until_the_item_can_be_drawn() {
    let all = client_files(
        &[
            ("minecraft/items/gem", json!({ "model": model("item/gem") })),
            (
                "minecraft/models/item/gem",
                json!({ "parent": "builtin/generated", "textures": { "layer0": "a", "layer1": "b" } }),
            ),
        ],
        &[("minecraft/textures/a", square(1, |_, _| RED)), ("minecraft/textures/b", square(1, |_, _| RED))],
    );
    let request = json!([{ "name": "shot", "target": { "kind": "window", "name": "shop" },
                           "state": [{ "handle": "icon", "value": { "items": ["gem"] } }] }]);
    let requests = requests_from_json(request.to_string().as_bytes()).unwrap();
    let mut files = BTreeMap::new();
    let mut rounds = Vec::new();
    loop {
        let missing = item_files(&files, &requests).unwrap();
        let found: Vec<_> = missing.iter().filter_map(|path| Some((path.clone(), all.get(path)?.clone()))).collect();
        let done = found.is_empty();
        files.extend(found);
        rounds.push(missing);
        if done {
            break;
        }
    }
    let expected: [&[&str]; 4] = [
        &["assets/minecraft/items/gem.json"],
        &["assets/minecraft/models/item/gem.json"],
        &["assets/minecraft/textures/a.png", "assets/minecraft/textures/b.png"],
        &["assets/minecraft/textures/a.png.mcmeta", "assets/minecraft/textures/b.png.mcmeta"],
    ];
    assert_eq!(rounds, expected);
}

#[test]
fn an_item_drawn_in_code_is_outlined_and_an_unknown_one_fails() {
    let chest = json!({ "model": { "type": "special", "base": "item/chest", "model": { "type": "chest" } } });
    let client = client_files(&[("minecraft/items/chest", chest)], &[]);
    let outlined = preview_item("chest", 1, client.clone()).unwrap();
    assert_eq!(columns(&outlined, ITEM_OUTLINE), Some((8, 23)));

    assert_eq!(
        preview_item("chset", 1, client).unwrap_err().to_string(),
        "preview `shot`: neither the pack nor the client has an item `chset`"
    );
    let unsupplied = preview_item("chset", 1, BTreeMap::new()).unwrap();
    assert_eq!(unsupplied.rgba, outlined.rgba, "without client files every item is an outline");
}

#[test]
fn hovers_draw_what_each_region_draws_in_the_pack_where_it_draws_it() {
    let region = |x: u32, fields: Value| {
        let mut region = json!({ "type": "region", "width": 16, "height": 16 });
        region.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        json!({ "type": "flex", "x": x, "y": 18, "children": [region] })
    };
    let click = |id: &str| json!({ "kind": "action", "id": id });
    let art = json!({ "art": "shape", "kind": "panel", "fill": "#ffffff", "border_width": 0, "radius": 0,
        "inset_depth": 0, "width": 20, "height": 20 });
    let children = json!([
        region(8, json!({ "on_click": click("outline") })),
        region(26, json!({ "on_click": click("art"), "hover": { "art": art, "fit": "center", "tint": "#ff0000" } })),
        region(44, json!({ "on_click": click("quiet"), "hover": false })),
        region(62, json!({ "tooltip": "Info" })),
    ]);
    let render = |hover: bool, hovers: bool| {
        let window = json!({ "name": "shop", "container": "generic_9x1", "children": children });
        let project = json!({ "windows": [window], "options": { "core_shaders": { "hover": hover } } });
        let target = json!({ "kind": "window", "name": "shop" });
        render_one(project, json!({ "name": "shot", "target": target, "hovers": hovers })).unwrap()
    };

    let shot = render(true, true);
    let white = [0xff; 4];
    assert_eq!(shot.get(8, 18), white, "a clickable region draws its outline");
    assert_eq!(shot.get(23, 33), white);
    assert_ne!(shot.get(9, 19), white, "the outline's interior is not drawn");
    // The 20x20 art is centered on the 16x16 region at (26, 18), so it overhangs by 2 px on every side.
    assert_eq!(columns(&shot, RED), Some((24, 43)));
    assert_eq!(shot.get(24, 16), RED);
    let plain = render(true, false);
    for x in [44, 62] {
        assert_eq!(shot.get(x, 18), plain.get(x, 18), "a region that draws no hover in game draws none");
    }
    assert_ne!(plain.get(8, 18), white);
    assert_eq!(render(false, true).rgba, render(false, false).rgba, "nothing is drawn without `coreShaders.hover`");
}

#[test]
fn hovers_skip_faint_pixels_and_obey_the_pack_limits() {
    // Columns alternate between alpha 25 and 26.
    let rgba = (0..24u8).flat_map(|i| [0xff, 0xff, 0xff, 25 + i % 2]).collect();
    let icon = Texture { width: 6, height: 4, rgba };
    let render = |art: Value| {
        let hover = json!({ "art": art, "fit": "center", "tint": "#ff0000" });
        let region = json!({ "type": "region", "width": 16, "height": 16, "on_click": { "kind": "action", "id": "a" },
            "hover": hover });
        let children = json!([{ "type": "flex", "x": 8, "y": 18, "children": [region] }]);
        let window = json!({ "name": "shop", "container": "generic_9x1", "children": children });
        let project = json!({ "windows": [window], "options": { "core_shaders": { "hover": true } } });
        let target = json!({ "kind": "window", "name": "shop" });
        let request = json!({ "name": "shot", "target": target, "hovers": true });
        render_with(project, request, vec![("icon.png", icon.clone())], BTreeMap::new())
    };

    let shot = render(json!({ "art": "texture", "texture": "icon.png" })).unwrap();
    assert_eq!(shot.get(13, 24)[3], 0, "the text shader discards alpha below 0.1");
    assert_eq!(shot.get(14, 24), [0xff, 0, 0, 26]);
    let wide = json!({ "art": "texture", "texture": "icon.png", "width": 300, "height": 20 });
    let error = render(wide).unwrap_err().to_string();
    assert!(error.starts_with("window `shop`: ") && error.contains("hover art of region `a` is 300x20 px"), "{error}");
}

#[test]
fn a_hover_draws_over_the_items() {
    let client = client_files(
        &[
            ("minecraft/items/gem", json!({ "model": model("gem") })),
            ("minecraft/models/gem", json!({ "parent": "builtin/generated", "textures": { "layer0": "blue" } })),
        ],
        &[("minecraft/textures/blue", square(1, |_, _| BLUE))],
    );
    let project = json!({ "options": { "core_shaders": { "hover": true } }, "windows": [
        { "name": "shop", "container": "generic_9x1", "children": [
            { "type": "item", "handle": { "kind": "items", "id": "icon" },
              "slots": [{ "area": "container", "first": 0, "last": 0 }] },
            { "type": "flex", "x": 26, "y": 18, "children": [
                { "type": "region", "width": 16, "height": 16, "on_click": { "kind": "action", "id": "buy" },
                  "hover": { "fit": "center", "tint": "#ff0000", "art": { "art": "shape", "kind": "panel",
                      "fill": "#ffffff", "border_width": 0, "radius": 0, "inset_depth": 0, "width": 40, "height": 4 } } }
            ] }
        ] }
    ] });
    let request = json!({ "name": "shot", "target": { "kind": "window", "name": "shop" }, "hovers": true,
                          "state": [{ "handle": "icon", "value": { "item": "gem" } }] });
    let shot = render_with(project, request, Vec::new(), client).unwrap();
    assert_eq!(shot.get(20, 18), BLUE);
    assert_eq!(shot.get(20, 26), RED);
}

#[test]
fn a_dialog_draws_its_items_in_their_cells_with_counts_and_its_button_below() {
    let item = |id: &str| json!({ "model": model(id) });
    let flat = json!({ "parent": "item/generated", "textures": { "layer0": "red" } });
    let mut large = flat.clone();
    large["display"] = json!({ "gui": { "scale": [2, 2, 1] } });
    let client = client_files(
        &[
            ("minecraft/items/gem", item("gem")),
            ("minecraft/items/large", item("large")),
            ("minecraft/models/gem", flat),
            ("minecraft/models/large", large),
        ],
        &[("minecraft/textures/red", square(1, |_, _| RED))],
    );
    let project = json!({ "windows": [{
        "name": "market", "container": "dialog",
        "children": [{ "type": "flex", "x": 100, "y": 60, "children": [
            { "type": "item", "handle": { "kind": "items", "id": "prize" }, "size": 32, "models": ["gem", "large"] }
        ] }],
        "footer": { "width": 100, "children": [image("blue.png")] },
    }] });
    let shot = |value: Value| {
        let request = json!({ "name": "shot", "target": { "kind": "window", "name": "market" },
                              "state": [{ "handle": "prize", "value": value }] });
        render_with(project.clone(), request, Vec::new(), client.clone())
    };
    let gem = shot(json!({ "item": "gem", "count": 12 })).unwrap();
    assert_eq!((gem.width, gem.height), (388, 203));
    assert_eq!(columns(&gem, RED), Some((100, 131)));
    assert_eq!((gem.get(100, 60), gem.get(100, 59)[3], gem.get(100, 92)[3]), (RED, 0, 0));
    let white = columns(&gem, [255; 4]).expect("the count is drawn");
    assert!(white.0 > 116 && (129..132).contains(&white.1), "{white:?}");
    assert_eq!(gem.get(144, 180), BUTTON_OUTLINE);
    let blue = columns(&gem, BLUE).expect("the footer is drawn");
    assert!(blue.0 >= 144 && blue.1 < 244, "{blue:?}");

    let mut headed = project.clone();
    headed["windows"][0]["header"] = json!([image("blue.png")]);
    let request = json!({ "name": "shot", "target": { "kind": "window", "name": "market" } });
    let headed = render_with(headed, request, Vec::new(), client.clone()).unwrap();
    assert_eq!((headed.width, headed.height), (388, 236), "the strip of the title is above the canvas");
    assert_eq!((headed.get(0, 0), headed.get(387, 26)), (BLUE, BUTTON_OUTLINE));

    let large = shot(json!({ "item": "large" })).unwrap();
    assert_eq!(columns(&large, RED), Some((84, 147)), "nothing cuts an item off at its cell");

    let error = shot(json!({ "item": "stone" })).unwrap_err().to_string();
    assert_eq!(
        error,
        "preview `shot`: dialog `market` shows nothing for `stone`; its models: minecraft:gem, minecraft:large"
    );
}
