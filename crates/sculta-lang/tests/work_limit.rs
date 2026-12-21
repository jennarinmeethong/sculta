//! Opt-in work limit (`Scene::max_work_faces`): a script that produces more faces than allowed
//! is refused and rolled back. The count is deterministic (no clock), so it behaves the same
//! natively and in WASM. It is checked after each operation, so it cannot interrupt one.

use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

fn scene(limit: u64) -> Scene {
    let mut s = Scene::new();
    s.strict_manifold = true;
    s.max_work_faces = limit;
    s
}

fn assert_stopped_and_rolled_back(dialect: Dialect, first: &str, heavy: &str) {
    let mut s = scene(20);
    eval_script(&mut s, dialect, first).expect("one box fits");
    let before = s.part_names().len();
    let err = eval_script(&mut s, dialect, heavy).expect_err("must exceed the limit");
    assert!(err.contains("work limit"), "{err}");
    assert_eq!(s.part_names().len(), before, "{err}");
    // The count starts over on every script.
    eval_script(&mut s, dialect, first).expect("limit is per script");
}

#[test]
fn many_statements() {
    assert_stopped_and_rolled_back(
        Dialect::Pipe,
        "a = box(1,1,1)",
        "b = box(1,1,1)\nc = box(1,1,1)\nd = box(1,1,1)\ne = box(1,1,1)",
    );
}

#[test]
fn one_statement_that_loops() {
    assert_stopped_and_rolled_back(
        Dialect::Pipe,
        "a = box(1,1,1)",
        "b = union([box(1,1,1, at=(3*i,0,0)) for i in range(50)])",
    );
}

#[test]
fn compact_dialect() {
    assert_stopped_and_rolled_back(
        Dialect::Compact,
        "box a 1 1 1",
        "box b 1 1 1\nbox c 1 1 1\nbox d 1 1 1\nbox e 1 1 1",
    );
}

#[test]
fn off_by_default() {
    let mut s = Scene::new();
    assert_eq!(s.max_work_faces, 0);
    eval_script(&mut s, Dialect::Pipe, "a = sphere(1, segs=128)").expect("unlimited");
}

#[test]
fn a_time_budget_stops_and_rolls_back() {
    let mut s = scene(0);
    s.max_eval_ms = 1;
    let err = eval_script(
        &mut s,
        Dialect::Pipe,
        "b = union([box(1,1,1, at=(3*i,0,0)) for i in range(400)])",
    )
    .expect_err("400 boxes and their union take more than a millisecond");
    assert!(
        err.contains("time limit (max_eval_ms=1, observed="),
        "{err}"
    );
    assert!(s.part_names().is_empty(), "{err}");
}

/// A host's cancel flag and the time limit both stop inside one heavy operation and roll back.
#[test]
fn a_heavy_operation_can_be_stopped_midway() {
    let heavy = "a = sphere(1, segs=96) | array(200, (0.1,0,0))";
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, "keep = box(1,1,1)").unwrap();

    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let err = sculta_core::cancel::with_flag(flag, || eval_script(&mut s, Dialect::Pipe, heavy))
        .expect_err("cancelled");
    assert!(err.contains("script cancelled"), "{err}");

    s.max_eval_ms = 50;
    let start = std::time::Instant::now();
    let err = eval_script(&mut s, Dialect::Pipe, heavy).expect_err("timed out");
    assert!(err.contains("max_eval_ms=50"), "{err}");
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    assert_eq!(s.part_names(), ["keep"]);
}

/// After a stop inside an operation the scene is exactly as before: the same later script exports
/// the same bytes as in a session that never ran the heavy one.
#[test]
fn a_stopped_operation_leaves_no_trace() {
    let export = |stop: bool| {
        let mut s = Scene::new();
        eval_script(&mut s, Dialect::Pipe, "keep = box(1,1,1)").unwrap();
        if stop {
            s.max_eval_ms = 50;
            let heavy = "a = sphere(1, segs=96) | array(200, (0.1,0,0))";
            eval_script(&mut s, Dialect::Pipe, heavy).expect_err("timed out");
            s.max_eval_ms = 0;
        }
        eval_script(&mut s, Dialect::Pipe, "b = box(1,1,1) | cut(sphere(0.6))").unwrap();
        let path =
            std::env::temp_dir().join(format!("sculta-stop-{}-{stop}.glb", std::process::id()));
        s.export_scene_path(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        bytes
    };
    assert_eq!(export(true), export(false));
}
