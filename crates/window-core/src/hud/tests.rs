use std::collections::BTreeSet;

use super::markers::marker_color;
use super::profile::ShaderProfile;
use super::rule::{HudShaderSegment, HudShaderTexture, rules};
use super::{HoverShader, TintedSegment, emit, renderer, segment_markers};

use crate::geometry::Rect;
use crate::ir::{Align, ArtIr, Handle, HandleKind, HudChannel, HudShader, LaidOutHud, Rgb, SlotIr};

fn shader_hud(name: &str, slot_name: &str) -> LaidOutHud {
    LaidOutHud {
        name: name.into(),
        channel: HudChannel::ActionBar,
        width: 120,
        height: 20,
        shader: Some(HudShader {
            source_bottom: 59,
            origin_x: 0.5,
            origin_y: 0.1,
            anchor_x: 0.5,
            anchor_y: 0.0,
            offset_x: 0,
            offset_y: 0,
        }),
        draws: Vec::new(),
        slots: vec![SlotIr {
            name: slot_name.into(),
            text: None,
            rect: Rect::new(4, 2, 40, 8),
            align: Align::Left,
            color: Rgb { r: 0xff, g: 0xff, b: 0 },
            shadow: false,
            bold: false,
            italic: false,
            underlined: false,
            strikethrough: false,
            obfuscated: false,
            font: None,
            fit: Default::default(),
            tint: None,
            source: None,
        }],
        switches: Vec::new(),
        art: Vec::new(),
        layers: Vec::new(),
        handles: Default::default(),
        warnings: Vec::new(),
    }
}

#[test]
fn maps_pack_formats_to_profiles() {
    assert_eq!(ShaderProfile::for_pack_format(9), Some(ShaderProfile::Pack9To13LegacyFog));
    assert_eq!(ShaderProfile::for_pack_format(42), Some(ShaderProfile::Pack42To62NamespacedFog));
    assert_eq!(ShaderProfile::for_pack_format(84), Some(ShaderProfile::Pack84SampleLightmap));
    assert_eq!(ShaderProfile::for_pack_format(88), Some(ShaderProfile::Pack85To88DefineVariants));
    assert_eq!(ShaderProfile::for_pack_format(8), None);
    assert_eq!(ShaderProfile::for_pack_format(104), Some(ShaderProfile::Pack104SpirV));
    assert_eq!(ShaderProfile::for_pack_format(89), None);
    assert_eq!(ShaderProfile::for_pack_format(103), None);
    assert_eq!(ShaderProfile::for_pack_format(105), None);
}

#[test]
fn rejects_shader_huds_without_a_shader_profile() {
    let hud = shader_hud("status", "coins");

    assert!(emit(None, &[&hud], &[0], None, false).is_err());
    assert!(emit(Some(89), &[&hud], &[0], None, false).is_err());
}

#[test]
fn define_variant_profile_overrides_core_text_programs() {
    let hud = shader_hud("status", "coins");
    let output = emit(Some(88), &[&hud], &[0], None, false).unwrap();
    let paths = output.files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>();

    assert_eq!(
        paths,
        [
            "assets/minecraft/shaders/core/text.vsh",
            "assets/minecraft/shaders/core/text.fsh",
            "assets/minecraft/shaders/core/text_background.vsh",
        ]
    );
    let vertex = &output.files[0].contents;
    assert!(vertex.contains("#if !defined(IS_GUI) && !defined(IS_SEE_THROUGH)\nin ivec2 UV2;"));
    assert!(vertex.contains("window_hud_apply(pos, Color);"));
    assert!(vertex.contains("vertexColor = window_hud_vertex_color(Color, vec4(1.0), Position.y);"));
    assert!(output.files[1].contents.contains("if (windowHudTextureMode != 1) {\n        texColor = texColor.rrrr;"));
}

/// Two glyph cell sizes of hover text.
const CELLS: &[(f32, f32)] = &[(8.0, 8.0), (7.5, 8.0)];
const HOVER: HoverShader<'_> = HoverShader { cells: CELLS, dialogs: false };
const DIALOG_HOVER: HoverShader<'_> = HoverShader { cells: CELLS, dialogs: true };

