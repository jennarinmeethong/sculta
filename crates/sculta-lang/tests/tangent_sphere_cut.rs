//! Cutting a cylinder with a sphere of the same radius centred on its axis: the two surfaces
//! touch along a circle, so the exact result has two sheets in contact there
//! (wrong-nebula/sculta#802). The coplanar cleanup used to collapse the contact vertices of one
//! sheet only, leaving the other's inside a wall face, and strict mode rolled the cut back.

use sculta_core::{MeshInvariants, Scene};
use sculta_lang::{eval_script, Dialect};

/// Strict mode (the CLI default) also refuses a shifted tool, so success means an exact cut.
fn cut(src: &str) -> MeshInvariants {
    let mut s = Scene::new();
    s.strict_manifold = true;
    eval_script(&mut s, Dialect::Pipe, src).unwrap_or_else(|e| panic!("{src}: {e}"));
    MeshInvariants::compute(s.get_part("a").expect("a"))
}

/// The faceted result varies a little with how the two tessellations line up.
fn assert_cut_volume(src: &str) {
    let v = cut(src).volume;
    assert!((0.3445..0.3453).contains(&v), "{src}: volume {v}");
}

#[test]
fn cylinder_cut_by_equal_radius_sphere_on_axis() {
    assert_cut_volume(
        "a = cyl(0.5,1) | move(0,-0.5,0.25) | cut(sphere(0.5) | rot(0,90,0) | move(0,-0.5,0))",
    );
}

#[test]
fn rotated_cylinder_cut_by_equal_radius_sphere_on_axis() {
    assert_cut_volume(
        "a = cyl(0.5,1) | rot(0,90,0) | move(0,1.0,-0.5) | cut(sphere(0.5) | rot(90,0,0) | move(0.25,1.0,-0.5))",
    );
}

#[test]
fn equal_radius_sphere_at_any_tilt() {
    for tilt in ["0", "45", "89", "89.9", "90"] {
        assert_cut_volume(&format!(
            "a = cyl(0.5,1) | move(0,-0.5,0.25) | cut(sphere(0.5) | rot(0,{tilt},0) | move(0,-0.5,0))"
        ));
    }
}

#[test]
fn cylinder_cut_by_near_equal_radius_sphere() {
    for r in ["0.499", "0.501"] {
        cut(&format!(
            "a = cyl(0.5,1) | move(0,-0.5,0.25) | cut(sphere({r}) | rot(0,90,0) | move(0,-0.5,0))"
        ));
        cut(&format!(
            "a = cyl(0.5,1) | rot(0,90,0) | move(0,1.0,-0.5) | cut(sphere({r}) | rot(90,0,0) | move(0.25,1.0,-0.5))"
        ));
    }
}

// The added box and ball make the part large enough for the localized boolean, which rebuilds
// only the faces near the tool and stitches them back along a seam.
#[test]
fn equal_radius_sphere_cut_on_a_localized_patch() {
    for tilt in ["89.9", "90"] {
        let v = cut(&format!(
            "a = cyl(0.5,1) | move(0,-0.5,0.25) | add(box(3,0.2,0.2) | move(1.75,-0.5,-0.15)) | add(sphere(0.5) | move(3.5,-0.5,-0.15)) | cut(sphere(0.5) | rot(0,{tilt},0) | move(0,-0.5,0))"
        ))
        .volume;
        assert!((v - 0.960_54).abs() < 1e-3, "tilt {tilt}: volume {v}");
    }
}
