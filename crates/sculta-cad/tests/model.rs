//! Parametric model documents: rebuilds must be complete and correct, or fail with no result.

use sculta_cad::{Model, ModelBuild};
use sculta_core::analytic::AnalyticSurface;
use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const PLATE: &str = "\
width = 60    # [30..200] mm: Plate width
depth = 30
thick = 6
edge = 8
bore = 4
plate = box(width, depth, thick, at=(0, 0, thick/2))
plate = plate | cut(cyl(bore/2, 40), at=[(sk_left_x, sk_left_y, 0), (sk_right_x, sk_right_y, 0)])
";

/// Two holes at a fixed distance from the plate's edges, and a reference on its top face.
fn plate_doc() -> Value {
    json!({
        "schema_version": "1",
        "script": "plate.sculta",
        "sketches": { "sk": {
            "entities": [
                { "kind": "rect", "id": "plate", "cx": 0, "cy": 0, "w": "width", "h": "depth",
                  "fixed_center": true, "fixed_size": true },
                { "kind": "point", "id": "left", "x": -1, "y": 0 },
                { "kind": "point", "id": "right", "x": 1, "y": 0 }
            ],
            "constraints": [
                { "kind": "distance_x", "name": "edge", "value": "edge",
                  "a": { "entity": "plate", "anchor": "left" }, "b": { "entity": "left" } },
                { "kind": "symmetric_x", "name": "mirror",
                  "a": { "entity": "left" }, "b": { "entity": "right" } },
                { "kind": "fix_y", "name": "mid", "target": { "entity": "left" }, "value": "depth/2 - 15" },
                { "kind": "horizontal", "name": "row",
                  "a": { "entity": "left" }, "b": { "entity": "right" } }
            ]
        } },
        "references": [ { "id": "top", "part": "plate", "expected_normal": [0, 0, 1],
            "anchor": [0, 0, "thick"], "anchor_tol": 0.01, "dependent_features": ["boss"] } ],
        "variants": { "wide": { "width": 80 }, "thin": { "thick": 3, "width": 50 } }
    })
}

fn model(doc: &Value, script: &str) -> Result<Model, String> {
    Model::from_text(&doc.to_string(), script, &[]).map_err(|e| e.to_string())
}

fn plate() -> Model {
    model(&plate_doc(), PLATE).expect("valid model")
}

