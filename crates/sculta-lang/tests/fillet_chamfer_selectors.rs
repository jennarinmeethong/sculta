//! `bevel` is the chamfer (`segs=1`) and the fillet (`segs>1`). Volumes are checked against the
//! exact polygonal section, and selectors that match nothing or name nothing must fail.

use sculta_core::{MeshInvariants, Scene};
use sculta_lang::{eval_script, Dialect};

fn run(src: &str) -> Result<(MeshInvariants, String), String> {
    let mut s = Scene::new();
    s.strict_manifold = true;
    let obs = eval_script(&mut s, Dialect::Pipe, src)?;
    let inv = MeshInvariants::compute(s.get_part("a").expect("part a"));
    Ok((inv, obs.text))
}

/// Volume of a 2x2x2 box after its four vertical edges are rounded with `segs` flat strips of
/// setback `w`: each corner loses `w² - segs * w²/2 * sin(90°/segs)` of section, times height 2.
fn rounded(w: f64, segs: u32) -> f64 {
    let n = f64::from(segs);
    let corner = w * w - n * w * w / 2.0 * (std::f64::consts::FRAC_PI_2 / n).sin();
    8.0 - 4.0 * corner * 2.0
}

#[test]
fn chamfer_and_fillet_volumes_are_exact() {
    for segs in [1, 2, 4, 8] {
        let (inv, _) = run(&format!(
            "a = box(2,2,2) | bevel(vertical, 0.2, segs={segs})"
        ))
        .unwrap();
        assert!(inv.watertight && inv.non_manifold_edges == 0);
        let want = rounded(0.2, segs);
        assert!(
            (inv.volume - want).abs() < 1e-9,
            "segs={segs}: {} != {want}",
            inv.volume
        );
    }
}

#[test]
fn an_oversized_width_is_clamped_with_a_warning() {
    let (inv, text) = run("a = box(2,2,2) | bevel(vertical, 5)").unwrap();
    assert!(text.contains("clamped to 1.0000"), "{text}");
    assert!((inv.volume - 4.0).abs() < 1e-9, "{}", inv.volume);
}

#[test]
fn a_selector_between_two_faces_takes_only_their_edge() {
    let (inv, _) = run("a = box(2,2,2) | bevel(between(top,right), 0.2)").unwrap();
    assert!(
        (inv.volume - (8.0 - 0.2 * 0.2 / 2.0 * 2.0)).abs() < 1e-9,
        "{}",
        inv.volume
    );
}

#[test]
fn selectors_that_match_or_name_nothing_fail() {
    for (src, message) in [
        // Opposite faces share no edge.
        (
            "a = box(2,2,2) | bevel(between(top,bottom), 0.2)",
            "matched 0 edges",
        ),
        ("a = box(2,2,2) | bevel(boundary, 0.2)", "matched 0 edges"),
        (
            "a = box(2,2,2) | bevel(nothing_here, 0.2)",
            "unknown identifier",
        ),
        (
            "a = box(2,2,2) | extrude(nothing_here, 0.2)",
            "unknown identifier",
        ),
    ] {
        let err = run(src).map(|_| ()).expect_err(src);
        assert!(err.contains(message), "{src}: {err}");
    }
}