#[test]
fn hovers_join_the_define_variant_vertex_shader_with_or_without_huds() {
    let hud = shader_hud("status", "coins");
    let names = |output: &super::ShaderOutput| {
        output.files.iter().map(|file| file.path.rsplit('/').next().unwrap().to_string()).collect::<Vec<_>>()
    };

    let both = emit(Some(88), &[&hud], &[0], Some(HOVER), false).unwrap();
    assert_eq!(names(&both), ["text.vsh", "text.fsh", "text_background.vsh"]);
    assert!(both.files[0].contents.contains("const int WINDOW_HUD_RULES = 1;"));
    assert!(both.files[0].contents.contains("#endif\n#ifdef IS_GUI\n    window_hover_apply();\n#endif\n}"));
    assert!(both.files[1].contents.contains("if (windowHudTextureMode != 1) {"));
    assert!(both.files[0].contents.contains("WINDOW_HOVER_CELLS[2] = vec2[](vec2(8.0, 8.0), vec2(7.5, 8.0));"));

    // Without a shader-placed HUD there are no rule tables and no text background to relocate.
    let alone = emit(Some(88), &[], &[], Some(HOVER), false).unwrap();
    assert_eq!(names(&alone), ["text.vsh", "text.fsh"]);
    assert!(!alone.files[0].contents.contains("WINDOW_HUD_RULES"));
    assert!(alone.files[0].contents.contains("window_hover_apply();"));
    assert_eq!(alone.files[1].contents, both.files[1].contents);

    assert!(emit(Some(88), &[], &[], None, false).unwrap().files.is_empty());
    let err = emit(Some(84), &[&hud], &[0], Some(HOVER), false).unwrap_err().to_string();
    assert!(err.contains("`coreShaders.hover` needs pack_format 85 through 88 or 104"), "{err}");
}

#[test]
fn fullscreen_branch_joins_the_text_shader_and_hides_the_hud_strip() {
    let hud = shader_hud("status", "coins");
    let names = |output: &super::ShaderOutput| {
        output.files.iter().map(|file| file.path.rsplit('/').next().unwrap().to_string()).collect::<Vec<_>>()
    };

    let all = emit(Some(88), &[&hud], &[0], Some(HOVER), true).unwrap();
    assert_eq!(
        names(&all),
        [
            "text.vsh",
            "text.fsh",
            "text_background.vsh",
            "position_tex_color.vsh",
            "position_tex_color.fsh",
            "gui.vsh",
            "gui.fsh"
        ]
    );
    let vertex = &all.files[0].contents;
    assert!(vertex.contains("#moj_import <minecraft:projection.glsl>\n#if !defined(IS_GUI) && !defined(IS_SEE_THROUGH)\n#moj_import <minecraft:window_fullscreen.glsl>\n#endif"));
    // Marked glyphs leave before the HUD and hover branches, which still follow.
    let main = &vertex[vertex.find("void main()").unwrap()..];
    assert!(main.starts_with("void main() {\n#if !defined(IS_GUI) && !defined(IS_SEE_THROUGH)\n    if (window_fs_is_marker(Color)) {\n        window_fs_apply();\n        return;\n    }\n#endif\n    vec3 pos = Position;\n    window_hud_apply(pos, Color);"), "{main}");
    assert!(main.contains("window_hover_apply();"));
    let without = emit(Some(88), &[&hud], &[0], Some(HOVER), false).unwrap();
    assert_eq!(all.files[2], without.files[2]);

    let alone = emit(Some(88), &[], &[], None, true).unwrap();
    assert_eq!(
        names(&alone),
        ["text.vsh", "text.fsh", "position_tex_color.vsh", "position_tex_color.fsh", "gui.vsh", "gui.fsh"]
    );
    assert!(alone.files[0].contents.contains("void window_fs_apply()"));
    assert!(!alone.files[2].contents.contains("gl_VertexID"));
    assert!(alone.files[2].contents.contains("ceil(vec2(2.0 / ProjMat[0][0]"));
    let fragment = &alone.files[3].contents;
    assert!(fragment.contains("const vec2 WINDOW_FS_HUD_STRIP = vec2(96.0, 56.0);"), "{fragment}");
    let indicator = &alone.files[2].contents;
    assert!(indicator.contains("window_fs_indicator(windowHudGui, gui, windowHudHidden == 1);"), "{indicator}");
    assert!(
        fragment.contains("windowHudIndicator[i] > 0.99999 && all(greaterThanEqual(windowHudGui, rects[i].xy))"),
        "{fragment}"
    );
    assert!(indicator.contains("- 0.01);"), "{indicator}");
    assert!(alone.files[2].contents.contains("float GameTime;\n    int MenuBlurRadius;\n    int UseRgss;\n};"));

    // While the prompt's anvil is open, GUI text is hidden only in its field and label bands, and fills only in the
    // field band or when they are the dimming gradient or a slot highlight.
    let text = &alone.files[1].contents;
    assert!(text.contains("const vec4 WINDOW_PROMPT_FIELD = vec4(61.0, 22.0, 115.0, 14.0);"), "{text}");
    assert!(text.contains("void main() {\n#ifdef IS_GUI\n    if (window_prompt_in(WINDOW_PROMPT_FIELD)"), "{text}");
    assert!(alone.files[0].contents.contains("const float WINDOW_PROMPT_TIME_SPLIT = -0.4;"));
    let gui = &alone.files[4].contents;
    assert!(gui.contains("rgba == ivec4(16, 16, 16, 192) || rgba == ivec4(16, 16, 16, 208)"), "{gui}");
    assert!(gui.contains("rgba == ivec4(255, 255, 255, 128) && window_prompt_slot_corner(windowPromptPos)"), "{gui}");

    for pack_format in [None, Some(84), Some(89)] {
        let err = emit(pack_format, &[], &[], None, true).unwrap_err().to_string();
        assert!(err.contains("full-screen windows"), "{err}");
    }
}

