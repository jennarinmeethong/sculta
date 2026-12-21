//! Cutting a cylinder with a sphere of the same radius centred on its axis (the two surfaces
//! touch along a circle) built a clean part until the boolean changes integrated in `ab7834c`
//! (#418). It now fails with "self-intersecting surface on result" and rolls back.
//! See `Sculta_Next/reports/BOOLEAN_AUDIT.md`. Remove `#[ignore]` once the kernel is fixed.
//!
//! The exact result is degenerate: the ball's cavity touches the cylinder wall along its equator,
//! leaving zero thickness there. `split_touching_solids` (first triggered in `6b7bdf7`) yields an
//! edge-manifold mesh that the self-intersection check rejects; without the split the boolean
//! has to shift the tool, and shifted results are refused. So a fix is not a matter of removing
//! the split or raising `repair`, which only welds seam cracks.

use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

fn assert_cut_succeeds(src: &str) {
    let mut s = Scene::new();
    s.strict_manifold = true; // the CLI default
    eval_script(&mut s, Dialect::Pipe, src).unwrap_or_else(|e| panic!("{src}: {e}"));
}

#[test]
#[ignore = "known regression: tangent sphere cut self-intersects"]
fn cylinder_cut_by_equal_radius_sphere_on_axis() {
    assert_cut_succeeds(
        "a = cyl(0.5,1) | move(0,-0.5,0.25) | cut(sphere(0.5) | rot(0,90,0) | move(0,-0.5,0))",
    );
}

#[test]
#[ignore = "known regression: tangent sphere cut self-intersects"]
fn rotated_cylinder_cut_by_equal_radius_sphere_on_axis() {
    assert_cut_succeeds(
        "a = cyl(0.5,1) | rot(0,90,0) | move(0,1.0,-0.5) | cut(sphere(0.5) | rot(90,0,0) | move(0.25,1.0,-0.5))",
    );
}

// The neighbouring radii work today and must keep working.
#[test]
fn cylinder_cut_by_near_equal_radius_sphere() {
    for r in ["0.499", "0.501"] {
        assert_cut_succeeds(&format!(
            "a = cyl(0.5,1) | move(0,-0.5,0.25) | cut(sphere({r}) | rot(0,90,0) | move(0,-0.5,0))"
        ));
        assert_cut_succeeds(&format!(
            "a = cyl(0.5,1) | rot(0,90,0) | move(0,1.0,-0.5) | cut(sphere({r}) | rot(90,0,0) | move(0.25,1.0,-0.5))"
        ));
    }
}

// Controls from wrong-nebula/sculta#802: the same cuts pass when the sphere's pole axis is
// parallel to the cylinder axis, so the touching circle is the sphere's equator.
#[test]
fn equal_radius_sphere_aligned_with_the_cylinder_axis() {
    use sculta_core::MeshInvariants;
    for src in [
        "a = cyl(0.5,1) | move(0,-0.5,0.25) | cut(sphere(0.5) | move(0,-0.5,0))",
        "a = cyl(0.5,1) | rot(0,90,0) | move(0,1.0,-0.5) | cut(sphere(0.5) | rot(0,90,0) | move(0.25,1.0,-0.5))",
    ] {
        let mut s = Scene::new();
        s.strict_manifold = true;
        eval_script(&mut s, Dialect::Pipe, src).unwrap_or_else(|e| panic!("{src}: {e}"));
        let inv = MeshInvariants::compute(s.get_part("a").expect("a"));
        assert!(
            (inv.volume - 0.345_190).abs() < 1e-3,
            "{src}: volume {}",
            inv.volume
        );
    }
}
