//! Opt-in work limit (`Scene::max_work_faces`): a script that produces more faces than allowed
//! is refused and rolled back. The count is deterministic (no clock), so it behaves the same
//! natively and in WASM. It is checked after each operation, so it cannot interrupt one.
//! The time limit and a host's cancel flag stop inside an operation.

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

/// Long operations on a dense part. Uninterrupted, the `extrude(all)` takes tens of seconds and
/// the others up to a few seconds.
const LONG_OPS: &[&str] = &[
    "bevel(all, 0.001, segs=4)",
    "remesh(0.01)",
    "subsurf(levels=1)",
    "shell(0.05, open_top=false)",
    "solidify(0.05)",
    "decimate(ratio=0.3)",
    "deform(\"bend\", axis=z, angle=45)",
    "deform(\"lattice\", corners=[(0,0,0),(1,0,0),(0,1,0),(1,1,0),(0,0,1),(1,0,1),(0,1,1),(2,2,2)])",
    "extrude(all, 0.01)",
    "inset(all, 0.0001)",
    "unwrap()",
    "bisect(normal=(0,0.3,1), offset=0.1)",
    "mirror(x)",
    "array(3, (0.5,0,0))",
    "cut(m2)",
];
const DENSE: &str = "m = icosphere(1, subdiv=5)\nm2 = m | move(0.5,0.3,0.2)";

/// Each operation contains its own stopping points: with the time already up, the core function
/// itself never returns.
#[test]
fn every_long_operation_has_stopping_points() {
    use sculta_core::cancel::interruptible;
    use sculta_core::mesh::PolyMesh;
    use sculta_core::{deform, features, import, ops, primitives, remesh, uv};
    use sculta_core::{EdgeSelector, FaceSelector};
    let ball = primitives::make_icosphere(1.0, 4, 1);
    let stops = |name: &str, op: &dyn Fn(&PolyMesh)| {
        let expired = Some((std::time::Instant::now(), 0));
        let stopped = interruptible(expired, || op(&ball));
        let reason = stopped.expect_err(name);
        assert!(reason.contains("time limit"), "{name}: {reason}");
    };
    stops("bevel", &|m| {
        let _ = ops::bevel_edges(m, &EdgeSelector::All, 0.001, 2, 2);
    });
    stops("remesh", &|m| drop(remesh::remesh_voxel(m, 0.05, 2)));
    stops("bisect", &|m| {
        let up = sculta_core::math::Vec3::new(0.0, 0.3, 1.0);
        let _ = remesh::bisect_mesh(m, up, 0.1, false, 2);
    });
    stops("subsurf", &|m| drop(ops::subsurf_catmull_clark(m, 1, 2)));
    stops("shell", &|m| drop(ops::shell_solid(m, 0.05, false, 2)));
    stops("solidify", &|m| {
        let _ = deform::solidify_mesh(m, 0.05, -1.0, false, 2);
    });
    stops("decimate", &|m| drop(ops::decimate_mesh(m, 0.3, None, 2)));
    stops("deform", &|m| {
        let _ = deform::deform_simple(m, "twist", 'z', 45.0, 0.5, 0, 2);
    });
    stops("extrude", &|m| {
        let _ = ops::extrude_faces(m, &FaceSelector::All, 0.01, None, 2);
    });
    stops("inset", &|m| {
        let _ = ops::inset_faces(m, &FaceSelector::All, 0.001, 0.0, 2);
    });
    stops("unwrap", &|m| {
        let _ = uv::unwrap_lscm(&mut m.clone(), 45.0, 0.01);
    });
    stops("features", &|m| drop(features::extract_features(m)));
    stops("self-intersection", &|m| {
        // A moved vertex drops the certificate a primitive is born with.
        let m = &mut m.clone();
        m.verts[0].x += 1e-4;
        sculta_core::boolean::has_self_intersections(m);
    });
    stops("invariants", &|m| {
        sculta_core::MeshInvariants::compute(m);
    });
    stops("obj import", &|_| {
        let obj = "v 0 0 0\n".repeat(1000);
        let _ = import::import_mesh_bytes(obj.as_bytes(), "obj");
    });
    stops("revolve", &|_| {
        let profile: Vec<(f64, f64)> = (0..300).map(|i| (1.0, f64::from(i))).collect();
        let _ = primitives::make_revolve(&profile, 32, 2);
    });
    stops("sweep", &|_| {
        let path: Vec<_> = (0..300)
            .map(|i| sculta_core::math::Vec3::new(0.0, 0.0, f64::from(i)))
            .collect();
        let square = [(0.0, 0.0), (0.1, 0.0), (0.1, 0.1), (0.0, 0.1)];
        let _ = primitives::make_sweep(&square, &path, false, 2);
    });
}