#[test]
fn overlays_covering_the_gui_skip_the_hud_strip_and_prompt_clips() {
    let output = emit(Some(88), &[], &[], None, true).unwrap();
    let vertex = &output.files[2].contents;
    assert!(vertex.contains("window_fs_on_corner(windowHudGui, vec4(vec2(0.0), gui), false, false)"), "{vertex}");
    let fragment = &output.files[3].contents;
    assert!(fragment.contains("if (!overlay && window_prompt_in("), "{fragment}");
    assert!(fragment.contains("if (windowHudHidden == 1 && !overlay && abs(windowHudPos.x)"), "{fragment}");
}

#[test]
fn varyings_take_one_location_each() {
    // Vulkan gives each varying a single location by its index, so an array or matrix would overlap the next ones.
    let hud = shader_hud("status", "coins");
    let mut files = emit(Some(88), &[&hud], &[0], Some(HOVER), true).unwrap().files;
    files.push(super::horse_entity_shader(Some(88)).unwrap());
    for file in &files {
        for line in file.contents.lines().map(str::trim) {
            let line = line.strip_prefix("flat ").unwrap_or(line);
            if line.starts_with("out ") || line.starts_with("in ") {
                assert!(!line.contains('[') && !line.contains(" mat"), "{}: {line}", file.path);
            }
        }
    }
}

/// The variables a pack_format 104 shader declares in `direction`, as `(location, qualifiers and type, name)`.
fn located<'a>(source: &'a str, direction: &str) -> Vec<(u32, String, &'a str)> {
    let mut variables = Vec::new();
    for line in source.lines() {
        let Some((location, rest)) = line.strip_prefix("layout(location = ").and_then(|line| line.split_once(") "))
        else {
            let bare = line.strip_prefix("flat ").unwrap_or(line);
            assert!(!bare.starts_with("in ") && !bare.starts_with("out "), "no location: {line}");
            continue;
        };
        let words = rest.trim_end_matches(';').split(' ').collect::<Vec<_>>();
        if let [.., found, kind, name] = words[..]
            && found == direction
        {
            let flat = if words[0] == "flat" { "flat " } else { "" };
            variables.push((location.parse().unwrap(), format!("{flat}{kind}"), name));
        }
    }
    variables
}

