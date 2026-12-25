//! Module 04 — transactional bounded repair loop (ROADMAP Phase 2).
//!
//! Tests-first: every case here must fail until `Scene::bounded_repair`, the
//! opt-in `repair_on_invalid` strict-eval hook, and the repair report types exist.

use sculta_core::math::Vec3;
use sculta_core::primitives::make_box;
use sculta_core::{MeshInvariants, PolyMesh, Scene, WeldRepairOptions};

/// Watertight box whose top face is replaced by a duplicate quad offset by 1e-9:
/// 8 boundary edges (4 original ring + 4 duplicate), every coincident pair well
/// within the rung-1 weld tolerance, so the crack heals deterministically on the
/// first ladder step.
fn cracked_box() -> PolyMesh {
    let mut m = make_box(1.0, 1.0, 1.0, 7);
    // Face 0 is the top quad [4,5,6,7] at z=+0.5 with outward winding.
    m.faces.remove(0);
    let e = 1e-9;
    let d8 = m.add_vert(Vec3::new(-0.5 + e, -0.5, 0.5));
    let d9 = m.add_vert(Vec3::new(0.5 + e, -0.5, 0.5));
    let d10 = m.add_vert(Vec3::new(0.5 + e, 0.5, 0.5));
    let d11 = m.add_vert(Vec3::new(-0.5 + e, 0.5, 0.5));
    // Same cyclic order as the removed top face -> winding stays consistent.
    m.add_face(vec![d8, d9, d10, d11], 7, Some("top"));
    m
}

/// Box with one face genuinely missing: no weld can restore it, so repair must
/// fail honestly and leave the geometry untouched (rollback semantics).
fn holed_box() -> PolyMesh {
    let mut m = make_box(2.0, 2.0, 2.0, 9);
    m.faces.remove(4); // left face [3,0,4,7]
    m
}

#[test]
fn bounded_repair_heals_a_weldable_seam_crack() {
    let mut scene = Scene::new();
    scene
        .set_part("cracked", cracked_box())
        .expect("insert non-strict");
    let before = MeshInvariants::compute(scene.get_part("cracked").unwrap());
    assert!(
        before.boundary_edges > 0,
        "fixture must start non-watertight"
    );
    assert!(!before.watertight);

    let report = scene.bounded_repair(&WeldRepairOptions { max_iterations: 8 });
    assert_eq!(
        report.repaired.len(),
        1,
        "exactly one part should be repaired"
    );
    assert!(!report.failed.contains_key("cracked"));

    let after = MeshInvariants::compute(scene.get_part("cracked").unwrap());
    assert_eq!(after.boundary_edges, 0);
    assert!(after.watertight);
    assert!(after.consistent_winding);
}

#[test]
fn bounded_repair_leaves_unrepairable_parts_untouched() {
    let mut scene = Scene::new();
    scene
        .set_part("holed", holed_box())
        .expect("insert non-strict");

    let report = scene.bounded_repair(&WeldRepairOptions { max_iterations: 8 });
    assert!(report.repaired.is_empty(), "a missing face is not weldable");
    assert_eq!(report.failed.len(), 1);

    // Rollback semantics: the failed part's geometry must be byte-for-byte unchanged.
    let after = MeshInvariants::compute(scene.get_part("holed").unwrap());
    assert!(
        after.boundary_edges > 0,
        "failed repair must not commit changes"
    );
}

#[test]
fn bounded_repair_respects_iteration_budget() {
    // max_iterations = 0 is a hard no-op: nothing attempted, nothing reported.
    let mut scene = Scene::new();
    scene
        .set_part("holed", holed_box())
        .expect("insert non-strict");
    let report = scene.bounded_repair(&WeldRepairOptions { max_iterations: 0 });
    assert!(report.repaired.is_empty());
    assert!(report.failed.is_empty());

    // Healthy parts are skipped entirely; only invalid parts are attempted.
    let mut scene2 = Scene::new();
    scene2
        .set_part("ok", make_box(1.0, 2.0, 3.0, 5))
        .expect("insert");
    scene2.set_part("holed", holed_box()).expect("insert");
    let ok_before = MeshInvariants::compute(scene2.get_part("ok").unwrap());

    let report = scene2.bounded_repair(&WeldRepairOptions { max_iterations: 3 });
    assert!(report.repaired.is_empty());
    assert_eq!(report.failed.len(), 1, "only the invalid part is reported");
    assert!(!report.failed.contains_key("ok"));

    let ok_after = MeshInvariants::compute(scene2.get_part("ok").unwrap());
    assert_eq!(ok_before.boundary_edges, ok_after.boundary_edges);
}

#[test]
fn strict_eval_default_still_rejects_cracked_input() {
    // Default behavior (repair_on_invalid = None) is unchanged: strict insert of a
    // non-watertight mesh still fails with an invariant violation.
    let mut scene = Scene::new();
    scene.strict_manifold = true;
    let err = scene.set_part("cracked", cracked_box());
    assert!(
        err.is_err(),
        "strict default must reject non-watertight input"
    );
}

#[test]
fn strict_eval_opt_in_repairs_then_accepts() {
    // Opt-in hook: the same cracked input is repaired first and then accepted.
    let mut scene = Scene::new();
    scene.strict_manifold = true;
    scene.repair_on_invalid = Some(WeldRepairOptions { max_iterations: 8 });
    scene
        .set_part("cracked", cracked_box())
        .expect("repaired under strict mode, then accepted");

    let inv = MeshInvariants::compute(scene.get_part("cracked").unwrap());
    assert!(inv.watertight);
}

#[test]
fn repair_note_surfaces_as_warning() {
    // An actual fix must push a warning note (zero tokens when nothing was fixed).
    let mut scene = Scene::new();
    scene.strict_manifold = true;
    scene.repair_on_invalid = Some(WeldRepairOptions { max_iterations: 8 });
    scene.set_part("cracked", cracked_box()).expect("repaired");
    assert!(
        !scene.eval_warnings.is_empty(),
        "an actual repair must push a warning note"
    );

    // Clean input under the same opt-in config produces no notes.
    let mut clean = Scene::new();
    clean.strict_manifold = true;
    clean.repair_on_invalid = Some(WeldRepairOptions { max_iterations: 8 });
    clean
        .set_part("box", make_box(1.0, 1.0, 1.0, 3))
        .expect("clean insert");
    assert!(
        clean.eval_warnings.is_empty(),
        "no repair happened -> no notes"
    );
}
