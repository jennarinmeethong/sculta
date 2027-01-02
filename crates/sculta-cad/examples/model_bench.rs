//! Time of a parametric rebuild with and without the shared operation cache:
//! `cargo run --release -p sculta-cad --example model_bench`
//!
//! Every edit is also compared with a plain evaluation; a difference stops the run.

use sculta_cad::Model;
use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};
use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;
use std::time::Instant;

const ROUNDS: u32 = 15;

/// A housing with many cuts and rounded edges, and an independent lid and knob.
const HOUSING: &str = "\
width = 120
wall = 3
bore = 4
lid = 3
knob = 6
body = box(width, 80, 30, at=(0, 0, 15)) | bevel(vertical, 6, segs=6)
body = body | cut(box(width - 2*wall, 80 - 2*wall, 30, at=(0, 0, 15 + wall)))
body = body | cut(cyl(bore/2, 20, segs=24), at=[(x*14 - 42, y*14 - 21, 0) for x in range(7) for y in range(4)])
top = box(width, 80, lid, at=(0, 0, 40)) | bevel(vertical, 6, segs=6)
top = top | cut(cyl(3, 20, segs=48, at=(0, 0, 40)))
grip = cyl(knob, 12, segs=48, at=(0, 0, 60)) | smooth_add(sphere(knob, segs=32, at=(0, 0, 66)), 1.5)
";

/// The same rebuild without any cache.
fn plain(script: &str, sketch_scalars: &BTreeMap<String, f64>) -> Result<Scene, Box<dyn Error>> {
    let mut scene = Scene::new();
    for (name, value) in sketch_scalars {
        scene.set_scalar(name.clone(), *value);
    }
    eval_script(&mut scene, Dialect::Pipe, script)?;
    Ok(scene)
}

fn geometry(scene: &Scene) -> Vec<String> {
    let parts = scene.part_names();
    let mesh = |name: &String| format!("{name} {:?}", scene.get_part(name));
    parts.iter().map(mesh).collect()
}

fn median(mut ms: Vec<f64>) -> f64 {
    ms.sort_by(f64::total_cmp);
    ms[ms.len() / 2]
}

fn main() -> Result<(), Box<dyn Error>> {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/plate.json");
    let housing = r#"{ "schema_version": "1", "script": "housing.sculta" }"#;
    let models = [
        (
            "plate",
            Model::load(&example, &[])?,
            vec!["width", "bore", "rib"],
        ),
        (
            "housing",
            Model::from_text(housing, HOUSING, &[])?,
            vec!["width", "bore", "lid", "knob"],
        ),
    ];
    println!("| model | edited | no cache (ms) | cached (ms) | ratio |");
    println!("|---|---|---:|---:|---:|");
    for (name, model, params) in models {
        let start = model.regenerate(None, &BTreeMap::new())?;
        for param in params {
            let value = start.params.params.iter().find(|p| p.name == param);
            let value = value.ok_or("unknown parameter")?.value;
            let (mut without, mut with) = (Vec::new(), Vec::new());
            for round in 1..=ROUNDS {
                // A new value every time: only work that does not depend on it can be reused.
                let edit = BTreeMap::from([(param.to_string(), value + f64::from(round) * 0.01)]);
                let clock = Instant::now();
                let build = model.regenerate(None, &edit)?;
                with.push(clock.elapsed().as_secs_f64() * 1e3);
                let clock = Instant::now();
                let scene = plain(&build.script, &build.sketch_scalars)?;
                without.push(clock.elapsed().as_secs_f64() * 1e3);
                if geometry(&scene) != geometry(&build.scene) {
                    return Err(format!("{name}, {param}: cached geometry differs").into());
                }
            }
            let (without, with) = (median(without), median(with));
            println!(
                "| {name} | {param} | {without:.2} | {with:.2} | {:.1}x |",
                without / with
            );
        }
    }
    Ok(())
}