#[test]
fn pack_format_104_shaders_locate_every_variable_and_pair_up() {
    let hud = shader_hud("status", "coins");
    let output = emit(Some(104), &[&hud], &[0], Some(HOVER), true).unwrap();
    let files = output
        .files
        .iter()
        .map(|file| (file.path.rsplit('/').next().unwrap(), file.contents.as_str()))
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(
        files.keys().copied().collect::<Vec<_>>(),
        ["gui.fsh", "gui.vsh", "position_tex_color.fsh", "position_tex_color.vsh", "text.fsh", "text.vsh"]
    );
    let entity = super::horse_entity_shader(Some(104)).unwrap();
    for source in files.values().copied().chain([entity.contents.as_str()]) {
        assert!(source.starts_with("#version 330\n#extension GL_ARB_separate_shader_objects : require\n"), "{source}");
        for gone in ["#moj_import", "IS_GUI", "IS_SEE_THROUGH", "layout(std140)"] {
            assert!(!source.contains(gone), "{gone} in {source}");
        }
        located(source, "in");
    }
    for name in ["gui", "position_tex_color", "text"] {
        let outputs = located(files[format!("{name}.vsh").as_str()], "out");
        for input in located(files[format!("{name}.fsh").as_str()], "in") {
            assert!(outputs.contains(&input), "{name}: {input:?} not in {outputs:?}");
        }
    }

    // GUI and see-through world text share a variant, so the hover shader tells them apart by projection.
    let text = files["text.vsh"];
    assert!(text.contains("#ifndef AFFECTED_BY_FOG_AND_LIGHT\n    window_hover_apply();"), "{text}");
    assert!(text.contains("void window_hover_apply() {\n"), "{text}");
    assert!(text.contains("if (ProjMat[3][3] != 1.0) {\n        return;"), "{text}");
    assert!(super::horse_entity_shader(Some(84)).is_none());
}

#[test]
fn fullscreen_depth_ignores_the_camera_projection() {
    let alone = emit(Some(88), &[], &[], None, true).unwrap();
    let vertex = &alone.files[0].contents;
    let depth = &vertex[vertex.find("float window_fs_depth(int layer)").unwrap()..];
    let depth = &depth[..depth.find("\n}").unwrap()];
    assert!(!depth.contains("ProjMat"), "{depth}");
    let step = format!("const float WINDOW_FS_LAYER_DEPTH_STEP = {:?};", crate::fullscreen::LAYER_DEPTH_STEP);
    assert!(vertex.contains(&step), "{vertex}");

    // Reversed-Z depth is about near / distance, so the layers cover only geometry within a sliver of the near plane:
    // a particle a millimetre past it must be covered by the backdrop. Every layer survives the 32-bit float
    // depth buffer as a distinct value below the near plane.
    let near = 0.05_f64;
    let depths: Vec<f64> = (0..=255).map(crate::fullscreen::layer_depth).collect();
    let backdrop_distance = near / depths[0];
    assert!(backdrop_distance - near < 2e-5, "{backdrop_distance}");
    assert!(near / 0.051 < depths[0], "a nearby particle is covered by the backdrop");
    assert!(depths[255] < 1.0, "{depths:?}");
    let stored: Vec<f32> = depths.iter().map(|&depth| depth as f32).collect();
    assert!(stored.windows(2).all(|pair| pair[0] < pair[1]), "layers are strictly ordered, nearer when higher");
    assert!(stored.iter().zip(&depths).all(|(&stored, &depth)| f64::from(stored) == depth), "exact in f32");
}

#[test]
fn marker_color_uses_green_zero_and_red_blue_id() {
    assert_eq!(marker_color(0x1234), Rgb { r: 0x12, g: 0, b: 0x34 });
    assert_eq!(renderer::marker_id(marker_color(0xabcd)), 0xabcd);
}

