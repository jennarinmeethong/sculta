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
