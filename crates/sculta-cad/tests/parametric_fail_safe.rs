//! Parametric edits must fail loudly instead of returning a plausible wrong answer.
//!
//! Requests go through the MCP handler so the JSON contract is what is tested.

use sculta_cad::{apply_param_overrides, extract_params, mcp};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Tool result as JSON, or the error text.
fn call(tool: &str, args: Value) -> Result<Value, String> {
    let req = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": tool, "arguments": args } });
    let resp = mcp::handle_request(&req).expect("response");
    let text = resp["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if resp["result"]["isError"] == json!(false) {
        Ok(serde_json::from_str(&text).expect("JSON result"))
    } else {
        Err(text)
    }
}

fn solve(entities: Value, constraints: Value) -> Result<Value, String> {
    call(
        "cad_solve_sketch",
        json!({ "entities": entities, "constraints": constraints }),
    )
}

fn point(id: &str, x: f64, y: f64, fixed: bool) -> Value {
    json!({ "kind": "point", "id": id, "x": x, "y": y, "fixed": fixed })
}

fn fix(axis: &str, name: &str, entity: &str, value: f64) -> Value {
    json!({ "kind": format!("fix_{axis}"), "name": name,
        "target": { "entity": entity }, "value": value })
}

fn distance(name: &str, a: &str, b: &str, value: f64) -> Value {
    json!({ "kind": "distance", "name": name,
        "a": { "entity": a }, "b": { "entity": b }, "value": value })
}

fn num(v: &Value) -> f64 {
    v.as_f64().expect("number")
}

// --- Face references -------------------------------------------------------

fn resolve(script: &str, extra: Value) -> Value {
    let mut reference = json!({ "id": "f", "part": "a", "expected_normal": [0, 0, 1],
        "dependent_features": ["boss_hole"] });
    for (k, v) in extra.as_object().expect("object") {
        reference[k] = v.clone();
    }
    let out = call(
        "cad_resolve_workplane",
        json!({ "input": script, "references": [reference] }),
    )
    .expect("resolve");
    out["resolutions"][0]["result"].clone()
}

const BOSS: &str = "a = box(10, 10, 2) | add(box(4, 4, 2) | move(0, 0, 2))";

#[test]
fn removed_face_is_missing_instead_of_the_next_best_face() {
    let at_boss = json!({ "anchor_hint": [0, 0, 3], "anchor_tol": 0.01 });
    let found = resolve(BOSS, at_boss.clone());
    assert_eq!(found["status"], "resolved", "{found}");
    assert!((num(&found["workplane"]["origin"][2]) - 3.0).abs() < 1e-9);

    let gone = resolve("a = box(10, 10, 2)", at_boss);
    assert_eq!(gone["status"], "missing", "{gone}");
    assert_eq!(gone["affected_features"], json!(["boss_hole"]));
}

#[test]
fn hint_without_tolerance_still_resolves_and_reports_its_distance() {
    let far = resolve("a = box(10, 10, 2)", json!({ "anchor_hint": [0, 0, 3] }));
    assert_eq!(far["status"], "resolved", "{far}");
    assert!((num(&far["workplane"]["anchor_distance"]) - 2.0).abs() < 1e-9);
    let plain = resolve("a = box(10, 10, 2)", json!({}));
    assert!(plain["workplane"].get("anchor_distance").is_none());
}

#[test]
fn tolerance_is_measured_to_the_face_not_to_its_centroid() {
    // An off-centre hole moves the centroid, and the anchor is near a corner.
    let script = "a = box(40, 30, 4) | cut(cyl(5, 20), at=[(12, 5, 0)])";
    let on_face = resolve(
        script,
        json!({ "anchor_hint": [-18, -13, 2], "anchor_tol": 0.01 }),
    );
    assert_eq!(on_face["status"], "resolved", "{on_face}");
    // Inside the bore there is no material to attach to.
    let in_bore = resolve(
        script,
        json!({ "anchor_hint": [12, 5, 2], "anchor_tol": 0.01 }),
    );
    assert_eq!(in_bore["status"], "missing", "{in_bore}");
}

#[test]
fn split_face_is_reported_wherever_the_anchor_lies() {
    let slotted = "a = box(10, 10, 2) | cut(box(2, 20, 9))";
    for x in [0, 3] {
        let r = resolve(
            slotted,
            json!({ "anchor_hint": [x, 0, 1], "anchor_tol": 0.01 }),
        );
        assert_eq!(r["status"], "split", "anchor x={x}: {r}");
    }
}

#[test]
fn unusable_tolerance_never_resolves() {
    for extra in [
        json!({ "anchor_tol": 0.01 }),
        json!({ "anchor_hint": [0, 0, 1], "anchor_tol": -1 }),
    ] {
        let r = resolve("a = box(10, 10, 2)", extra);
        assert_eq!(r["status"], "missing", "{r}");
        assert!(r["message"].as_str().unwrap().contains("anchor_tol"), "{r}");
    }
}

// --- Sketch solver ---------------------------------------------------------

#[test]
fn coincident_start_points_do_not_hide_a_solution() {
    let run = || {
        solve(
            json!([point("o", 0.0, 0.0, true), point("p", 0.0, 0.0, false)]),
            json!([distance("d", "o", "p", 10.0), fix("y", "y", "p", 0.0)]),
        )
        .expect("solve")
    };
    let r = run();
    assert_eq!(r["status"], "fully_constrained", "{r}");
    assert!((num(&r["entities"][1]["x"]).abs() - 10.0).abs() < 1e-5);
    assert_eq!(r, run(), "same input, same answer");
}