fn set(values: &[(&str, f64)]) -> BTreeMap<String, f64> {
    values.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

fn rebuild(m: &Model, values: &[(&str, f64)]) -> Result<ModelBuild, String> {
    m.regenerate(None, &set(values)).map_err(|e| e.to_string())
}

/// `rebuild` that must fail; returns the message.
fn refused(m: &Model, values: &[(&str, f64)]) -> String {
    rebuild(m, values).map(|_| ()).expect_err("must fail")
}

/// x position and radius of every cylinder in a part, sorted.
fn bores(build: &ModelBuild, part: &str) -> Vec<(f64, f64)> {
    let mesh = build.scene.get_part(part).expect("part");
    let mut out: Vec<(f64, f64)> = Vec::new();
    for s in &mesh.surfaces {
        if let AnalyticSurface::Cylinder { origin, radius, .. } = s {
            let known = |(x, r): &(f64, f64)| (x - origin.x).abs() + (r - radius).abs() < 1e-9;
            if !out.iter().any(known) {
                out.push((origin.x, *radius));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

fn assert_bores(build: &ModelBuild, x: f64, radius: f64) {
    let found = bores(build, "plate");
    assert_eq!(found.len(), 2, "{found:?}");
    for ((fx, fr), want) in found.iter().zip([-x, x]) {
        assert!(
            (fx - want).abs() < 1e-6 && (fr - radius).abs() < 1e-9,
            "{found:?}"
        );
    }
}

/// Every mesh field of every part, with the parts in order.
fn state(scene: &Scene) -> String {
    let parts = scene.part_names();
    let text = |n: &String| format!("{n}: {:?}\n", scene.get_part(n).expect("part"));
    parts.iter().map(text).collect()
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("sculta_model_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }
    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        std::fs::write(&path, text).expect("write");
        path
    }
    fn files(&self) -> Vec<String> {
        let entries = std::fs::read_dir(&self.0).expect("folder");
        let mut names: Vec<String> = entries
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// --- Regeneration ----------------------------------------------------------

#[test]
fn width_moves_the_holes_and_keeps_their_size() {
    let m = plate();
    assert_bores(&rebuild(&m, &[]).expect("default"), 22.0, 2.0);
    let wide = rebuild(&m, &[("width", 80.0)]).expect("wide");
    assert_bores(&wide, 32.0, 2.0);
    let size = wide.scene.get_part("plate").expect("plate").aabb();
    assert!((size.max.x - 40.0).abs() < 1e-9 && (size.max.z - 6.0).abs() < 1e-9);
    assert_eq!(
        wide.sketch_scalars["sk_right_x"],
        wide.scene.scalars()["sk_right_x"]
    );
    assert_bores(&rebuild(&m, &[("bore", 6.0)]).expect("bore"), 22.0, 3.0);
}

#[test]
fn variants_are_named_values_that_overrides_can_change() {
    let m = plate();
    let none = BTreeMap::new();
    assert_bores(&m.regenerate(Some("wide"), &none).expect("wide"), 32.0, 2.0);
    let edited = m
        .regenerate(Some("thin"), &set(&[("width", 100.0)]))
        .expect("thin");
    assert_bores(&edited, 42.0, 2.0);
    let top = edited.scene.get_part("plate").expect("plate").aabb().max.z;
    assert!((top - 3.0).abs() < 1e-9);
    let err = m
        .regenerate(Some("wied"), &none)
        .expect_err("unknown")
        .to_string();
    assert!(err.contains("thin, wide"), "{err}");

    for bad in [json!({ "widht": 80 }), json!({ "width": 900 })] {
        let mut doc = plate_doc();
        doc["variants"]["bad"] = bad;
        let err = model(&doc, PLATE).map(|_| ()).expect_err("bad variant");
        assert!(err.contains("variant 'bad'"), "{err}");
    }
}

#[test]
fn small_and_long_values_reach_the_script_unrounded() {
    let script = "a = 1\nb = 1\np = box(1, 1, 1)";
    let doc = json!({ "schema_version": "1", "script": "p.sculta" });
    let third = 1.0 / 3.0;
    let build = rebuild(
        &model(&doc, script).expect("model"),
        &[("a", 1e-7), ("b", third)],
    );
    let scene = build.expect("build").scene;
    assert_eq!((scene.scalars()["a"], scene.scalars()["b"]), (1e-7, third));
}

#[test]
fn overrides_change_only_their_own_line() {
    let script = "a = 1  # size\r\nb = 2\r\np = box(a, b, 1) | mat('one\r\ntwo')";
    let doc = json!({ "schema_version": "1", "script": "p.sculta" });
    let build = rebuild(&model(&doc, script).expect("model"), &[("a", 3.0)]).expect("build");
    assert_eq!(build.script, script.replacen("a = 1", "a = 3", 1));
}

#[test]
fn shared_cache_gives_exactly_the_uncached_geometry() {
    let script = format!(
        "{PLATE}lid = plate | bevel(vertical, 1, segs=3) | move(0, 0, 20)\n\
         ball = sphere(bore, segs=16) | smooth_add(cyl(1, edge), 0.5) | move(0, 60, 0)\n\
         tag = box(width, 12, 4) | imprint(text(\"A1\", height=8), faces=top) | move(0, 99, 0)\n\
         slot = hull(cyl(bore, 1), cyl(1, thick, at=(edge, 0, 0))) | move(0, 140, 0)\n"
    );
    let m = model(&plate_doc(), &script).expect("model");
    let mut seed = 7u64;
    let mut pick = |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % n
    };
    for step in 0..30 {
        // Few distinct values, so that earlier results come back from the cache.
        let values = [
            ("width", 40.0 + 10.0 * pick(3) as f64),
            ("thick", 4.0 + pick(2) as f64),
            ("bore", 3.0 + pick(2) as f64),
        ];
        let cached = rebuild(&m, &values).expect("cached");
        assert!(cached.scene.has_op_cache());
        let mut plain = Scene::new();
        for (name, value) in &cached.sketch_scalars {
            plain.set_scalar(name.clone(), *value);
        }
        eval_script(&mut plain, Dialect::Pipe, &cached.script).expect("plain");
        assert!(
            state(&cached.scene) == state(&plain),
            "step {step}: {values:?}"
        );
    }
}

#[test]
fn a_failed_rebuild_does_not_affect_later_ones() {
    let m = plate();
    let before = state(&rebuild(&m, &[]).expect("first").scene);
    assert!(refused(&m, &[("width", 900.0)]).contains("exceeds max"));
    assert!(refused(&m, &[("thick", -1.0)]).contains("line 6"));
    assert_eq!(before, state(&rebuild(&m, &[]).expect("again").scene));
}

// --- References ------------------------------------------------------------

/// A base with a boss whose top face is referenced, plus extra statements.
fn boss(extra: &str, tol: f64) -> Model {
    let script = format!(
        "high = 2\na = box(10, 10, 2) | add(box(4, 4, high, at=(0, 0, 1 + high/2)))\n{extra}"
    );
    let doc = json!({ "schema_version": "1", "script": "b.sculta",
        "references": [ { "id": "top", "part": "a", "expected_normal": [0, 0, 1],
            "anchor": [0, 0, "1 + high"], "anchor_tol": tol, "dependent_features": ["pin"] } ] });
    model(&doc, &script).expect("model")
}

#[test]
fn reference_anchor_follows_the_parameter() {
    for high in [2.0, 7.5] {
        let build = rebuild(&boss("", 0.01), &[("high", high)]).expect("build");
        let status = serde_json::to_value(&build.references[0].result).expect("json");
        assert_eq!(status["status"], "resolved");
        let z = status["workplane"]["origin"][2].as_f64().expect("z");
        assert!((z - 1.0 - high).abs() < 1e-6, "{z}");
    }
}

#[test]
fn missing_split_and_ambiguous_faces_fail_the_rebuild() {
    let gone = refused(&boss("a = box(10, 10, 2)", 0.01), &[]);
    assert!(gone.contains("missing") && gone.contains("pin"), "{gone}");
    let split = refused(&boss("a = a | cut(box(1, 20, 4, at=(0, 0, 3)))", 0.01), &[]);
    assert!(split.contains("split") && split.contains("pin"), "{split}");
    let unclear = refused(&boss("", 9.0), &[]);
    assert!(
        unclear.contains("ambiguous") && unclear.contains("pin"),
        "{unclear}"
    );
    let no_part = refused(&boss("del(\"a\")\nb = box(1, 1, 1)", 0.01), &[]);
    assert!(no_part.contains("missing"), "{no_part}");
}

// --- Sketches --------------------------------------------------------------

fn sketch_only(sketch: Value, script: &str) -> Result<ModelBuild, String> {
    let doc = json!({ "schema_version": "1", "script": "s.sculta", "sketches": { "sk": sketch } });
    rebuild(&model(&doc, script)?, &[])
}

fn point_at(x: Value) -> Value {
    json!({ "entities": [ { "kind": "point", "id": "p", "x": x, "y": 0, "fixed": true } ],
        "constraints": [] })
}

#[test]
fn a_sketch_that_cannot_be_met_names_the_constraints() {
    let sketch = json!({ "entities": [ { "kind": "point", "id": "p", "x": 0, "y": 0 } ],
        "constraints": [
            { "kind": "fix_x", "name": "one", "target": { "entity": "p" }, "value": 1 },
            { "kind": "fix_x", "name": "two", "target": { "entity": "p" }, "value": "w" } ] });
    let err = sketch_only(sketch, "w = 2\nq = box(1, 1, 1)")
        .map(|_| ())
        .expect_err("conflict");
    assert!(
        err.contains("sketch 'sk'") && err.contains("one") && err.contains("two"),
        "{err}"
    );
}

#[test]
fn an_underconstrained_sketch_is_reported() {
    let sketch = json!({ "entities": [ { "kind": "point", "id": "p", "x": 3, "y": 0 } ],
        "constraints": [] });
    let build = sketch_only(sketch, "q = box(1, 1, 1)").expect("build");
    assert_eq!(build.sketches["sk"].degrees_of_freedom, 2);
}

#[test]
fn expressions_give_one_number_from_parameters_only() {
    let script = "w = 10\nhalf = w / 2\nq = box(sk_p_x, 1, 1)";
    let x =
        |expr: &str| sketch_only(point_at(json!(expr)), script).map(|b| b.sketch_scalars["sk_p_x"]);
    assert_eq!(x("w * 3"), Ok(30.0));
    assert_eq!(x("max(w, 12) if w > 5 else 1"), Ok(12.0));
    for (bad, why) in [
        ("half", "available: w"),
        ("w / 0", "expression \"w / 0\""),
        ("(1, 2)", "does not give a number"),
        ("true", "does not give a number"),
        ("w; b = 2", "single expression"),
        ("w\nb = 2", "single expression"),
        ("include(\"x.sculta\")", "must not change"),
        ("load_json(\"x.json\")", "expression"),
        ("", "expression"),
    ] {
        let err = x(bad).expect_err(bad);
        assert!(
            err.contains(why) && err.contains("sketch 'sk'"),
            "{bad}: {err}"
        );
    }
    let changed = "w = 10\nw = w * 2\nq = box(1, 1, 1)";
    let err = sketch_only(point_at(json!("w")), changed)
        .map(|_| ())
        .expect_err("changed");
    assert!(err.contains("line 1") && err.contains("line 2"), "{err}");
}

#[test]
fn sketch_results_cannot_be_hidden_or_mixed_up() {
    let err = sketch_only(point_at(json!(1)), "sk_p_x = 5\nq = box(1, 1, 1)").map(|_| ());
    assert!(err.expect_err("replaced").contains("'sk_p_x' at line 1"));

    let mut doc = json!({ "schema_version": "1", "script": "s.sculta" });
    let named = |id: &str| {
        json!({ "entities": [ { "kind": "point", "id": id, "x": 1, "y": 1 } ],
        "constraints": [] })
    };
    doc["sketches"] = json!({ "a": named("b_c"), "a_b": named("c") });
    let m = model(&doc, "q = box(1, 1, 1)").expect("model");
    assert!(refused(&m, &[]).contains("both named 'a_b_c_x'"));
    doc["sketches"] = json!({ "a": named("b-c") });
    let m = model(&doc, "q = box(1, 1, 1)").expect("model");
    assert!(refused(&m, &[]).contains("not a usable name"));
}

#[test]
fn misspelled_sketch_options_are_refused() {
    let mut sketch = point_at(json!(1));
    sketch["constraints"] = json!([ { "kind": "fix_x", "name": "a", "value": 1, "drivng": false,
        "target": { "entity": "p" } } ]);
    let err = sketch_only(sketch, "q = box(1, 1, 1)")
        .map(|_| ())
        .expect_err("typo");
    assert!(err.contains("drivng"), "{err}");
}

// --- Documents and files ---------------------------------------------------

#[test]
fn unsupported_documents_are_refused() {
    let check = |edit: &dyn Fn(&mut Value), why: &str| {
        let mut doc = plate_doc();
        edit(&mut doc);
        let err = model(&doc, PLATE).map(|_| ()).expect_err(why);
        assert!(err.contains(why), "{why}: {err}");
    };
    check(&|d| d["schema_version"] = json!("2"), "schema_version");
    check(&|d| d["schema_version"] = json!(1), "schema_version");
    check(&|d| d["varaints"] = json!({}), "varaints");
    check(&|d| d["references"][0]["anchor_tl"] = json!(1), "anchor_tl");
    check(
        &|d| {
            d["references"][0]
                .as_object_mut()
                .expect("object")
                .remove("anchor_tol");
        },
        "anchor_tol",
    );
    check(
        &|d| {
            let copy = d["references"][0].clone();
            d["references"].as_array_mut().expect("array").push(copy);
        },
        "duplicate reference id 'top'",
    );
    check(
        &|d| d["sketches"]["my sketch"] = point_at(json!(1)),
        "my sketch",
    );
    assert!(Model::from_text("{", PLATE, &[]).is_err());
}

#[test]
fn export_replaces_the_file_only_after_success() {
    let dir = TempDir::new("export");
    dir.write("plate.sculta", PLATE);
    let doc = dir.write("plate.json", &plate_doc().to_string());
    let m = Model::load(&doc, &[]).expect("load");
    let out = dir.write("out.obj", "previous");

    assert!(m.regenerate(None, &set(&[("thick", -1.0)])).is_err());
    assert_eq!(std::fs::read_to_string(&out).expect("out"), "previous");

    let build = rebuild(&m, &[]).expect("build");
    assert!(build.export(&dir.0.join("out.nope"), "iso", 64).is_err());
    let bytes = build.export(&out, "iso", 64).expect("export");
    assert_eq!(std::fs::metadata(&out).expect("out").len() as usize, bytes);
    assert_eq!(dir.files(), ["out.obj", "plate.json", "plate.sculta"]);
}

#[test]
fn files_outside_the_roots_are_refused() {
    let dir = TempDir::new("roots");
    dir.write("secret.sculta", "q = box(1, 1, 1)");
    dir.write("in/lib.sculta", "q = box(size, 1, 1)");
    let doc = |script: &str| json!({ "schema_version": "1", "script": script }).to_string();
    let roots = [dir.0.join("in").canonicalize().expect("root")];
    let load = |json: &str, script: &str| -> Result<ModelBuild, String> {
        dir.write("in/s.sculta", script);
        let path = dir.write("in/m.json", json);
        let m = Model::load(Path::new(&path), &roots).map_err(|e| e.to_string())?;
        rebuild(&m, &[])
    };
    // Includes are found next to the script.
    let ok = load(&doc("s.sculta"), "size = 3\ninclude(\"lib.sculta\")").expect("inside");
    assert_eq!(ok.scene.part_names(), ["q"]);
    let err = load(&doc("../secret.sculta"), "")
        .map(|_| ())
        .expect_err("script");
    assert!(err.contains("outside the allowed"), "{err}");
    let err = load(&doc("s.sculta"), "include(\"../secret.sculta\")").map(|_| ());
    assert!(err.is_err());
    let outside = dir.write("m.json", &doc("secret.sculta"));
    assert!(Model::load(&outside, &roots).is_err());
}

#[test]
fn a_cycle_in_the_script_is_explained() {
    let doc = json!({ "schema_version": "1", "script": "c.sculta" });
    let m = model(&doc, "a = b + 1\nb = a + 1\np = box(a, b, 1)").expect("model");
    assert!(refused(&m, &[]).contains("a -> b -> a"));
}
