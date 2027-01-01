use super::super::super::items::apply;
use super::*;

const FLAT: &str = "assets/example/models/item/coin.json";
const BLOCK: &str = "assets/example/models/block/crate.json";

/// A coin whose parent is a flat model of the game, a crate that is turned in menus, and a pile of both.
fn pack() -> BTreeMap<String, Vec<u8>> {
    let model = |id: &str| json!({ "type": "model", "model": id });
    let half = json!([0.5, 0, 0, 0.25, 0, 0.5, 0, 0.25, 0, 0, 0.5, 0.25, 0, 0, 0, 1]);
    let pile = json!({
        "type": "composite", "transformation": half,
        "models": [
            { "type": "special", "base": "example:block/crate", "model": { "type": "player_head" }, "transformation": half },
            { "type": "select", "property": "main_hand", "cases": [{ "when": "left", "model": model("example:item/coin") }] },
        ],
    });
    let files = [
        ("assets/example/items/coin.json", json!({ "model": model("example:item/coin") })),
        ("assets/example/items/crate.json", json!({ "model": model("example:block/crate") })),
        ("assets/example/items/pile.json", json!({ "model": pile })),
        (FLAT, json!({ "parent": "item/generated", "textures": { "layer0": "example:item/coin" } })),
        (
            BLOCK,
            json!({ "display": { "gui": { "rotation": [30, 225, 0], "translation": [2, 3, 0], "scale": [0.625, 0.625, 0.625] } } }),
        ),
    ];
    files.map(|(path, json)| (path.to_string(), json.to_string().into_bytes())).into()
}

fn cell(x: i32, y: i32, size: u32, models: &[&str]) -> CellIr {
    let rect = Rect::new(x, y, size, size);
    CellIr { rect, hit: rect, models: models.iter().map(|model| model.to_string()).collect() }
}

/// Where the client draws `point` of the model `id` moved by `part`, in canvas pixels.
fn drawn_at(files: &BTreeMap<String, Vec<u8>>, id: &str, part: &Value, point: [f32; 3]) -> [f32; 3] {
    let transformation: Transformation = serde_json::from_value(part["transformation"].clone()).unwrap();
    let view = gui_display(&ItemFiles::new(files), id).unwrap().unwrap().matrix();
    let [x, y, z] = apply(&compose(&view, &transformation.matrix()), point).map(|c| c * 16.0);
    [SCENE_CENTER.x as f32 + x, SCENE_CENTER.y as f32 - y, z]
}

fn assert_close(actual: [f32; 3], expected: [f32; 3]) {
    let close = actual.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.01);
    assert!(close, "{actual:?} is not {expected:?}");
}

#[test]
fn a_flat_item_fills_its_cell_from_corner_to_corner() {
    let files = pack();
    let scene = cell_model(&mut Parts::new(&files), 7, &cell(300, 40, 48, &["example:coin"])).unwrap();
    assert_eq!((&scene["index"], &scene["fallback"]["type"]), (&json!(7), &json!("minecraft:empty")));
    let (coin, id) = (&scene["cases"][0]["model"], "example:item/coin");
    assert_eq!(scene["cases"][0]["when"], "example:coin");
    assert_close(drawn_at(&files, id, coin, [0.0, 1.0, 0.5]), [300.0, 40.0, 0.0]);
    assert_close(drawn_at(&files, id, coin, [1.0, 0.0, 0.5]), [348.0, 88.0, 0.0]);
}

#[test]
fn a_block_looks_in_its_cell_as_it_does_in_a_slot() {
    let files = pack();
    let scene = cell_model(&mut Parts::new(&files), 0, &cell(8, 100, 32, &["example:crate", "example:pile"]));
    let scene = scene.unwrap();
    let id = "example:block/crate";
    let view = gui_display(&ItemFiles::new(&files), id).unwrap().unwrap().matrix();
    // The part of the pile is halved twice around its middle, by itself and by what holds it.
    let parts = [(&scene["cases"][0]["model"], 1.0), (&scene["cases"][1]["model"]["models"][0], 0.25)];
    for (part, shrunk) in parts {
        for corner in [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]] {
            let in_slot = apply(&view, corner.map(|c| 0.5 + (c - 0.5) * shrunk));
            let expected = [24.0 + 32.0 * in_slot[0], 116.0 - 32.0 * in_slot[1], 32.0 * in_slot[2]];
            assert_close(drawn_at(&files, id, part, corner), expected);
        }
    }
    let pile = &scene["cases"][1]["model"];
    assert!(pile.get("transformation").is_none(), "only the models keep one");
    assert_eq!(pile["models"][1]["fallback"]["type"], "minecraft:empty");
}

#[test]
fn the_backdrop_covers_the_canvas() {
    let files = BTreeMap::from([("assets/window/models/dialog_scene.json".to_string(), b"{}".to_vec())]);
    let corner = |point| drawn_at(&files, "window:dialog_scene", &backdrop("window"), point);
    assert_close(corner([0.0, 1.0, 0.5]), [0.0, 0.0, 0.0]);
    assert_close(corner([1.0, 0.0, 0.5]), [388.0, 170.0, 0.0]);
}

#[test]
fn item_files_are_asked_for_until_none_is_missing() {
    let all = pack();
    let mut files = BTreeMap::new();
    let mut rounds = Vec::new();
    loop {
        let missing = dialog_item_files(&files, &["example:coin".into(), "example:crate".into()]).unwrap();
        if missing.is_empty() {
            break;
        }
        files.extend(missing.iter().map(|path| (path.clone(), all[path].clone())));
        rounds.push(missing);
    }
    let definitions = ["assets/example/items/coin.json", "assets/example/items/crate.json"];
    assert_eq!(rounds, [definitions, [BLOCK, FLAT]], "the game's flat parent needs no file");
}