#[test]
fn impossible_sketch_still_names_only_the_constraints_in_conflict() {
    let r = solve(
        json!([
            point("o", 0.0, 0.0, true),
            point("p", 0.0, 0.0, false),
            point("q", 0.0, 0.0, false)
        ]),
        json!([
            distance("d", "o", "p", 10.0),
            fix("x", "q1", "q", 5.0),
            fix("x", "q2", "q", 6.0)
        ]),
    )
    .expect("solve");
    assert_eq!(r["status"], "conflicting", "{r}");
    assert_eq!(r["conflicting_constraints"], json!(["q1", "q2"]), "{r}");
    assert_eq!(num(&r["entities"][2]["x"]), 0.0, "input is left unchanged");
}

#[test]
fn negative_sizes_are_rejected() {
    let circle = json!([{ "kind": "circle", "id": "c", "x": 0, "y": 0, "r": 1 }]);
    let radius = json!([{ "kind": "radius", "name": "r", "circle": "c", "value": -2 }]);
    let err = solve(circle, radius).expect_err("negative radius");
    assert!(err.contains("'c'") && err.contains("negative"), "{err}");

    let rect = json!([{ "kind": "rect", "id": "plate", "cx": 0, "cy": 0, "w": 5, "h": 5,
        "fixed_center": true }]);
    let width = json!([{ "kind": "distance_x", "name": "w", "value": -5,
        "a": { "entity": "plate", "anchor": "left" },
        "b": { "entity": "plate", "anchor": "right" } }]);
    let err = solve(rect, width).expect_err("negative width");
    assert!(err.contains("'plate'") && err.contains("negative"), "{err}");

    let fixed = json!([{ "kind": "circle", "id": "c", "x": 0, "y": 0, "r": -1,
        "fixed_radius": true }]);
    assert!(solve(fixed, json!([])).is_err());
}

#[test]
fn redundant_constraints_are_named() {
    let r = solve(
        json!([point("p", 0.0, 0.0, false)]),
        json!([
            fix("x", "x1", "p", 5.0),
            fix("x", "x2", "p", 5.0),
            fix("y", "y", "p", 0.0)
        ]),
    )
    .expect("solve");
    assert_eq!(r["status"], "fully_constrained", "{r}");
    assert_eq!(r["redundant_constraints"], json!(["x2"]), "{r}");
}

#[test]
fn touching_circles_are_not_mistaken_for_redundant() {
    // Both gradients are parallel at the only solution, yet each distance is needed.
    let r = solve(
        json!([
            point("o", 0.0, 0.0, true),
            point("a", 10.0, 0.0, true),
            point("p", 4.0, 1.0, false)
        ]),
        json!([distance("d1", "o", "p", 5.0), distance("d2", "a", "p", 5.0)]),
    )
    .expect("solve");
    assert_eq!(r["redundant_constraints"], json!([]), "{r}");
}

#[test]
fn edge_anchor_on_a_point_or_circle_is_rejected() {
    for entity in [
        point("e", 0.0, 0.0, false),
        json!({ "kind": "circle", "id": "e", "x": 0, "y": 0, "r": 1 }),
    ] {
        let target = |anchor: &str| {
            json!([{ "kind": "fix_x", "name": "n", "value": 3,
                "target": { "entity": "e", "anchor": anchor } }])
        };
        let err = solve(json!([entity]), target("left")).expect_err("no left edge");
        assert!(err.contains("left"), "{err}");
        assert!(solve(json!([entity]), target("center")).is_ok());
    }
}

// --- Script parameters -----------------------------------------------------

fn set(script: &str, name: &str, value: f64) -> Result<String, String> {
    apply_param_overrides(script, &BTreeMap::from([(name.to_string(), value)]), true)
        .map(|(_, rewritten)| rewritten)
        .map_err(|e| e.to_string())
}

#[test]
fn only_declared_bounds_are_enforced() {
    let script = "edge = 8  # Edge distance\nwidth = 60  # [20..120] mm: Width\n";
    assert!(set(script, "edge", 30.0).is_ok(), "guessed range is a hint");
    assert!(set(script, "width", 121.0).is_err());
    assert!(set(script, "width", 19.0).is_err());

    let schema = serde_json::to_value(extract_params(script)).expect("schema");
    let (edge, width) = (&schema["params"][0], &schema["params"][1]);
    assert_eq!(edge["max"], json!(24.0), "sliders keep a suggested range");
    assert_eq!(edge["max_declared"], json!(false));
    assert_eq!(width["min_declared"], json!(true));
    assert_eq!(width["max_declared"], json!(true));
}

#[test]
fn override_that_a_later_line_would_discard_is_rejected() {
    for script in [
        "w = 10\nw = 20\na = box(w, 5, 5)\n",
        "w = 10\nk = 3\nw = k * 2\na = box(w, 5, 5)\n",
    ] {
        let err = set(script, "w", 15.0).expect_err(script);
        assert!(err.contains("'w'") && err.contains("line"), "{err}");
    }
    // Refining the value keeps the override in effect, and other names are unaffected.
    let refined = "w = 10\nw = max(w, 5)\nwide = 3\na = box(w, wide, 5)\n";
    assert!(set(refined, "w", 15.0).is_ok());
    assert!(set("w = 10\nw = 20\nh = 5\n", "h", 6.0).is_ok());
}
