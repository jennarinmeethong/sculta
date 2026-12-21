//! `sweep` and `loft` against solids with exact volumes and extents (straight rails and
//! aligned squares only: their faces are planar, so there is no tessellation error).

use sculta_core::{MeshInvariants, Scene};
use sculta_lang::{eval_script, Dialect};

const SQUARE: &str = "[(-1,-1),(1,-1),(1,1),(-1,1)]";
const HALF: &str = "[(-0.5,-0.5),(0.5,-0.5),(0.5,0.5),(-0.5,0.5)]";

fn run(src: &str) -> Result<Scene, String> {
    let mut s = Scene::new();
    s.strict_manifold = true;
    eval_script(&mut s, Dialect::Pipe, src)?;
    Ok(s)
}

fn assert_solid(src: &str, volume: f64, min: [f64; 3], max: [f64; 3]) {
    let s = run(src).unwrap_or_else(|e| panic!("{src}: {e}"));
    let inv = MeshInvariants::compute(s.get_part("a").expect("part a"));
    assert!(inv.watertight && inv.non_manifold_edges == 0, "{src}");
    assert!(
        (inv.volume - volume).abs() < 1e-9,
        "{src}: volume {} != {volume}",
        inv.volume
    );
    for k in 0..3 {
        assert!(
            (inv.bbox_min[k] - min[k]).abs() < 1e-9 && (inv.bbox_max[k] - max[k]).abs() < 1e-9,
            "{src}: bbox {:?}..{:?}",
            inv.bbox_min,
            inv.bbox_max
        );
    }
}

/// Frustum of a square pyramid: h/3 * (A1 + A2 + sqrt(A1*A2)) with A1=4, A2=1, h=3.
const FRUSTUM: f64 = 4.0 + 1.0 + 2.0;

#[test]
fn straight_sweep_is_area_times_length() {
    assert_solid(
        &format!("a = sweep({SQUARE}, [(0,0,0),(0,0,3)])"),
        12.0,
        [-1.0, -1.0, 0.0],
        [1.0, 1.0, 3.0],
    );
}

#[test]
fn tapered_sweep_is_a_frustum() {
    assert_solid(
        &format!("a = sweep({SQUARE}, [(0,0,0),(0,0,3)], scale_end=0.5)"),
        FRUSTUM,
        [-1.0, -1.0, 0.0],
        [1.0, 1.0, 3.0],
    );
}

#[test]
fn loft_between_equal_squares_is_a_prism() {
    assert_solid(
        &format!("a = loft([(0,{SQUARE}),(3,{SQUARE})])"),
        12.0,
        [-1.0, -1.0, 0.0],
        [1.0, 1.0, 3.0],
    );
}

#[test]
fn loft_between_similar_squares_is_a_frustum() {
    assert_solid(
        &format!("a = loft([(0,{SQUARE}),(3,{HALF})])"),
        FRUSTUM,
        [-1.0, -1.0, 0.0],
        [1.0, 1.0, 3.0],
    );
}

#[test]
fn unsupported_input_fails_explicitly() {
    let cases = [
        "a = sweep([(0,0),(1,0)], [(0,0,0),(0,0,1)])".to_string(),
        format!("a = sweep({SQUARE}, [(0,0,0)])"),
        format!("a = loft([(0,{SQUARE})])"),
        format!("a = loft([(0,{SQUARE}),(1,[(0,0),(1,0),(0,1)])], exact=true)"),
    ];
    for src in cases {
        assert!(run(&src).is_err(), "must be refused: {src:.80}");
    }
}

#[test]
fn a_clamped_sweep_scale_is_reported() {
    let sweep = |key: &str, value: &str| {
        let src = format!("a = sweep({SQUARE}, [(0,0,0),(0,0,3)], {key}={value})");
        let mut s = Scene::new();
        s.strict_manifold = true;
        let text = eval_script(&mut s, Dialect::Pipe, &src)
            .unwrap_or_else(|e| panic!("{src}: {e}"))
            .text;
        (
            MeshInvariants::compute(s.get_part("a").expect("a")).volume,
            text,
        )
    };
    for (key, asked, used) in [
        ("scale_end", "100", "10"),
        ("taper", "100", "10"),
        ("scale_end", "0.01", "0.05"),
    ] {
        let (volume, text) = sweep(key, asked);
        assert!(
            text.contains(&format!("sweep: scale_end={asked} clamped to {used}")),
            "{text}"
        );
        let (limit_volume, limit_text) = sweep(key, used);
        assert!(!limit_text.contains("clamped"), "{limit_text}");
        assert!((volume - limit_volume).abs() < 1e-9);
    }
}

/// A twisted or tapered sweep takes the same path lengths as a plain one.
#[test]
fn a_tapered_sweep_accepts_more_than_256_path_points() {
    let path: Vec<String> = (0..300)
        .map(|i| format!("(0,0,{})", f64::from(i) * 0.01))
        .collect();
    let mut s = Scene::new();
    s.strict_manifold = true;
    let src = format!(
        "a = sweep([(0,0),(1,0),(1,1),(0,1)], [{}], scale_end=0.5)",
        path.join(",")
    );
    eval_script(&mut s, Dialect::Pipe, &src).unwrap();
}