#[test]
fn segment_markers_are_green_zero_unique_and_stable() {
    let hud_a = shader_hud("status", "coins");
    let hud_b = shader_hud("run", "wave");
    let markers = segment_markers(&[&hud_a, &hud_b]).unwrap();
    let again = segment_markers(&[&hud_a, &hud_b]).unwrap();

    assert_eq!(markers, again);
    let colors = [
        markers.static_marker("status"),
        markers.slot_marker("status", "coins"),
        markers.static_marker("run"),
        markers.slot_marker("run", "wave"),
    ];
    let ids = colors.iter().map(|&color| renderer::marker_id(color)).collect::<BTreeSet<_>>();

    assert!(colors.iter().all(|color| color.g == 0));
    assert!(ids.iter().all(|&id| id != 0));
    assert_eq!(ids.len(), colors.len());
}

#[test]
fn tinted_segments_get_a_marker_per_palette_entry_drawn_in_its_color() {
    let mut hud = shader_hud("status", "coins");
    hud.slots[0].tint = Some("tone".into());
    hud.art.push(ArtIr { name: "art/0".into(), draws: Vec::new(), tint: Some("tone".into()), bar: None });
    let tone = Handle {
        kind: HandleKind::Tint,
        values: vec!["ok".into(), "warn".into()],
        colors: vec!["#3ddc84".into(), "#ffb020".into()],
        shape: Vec::new(),
        initial: None,
        selectable: false,
        only: Vec::new(),
        uses: Vec::new(),
    };
    hud.handles.insert("tone".into(), tone);
    let markers = segment_markers(&[&hud]).unwrap();
    let segments = &rules(&[&hud], &[0], &markers)[0].segments;

    // The static segment, the slot's own marker, and one marker per palette entry of the art and of the slot.
    assert_eq!(segments.len(), 6);
    assert_eq!(segments.iter().map(|segment| segment.marker).collect::<BTreeSet<_>>().len(), 6);
    let palette = [("ok", Rgb::new(0x3d, 0xdc, 0x84)), ("warn", Rgb::new(0xff, 0xb0, 0x20))];
    let tinted = [
        (TintedSegment::Art("art/0"), HudShaderTexture::Rgba),
        (TintedSegment::Slot("coins"), HudShaderTexture::Intensity),
    ];
    for (segment, texture) in tinted {
        for (value, display) in palette {
            let marker = markers.tint_marker("status", &segment, value);
            assert!(segments.contains(&HudShaderSegment { marker, display, texture }), "{segment:?} {value}");
        }
    }
}

#[test]
fn generated_shader_matches_only_known_green_zero_ids() {
    let hud = shader_hud("status", "coins");
    let markers = segment_markers(&[&hud]).unwrap();
    let static_id = renderer::marker_id(markers.static_marker("status"));
    let slot_id = renderer::marker_id(markers.slot_marker("status", "coins"));
    let output = emit(Some(84), &[&hud], &[0], None, false).unwrap();
    let shader =
        output.files.iter().find(|file| file.path.ends_with("rendertype_text.vsh")).expect("text shader is emitted");

    assert!(shader.contents.contains("if (rgb.g != 0)"));
    assert!(shader.contents.contains("marker == WINDOW_HUD_MARKER_IDS[i]"));
    assert!(shader.contents.contains("if (WINDOW_HUD_TEXTURE_MODES[segment] == 1)"));
    assert!(shader.contents.contains("i >= 0 && window_hud_rule_index(y, color) >= 0"));
    assert!(shader.contents.contains("if (color.a < 0.999)"));
    assert!(shader.contents.contains("window_hud_apply(pos, Color);"));
    assert!(shader.contents.contains(&static_id.to_string()));
    assert!(shader.contents.contains(&slot_id.to_string()));
}

