//! `bevel` is the chamfer (`segs=1`) and the fillet (`segs>1`). Volumes are checked against the
//! exact polygonal section, and selectors that match nothing or name nothing must fail.

use sculta_core::boolean::{check_self_intersections, OverlapCheck, SELF_INTERSECTION_BUDGET};
use sculta_core::{EdgeSelector, MeshInvariants, PolyMesh, Scene};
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

/// The union leaves coplanar seams on the top, bottom and long sides. Beveling the result must
/// give the same solid as beveling one 4x2x2 box, not cut along those seams.
#[test]
fn a_boolean_union_bevels_like_the_plain_box() {
    for segs in [1, 4] {
        let (union, _) = run(&format!(
            "a = box(2,2,2) | add(box(2,2,2), at=(2,0,0)) | bevel(vertical, 0.2, segs={segs})"
        ))
        .unwrap();
        let (plain, _) = run(&format!(
            "a = box(4,2,2) | bevel(vertical, 0.2, segs={segs})"
        ))
        .unwrap();
        assert!(union.watertight && union.non_manifold_edges == 0);
        assert!(
            (union.volume - plain.volume).abs() < 1e-9,
            "segs={segs}: {} != {}",
            union.volume,
            plain.volume
        );
    }
}

#[test]
fn bevels_on_curved_and_cut_solids_stay_solid_and_only_remove_material() {
    for (base, bevel) in [
        ("cyl(r=1, h=2)", "bevel(top, 0.2)"),
        ("cyl(r=1, h=2)", "bevel(top, 0.2, segs=4)"),
        ("box(4,4,1) | sub(cyl(r=1, h=3))", "bevel(vertical, 0.2)"),
        ("box(4,4,1) | sub(cyl(r=1, h=3))", "bevel(top, 0.1, segs=4)"),
        (
            "box(2,2,2) | sub(box(2,2,2), at=(1,1,1))",
            "bevel(vertical, 0.2)",
        ),
    ] {
        let src = format!("a = {base} | {bevel}");
        let (before, _) = run(&format!("a = {base}")).unwrap_or_else(|e| panic!("{base}: {e}"));
        let (after, _) = run(&src).unwrap_or_else(|e| panic!("{src}: {e}"));
        assert!(
            after.watertight && after.non_manifold_edges == 0,
            "{src}: not a closed solid"
        );
        assert!(after.volume < before.volume, "{src}: {}", after.volume);
        for k in 0..3 {
            assert!(
                (after.bbox_min[k] - before.bbox_min[k]).abs() < 1e-9,
                "{src}"
            );
            assert!(
                (after.bbox_max[k] - before.bbox_max[k]).abs() < 1e-9,
                "{src}"
            );
        }
    }
}

/// Each convex vertical edge loses 0.02 per unit length; the one concave edge of the notched cube
/// gains it.
#[test]
fn chamfers_on_cut_solids_have_exact_volumes() {
    for (base, removed) in [
        ("box(4,4,1) | sub(cyl(r=1, h=3))", 0.08),
        ("box(2,2,2) | sub(box(2,2,2), at=(1,1,1))", 0.16),
    ] {
        let (before, _) = run(&format!("a = {base}")).unwrap();
        let (after, _) = run(&format!("a = {base} | bevel(vertical, 0.2)")).unwrap();
        assert!(
            (before.volume - after.volume - removed).abs() < 1e-9,
            "{base}: {} -> {}",
            before.volume,
            after.volume
        );
    }
}

/// Edges where one curved surface meets another. A bevel there must give a closed solid inside
/// the original bounds.
#[test]
fn sharp_edges_between_curved_surfaces_stay_solid() {
    for base in [
        "cyl(0.5,2) | union(cyl(0.3,2) | rot(90,0,0))",
        "cyl(0.5,2) | cut(cyl(0.2,2) | rot(90,0,0))",
        "sphere(0.6) | union(cyl(0.3,2))",
        "sphere(0.6) | cut(cyl(0.25,2))",
    ] {
        let (before, _) = run(&format!("a = {base}")).unwrap_or_else(|e| panic!("{base}: {e}"));
        for segs in [1, 4] {
            let src = format!("a = {base} | bevel(sharp, 0.03, segs={segs})");
            let (after, _) = run(&src).unwrap_or_else(|e| panic!("{src}: {e}"));
            assert!(
                after.watertight && after.non_manifold_edges == 0,
                "{src}: not a closed solid"
            );
            // A concave edge gains a sliver, so allow a small change either way.
            assert!(
                (after.volume - before.volume).abs() < 0.01,
                "{src}: {} -> {}",
                before.volume,
                after.volume
            );
            for k in 0..3 {
                assert!(after.bbox_min[k] >= before.bbox_min[k] - 1e-9, "{src}");
                assert!(after.bbox_max[k] <= before.bbox_max[k] + 1e-9, "{src}");
            }
        }
    }
}

const CROSSED_CYLINDERS: [&str; 2] = [
    "cyl(0.5,2) | union(cyl(0.3,2) | rot(90,0,0))",
    "cyl(0.5,2) | cut(cyl(0.2,2) | rot(90,0,0))",
];