/// A stop inside any operation is prompt and rolls back to exactly the state before the script.
#[test]
fn every_long_operation_stops_promptly_and_rolls_back() {
    let after = "keep = m | cut(box(0.5,0.5,3))";
    let export = |s: &mut Scene| {
        eval_script(s, Dialect::Pipe, after).unwrap();
        s.export_scene_glb_bytes(true).unwrap()
    };
    for op in LONG_OPS {
        // `bevel(all)` leaves edges flatter than 2 degrees alone, as all of the finer ball's are.
        let dense = if op.starts_with("bevel") {
            DENSE.replace("subdiv=5", "subdiv=4")
        } else {
            DENSE.to_string()
        };
        let fresh = |s: &mut Scene| eval_script(s, Dialect::Pipe, &dense).map(drop).unwrap();
        let mut untouched = scene(0);
        fresh(&mut untouched);
        let expected = export(&mut untouched);
        let mut s = scene(0);
        fresh(&mut s);
        let revision = s.revision();
        // Long enough to be inside the operation in a release build, not only at its start.
        s.max_eval_ms = 3;
        let start = std::time::Instant::now();
        let err = eval_script(&mut s, Dialect::Pipe, &format!("k = 5\nm = m | {op}"))
            .expect_err("3 ms are not enough");
        let took = start.elapsed();
        assert!(
            err.starts_with("line 2: script exceeds time limit (max_eval_ms=3, observed="),
            "{op}: {err}"
        );
        println!("{op}: stopped after {took:?}");
        assert!(took.as_millis() < 3000, "{op} stopped after {took:?}");
        s.max_eval_ms = 0;
        assert_eq!(s.revision(), revision, "{op}");
        assert!(s.get_scalar("k").is_none(), "{op}");
        assert!(export(&mut s) == expected, "{op} left a trace");
    }
}

/// The error names the line of the running statement, or of the `|` step in a multi-line one.
#[test]
fn a_stop_names_the_running_line() {
    let cancelled = |dialect, src: &str| {
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let mut s = Scene::new();
        sculta_core::cancel::with_flag(flag, || eval_script(&mut s, dialect, src)).unwrap_err()
    };
    let pipe = "# one\n\na = box(1,1,1)";
    assert_eq!(cancelled(Dialect::Pipe, pipe), "line 3: script cancelled");
    let compact = "# one\nbox a 1 1 1";
    assert_eq!(
        cancelled(Dialect::Compact, compact),
        "line 2: script cancelled"
    );

    let mut s = scene(0);
    eval_script(&mut s, Dialect::Pipe, DENSE).unwrap();
    s.max_eval_ms = 100;
    let err = eval_script(&mut s, Dialect::Pipe, "a = m\n  | extrude(all, 0.01)").unwrap_err();
    assert!(
        err.starts_with("line 2: script exceeds time limit"),
        "{err}"
    );
}

/// The bevel swept along a seam of curved surfaces stops at any point of its work, and the part
/// it was given stays as it was.
#[test]
fn a_swept_bevel_stops_promptly_and_rolls_back() {
    let part = "m = cyl(0.5,2,96) | cut(cyl(0.3,3,96) | rot(90,0,0))";
    let fillet = "m = m | bevel(sharp, 0.02, segs=4)";
    let mut s = scene(0);
    eval_script(&mut s, Dialect::Pipe, part).unwrap();
    let before = s.export_scene_glb_bytes(true).unwrap();
    let mut stops = 0;
    for limit in [1, 2, 4, 8, 16, 32, 64, 128] {
        s.max_eval_ms = limit;
        let start = std::time::Instant::now();
        let Err(err) = eval_script(&mut s, Dialect::Pipe, fillet) else {
            break;
        };
        let took = start.elapsed();
        stops += 1;
        assert!(
            err.starts_with("line 1: script exceeds time limit"),
            "{err}"
        );
        assert!(
            took.as_millis() < 3000,
            "limit {limit} stopped after {took:?}"
        );
        assert!(
            s.export_scene_glb_bytes(true).unwrap() == before,
            "limit {limit} left a trace"
        );
    }
    assert!(stops > 0);
}

/// Results reused from the operation cache and operations on a shortcut path count as well: the
/// limit must not depend on what the session ran before.
#[test]
fn cached_and_shortcut_operations_count() {
    let mut s = scene(0);
    let src = "a = sphere(1) | cut(box(1,1,3))";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();
    let limit_of = |s: &mut Scene, src: &str| {
        (1..5000).step_by(50).find(|&n| {
            s.max_work_faces = n;
            eval_script(s, Dialect::Pipe, src).is_ok()
        })
    };
    let again = limit_of(&mut s, src);
    assert!(again.is_some_and(|n| n > 1));
    assert_eq!(again, limit_of(&mut scene(0), src));

    let base = "a = box(1,1,1)";
    let count = |ops: &str| {
        (1..100u64)
            .find(|&n| eval_script(&mut scene(n), Dialect::Pipe, &format!("{base}{ops}")).is_ok())
    };
    let one = count("").unwrap();
    assert_eq!(count(" | move(1,0,0)"), Some(2 * one));
    assert_eq!(count(" | mat(\"m\", color=(1,0,0))"), Some(2 * one));
}