#[test]
fn generated_shader_uses_height_independent_actionbar_source_top() {
    let hud = shader_hud("status", "coins");
    let output = emit(Some(84), &[&hud], &[0], None, false).unwrap();
    let shader =
        output.files.iter().find(|file| file.path.ends_with("rendertype_text.vsh")).expect("text shader is emitted");

    assert!(shader.contents.contains("const int WINDOW_HUD_SOURCE_BOTTOMS[WINDOW_HUD_RULES] = int[](59);"));
    assert!(shader.contents.contains("const int WINDOW_HUD_HEIGHTS[WINDOW_HUD_RULES] = int[](20);"));
    assert!(
        shader.contents.contains("guiHeight - float(WINDOW_HUD_SOURCE_BOTTOMS[i]) - WINDOW_HUD_ACTIONBAR_SOURCE_INSET")
    );
    assert!(
        shader.contents.contains(
            "vec2 sourceTopLeft = vec2(\n        guiWidth * 0.5,\n        guiHeight - float(WINDOW_HUD_SOURCE_BOTTOMS[i]) - WINDOW_HUD_ACTIONBAR_SOURCE_INSET\n    );"
        )
    );
    assert!(shader.contents.contains("const float WINDOW_HUD_ACTIONBAR_SOURCE_INSET = 13.0;"));
    assert!(!shader.contents.contains("float(WINDOW_HUD_SOURCE_BOTTOMS[i]) - height"));
    assert!(shader.contents.contains("int sourceTop = sourceBottom + int(WINDOW_HUD_ACTIONBAR_SOURCE_INSET);"));
}

fn named<'a>(output: &'a super::ShaderOutput, name: &str) -> &'a str {
    &output.files.iter().find(|file| file.path.ends_with(name)).unwrap_or_else(|| panic!("{name} is emitted")).contents
}

#[test]
fn dialogs_place_hovers_on_their_canvas() {
    let output = emit(Some(88), &[], &[], Some(DIALOG_HOVER), false).unwrap();
    let text = named(&output, "text.vsh");
    // 203 is the canvas and the footer.
    assert!(text.contains("float left = max(floor(gui.x * 0.5) - 194.0, 15.0);"), "{text}");
    assert!(text.contains("float top = min(max(gui.y - 203.0, 33.0), 63.0);"), "{text}");
    assert!(text.contains("return vec2(left, top) + vec2(194.0, 85.0);"), "{text}");
    assert!(text.contains("const int WINDOW_HOVER_DIALOG_MARK = 170;"), "{text}");
    assert!(text.contains("if ((place >> 10) == 1 || (place >> 10) == 3) {"), "{text}");

    let without = emit(Some(88), &[], &[], Some(HOVER), false).unwrap();
    assert!(without.files.iter().all(|file| !file.contents.to_lowercase().contains("dialog")));
    assert!(without.files.iter().all(|file| !file.path.contains("core/gui")));
    for pack_format in [None, Some(84), Some(89)] {
        let err = emit(pack_format, &[], &[], Some(DIALOG_HOVER), false).unwrap_err().to_string();
        assert!(err.contains("`coreShaders.hover`"), "{err}");
    }
}

#[test]
fn dialogs_hide_the_frames_of_their_bodies_with_and_without_fullscreens() {
    let frames = [
        // The bodies at (-5, 0, 398, 17) and (-2, 27, 395, 143) of the canvas, from its middle (194, 85).
        "WINDOW_DIALOG_TOP_FRAME = vec4(-199.0, -85.0, 199.0, -68.0);",
        "WINDOW_DIALOG_MAIN_FRAME = vec4(-196.0, -58.0, 199.0, 85.0);",
    ];
    for pack_format in [88, 104] {
        for fullscreen in [false, true] {
            let output = emit(Some(pack_format), &[], &[], Some(DIALOG_HOVER), fullscreen).unwrap();
            let (vertex, fragment) = (named(&output, "gui.vsh"), named(&output, "gui.fsh"));
            for frame in frames {
                assert!(vertex.contains(frame) && fragment.contains(frame), "{fragment}");
            }
            for source in [vertex, fragment] {
                assert_eq!(source.contains("windowPromptFill"), fullscreen, "{source}");
            }
            if pack_format == 104 {
                let outputs = located(vertex, "out");
                let inputs = located(fragment, "in");
                assert!(inputs.iter().all(|input| outputs.contains(input)), "{inputs:?} not in {outputs:?}");
            }
        }
    }
}