fn part(src: &str) -> (PolyMesh, String) {
    let mut s = Scene::new();
    s.strict_manifold = true;
    let obs = eval_script(&mut s, Dialect::Pipe, src).unwrap_or_else(|e| panic!("{src}: {e}"));
    (s.get_part("a").expect("part a").as_ref().clone(), obs.text)
}

/// Volume that a bevel of setback `w` with `segs` strips removes (< 0) or adds, and the sum
/// without signs. Each edge changes a prism whose section lies between the edge and the strips,
/// which touch a circle of radius `w * tan(phi / 2)`, for an angle `phi` between the faces.
fn section_volume(mesh: &PolyMesh, edges: &[(usize, usize)], w: f64, segs: u32) -> (f64, f64) {
    let adj = mesh.build_adjacency();
    let (mut net, mut total) = (0.0, 0.0);
    for &(u, v) in edges {
        let faces = &adj.edge_faces[&(u, v)];
        let turn = mesh.dihedral_angle(faces[0], faces[1]);
        let radius = w * ((std::f64::consts::PI - turn) / 2.0).tan();
        let n = f64::from(segs);
        let area = w * radius - n * radius * radius / 2.0 * (turn / n).sin();
        let volume = area * (mesh.verts[v] - mesh.verts[u]).len();
        let beyond = mesh.face_centroid(faces[1]) - mesh.verts[u];
        let convex = beyond.dot(mesh.face_normal(faces[0])) < 0.0;
        net += if convex { -volume } else { volume };
        total += volume;
    }
    (net, total)
}

fn assert_sound(src: &str, base: &PolyMesh, out: &PolyMesh) {
    let (before, after) = (MeshInvariants::compute(base), MeshInvariants::compute(out));
    assert!(after.is_valid_solid(), "{src}: not a closed solid");
    assert_eq!(after.euler, before.euler, "{src}: topology changed");
    assert_eq!(after.components, before.components, "{src}");
    assert_eq!(
        check_self_intersections(out, SELF_INTERSECTION_BUDGET),
        OverlapCheck::Clear,
        "{src}: faces cross"
    );
    for k in 0..3 {
        assert!(after.bbox_min[k] >= before.bbox_min[k] - 1e-9, "{src}");
        assert!(after.bbox_max[k] <= before.bbox_max[k] + 1e-9, "{src}");
    }
}

/// The triangles next to a boolean seam are slivers, and the narrowest one used to limit the
/// width of the whole bevel to 0.0004 and 0.0043 here.
#[test]
fn a_seam_between_curved_surfaces_gets_the_whole_width() {
    for base in CROSSED_CYLINDERS {
        let (before, _) = part(&format!("a = {base}"));
        let edges = EdgeSelector::Sharp { min_deg: 35.0 }.select(&before);
        for w in [0.03, 0.06] {
            for segs in [1, 2, 4, 8] {
                let src = format!("a = {base} | bevel(sharp, {w}, segs={segs})");
                let (after, text) = part(&src);
                assert!(!text.contains("WARN"), "{src}: {text}");
                assert_sound(&src, &before, &after);
                let (net, total) = section_volume(&before, &edges, w, segs);
                let got = after.signed_volume() - before.signed_volume();
                assert!(
                    (got - net).abs() < 0.06 * total,
                    "{src}: {got} instead of {net} ({total} in all)"
                );
            }
        }
    }
}

/// `side` means faces that are close to vertical, so the selection holds parts of the seam and
/// the edges between neighbouring facets of the cylinders. The facets are left alone.
#[test]
fn facet_edges_of_a_curved_surface_do_not_block_its_real_edges() {
    for base in CROSSED_CYLINDERS {
        let (before, _) = part(&format!("a = {base}"));
        for segs in [1, 2, 4] {
            let src = format!("a = {base} | bevel(between(side,side), 0.03, segs={segs})");
            let (after, text) = part(&src);
            assert!(text.contains("only separate facets"), "{src}: {text}");
            assert!(!text.contains("clamped"), "{src}: {text}");
            assert_sound(&src, &before, &after);
            let change = (after.signed_volume() - before.signed_volume()).abs();
            assert!(change > 3e-5, "{src}: changed by {change}");
        }
    }
}

/// The tilted cylinder breaks through the top rim of the other one. The corners there leave no
/// room, but the other edges still get the whole width.
#[test]
fn a_tight_corner_does_not_shrink_the_other_edges() {
    let base = "cyl(0.553,2) | union(cyl(0.195,2.6) | rot(29.6,0,0), at=(0.025,0,0.085))";
    let (before, _) = part(&format!("a = {base}"));
    let src = format!("a = {base} | bevel(sharp, 0.05)");
    let (after, text) = part(&src);
    assert!(text.contains("clamped to"), "{text}");
    assert!(text.contains("on 1 of "), "{text}");
    assert_sound(&src, &before, &after);
    let change = (after.signed_volume() - before.signed_volume()).abs();
    assert!(change > 1e-3, "changed by {change}");
}

/// The tip of the cylinder barely breaks through the bottom of the box.
#[test]
fn a_bevel_that_can_only_fold_is_refused() {
    let err = run("a = box(2,1.2,1) | union(cyl(0.160,2) | rot(12.9,0,0), at=(-0.136,0,.5)) | bevel(sharp, 0.041)")
        .map(|_| ())
        .expect_err("folded bevel");
    assert!(err.contains("folds faces"), "{err}");
}
