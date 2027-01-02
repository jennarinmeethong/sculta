//! `sculta-cad model` and the `cad_model` tool: same results, file access and failures.

use sculta_cad::mcp;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A folder holding a copy of the example model, removed at the end of the test.
struct Work(PathBuf);

impl Work {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("model_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("folder");
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        for file in ["plate.json", "plate.sculta"] {
            std::fs::copy(examples.join(file), dir.join(file)).expect("copy example");
        }
        Self(dir)
    }
    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
    fn write(&self, name: &str, text: &str) -> String {
        std::fs::write(self.0.join(name), text).expect("write");
        self.path(name)
    }
    /// The example document with one change.
    fn edited(&self, name: &str, edit: impl Fn(&mut Value)) -> String {
        let text = std::fs::read_to_string(self.0.join("plate.json")).expect("example");
        let mut doc: Value = serde_json::from_str(&text).expect("json");
        edit(&mut doc);
        self.write(name, &doc.to_string())
    }
    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .expect("folder")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sculta-cad"))
        .arg("model")
        .args(args)
        .output()
        .expect("run sculta-cad")
}

fn cli_json(args: &[&str]) -> Value {
    let out = cli(&[args, &["--json"]].concat());
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    serde_json::from_slice(&out.stdout).expect("json")
}

/// Exit code and message of a run that must fail.
fn cli_error(args: &[&str]) -> (i32, String) {
    let out = cli(args);
    assert!(out.stdout.is_empty(), "a failed run prints no result");
    let text = String::from_utf8_lossy(&out.stderr).into_owned();
    (out.status.code().expect("exit code"), text)
}

fn tool(args: Value, roots: &[PathBuf]) -> Result<Value, String> {
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "cad_model", "arguments": args } });
    let response = mcp::handle_request_with_roots(&request, roots).expect("response");
    let text = response["result"]["content"][0]["text"]
        .as_str()
        .expect("text");
    let value: Value = serde_json::from_str(text).expect("json");
    match response["result"]["isError"].as_bool() {
        Some(false) => Ok(value),
        _ => Err(value["error"].as_str().expect("error").to_string()),
    }
}

#[test]
fn cli_and_mcp_give_the_same_result_and_file() {
    let work = Work::new("same");
    let doc = work.path("plate.json");
    let plain = cli_json(&[&doc]);
    for _ in 0..8 {
        assert_eq!(plain, tool(json!({ "input": doc }), &[]).expect("tool"));
    }
    assert_eq!(plain["parts"], json!(["plate", "rail"]));
    assert_eq!(plain["variants"], json!(["thin", "wide"]));
    assert_eq!(plain["sketches"]["sk"]["degrees_of_freedom"], 0);
    assert_eq!(plain["references"][0]["result"]["status"], "resolved");
    assert_eq!(plain["exported"], Value::Null);
    assert!((plain["sketch_scalars"]["sk_right_x"].as_f64().expect("x") - 22.0).abs() < 1e-6);

    for ext in ["step", "glb", "stl", "png"] {
        let (a, b) = (
            work.path(&format!("a/p.{ext}")),
            work.path(&format!("b/p.{ext}")),
        );
        for dir in ["a", "b"] {
            std::fs::create_dir_all(work.0.join(dir)).expect("folder");
        }
        let mut one = cli_json(&[
            &doc,
            "--variant",
            "wide",
            "--set",
            "bore=6",
            "--set",
            "thick=5",
            "--out",
            &a,
            "--view",
            "top",
            "--size",
            "96",
        ]);
        let mut two = tool(
            json!({ "input": doc, "variant": "wide", "overrides": { "bore": 6, "thick": 5 },
                "out": b, "view": "top", "size": 96 }),
            &[],
        )
        .expect("tool");
        assert_eq!(one["exported"]["out"], a);
        one["exported"]["out"] = Value::Null;
        two["exported"]["out"] = Value::Null;
        assert_eq!(one, two, "{ext}");
        assert!((one["sketch_scalars"]["sk_right_x"].as_f64().expect("x") - 32.0).abs() < 1e-6);
        let (a, b) = (std::fs::read(a).expect("a"), std::fs::read(b).expect("b"));
        assert_eq!(one["exported"]["bytes"], a.len());
        assert!(a == b, "{ext} files differ");
    }
}

#[test]
fn every_export_format_works_through_the_temporary_folder() {
    let work = Work::new("formats");
    let doc = work.path("plate.json");
    for ext in [
        "glb", "gltf", "step", "stp", "3mf", "stl", "obj", "ply", "off", "usda", "usdz", "dae",
        "amf", "x3d", "wrl", "vox", "dxf", "svg", "png",
    ] {
        let out = work.path(&format!("p.{ext}"));
        tool(json!({ "input": doc, "out": out, "size": 64 }), &[]).expect(ext);
        assert!(std::fs::metadata(&out).expect(ext).len() > 0);
    }
    assert!(!work.files().iter().any(|f| f.starts_with(".sculta")));
}

#[test]
fn failures_write_nothing_and_have_exit_codes() {
    let work = Work::new("fail");
    let doc = work.path("plate.json");
    let out = work.write("out.step", "previous");
    let lost = work.edited("lost.json", |d| {
        d["references"][0]["anchor"][2] = json!("thick + 1")
    });
    let clash = work.edited("clash.json", |d| {
        let extra = json!({ "kind": "fix_y", "name": "higher", "target": { "entity": "left" }, "value": 3 });
        d["sketches"]["sk"]["constraints"].as_array_mut().expect("array").push(extra);
    });
    let files = work.files();
    for (args, code, why) in [
        (vec![lost.as_str()], 1, "missing"),
        (vec![clash.as_str()], 1, "higher"),
        (vec![doc.as_str(), "--set", "width=900"], 2, "exceeds max"),
        (vec![doc.as_str(), "--set", "widht=70"], 2, "widht"),
        (vec![doc.as_str(), "--variant", "wied"], 2, "thin, wide"),
    ] {
        let (got, text) = cli_error(&[&args[..], &["--out", &out]].concat());
        assert_eq!(got, code, "{text}");
        assert!(text.contains(why), "{text}");
        assert_eq!(std::fs::read_to_string(&out).expect("out"), "previous");
        assert_eq!(work.files(), files);
    }
    let err = tool(json!({ "input": lost, "out": out }), &[]).expect_err("lost face");
    assert!(err.contains("missing") && err.contains("rail"), "{err}");
    assert_eq!(std::fs::read_to_string(&out).expect("out"), "previous");
}

#[test]
fn wrong_arguments_are_refused_instead_of_ignored() {
    let work = Work::new("args");
    let doc = work.path("plate.json");
    for (args, why) in [
        (json!({}), "input"),
        (json!({ "input": doc, "variant": 5 }), "string"),
        (json!({ "input": doc, "varaint": "wide" }), "varaint"),
        (
            json!({ "input": doc, "overrides": { "width": "80" } }),
            "f64",
        ),
        (json!({ "input": doc, "out": 5 }), "string"),
    ] {
        let err = tool(args, &[]).expect_err(why);
        assert!(err.contains(why), "{why}: {err}");
    }
    let null = json!({ "input": doc, "variant": null, "overrides": null, "out": null });
    assert!(tool(null, &[]).is_ok());
    for args in [
        vec![],
        vec![doc.as_str(), "--set", "width"],
        vec![doc.as_str(), "--set", "width=wide"],
        vec![doc.as_str(), "--variant"],
        vec![doc.as_str(), "--colour"],
        vec![doc.as_str(), "second.json"],
    ] {
        assert_eq!(cli_error(&args).0, 2, "{args:?}");
    }
}

#[test]
fn underconstrained_sketch_is_a_warning() {
    let work = Work::new("free");
    let doc = work.edited("free.json", |d| {
        d["sketches"]["sk"]["constraints"]
            .as_array_mut()
            .expect("array")
            .pop();
    });
    let out = cli(&[&doc]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(
        text.contains("sketch 'sk'") && text.contains("1 free"),
        "{text}"
    );
}

#[test]
fn roots_cover_the_document_its_script_includes_and_the_output() {
    let work = Work::new("roots");
    let root = work.0.join("root");
    std::fs::create_dir_all(&root).expect("root");
    for file in ["plate.json", "plate.sculta"] {
        std::fs::copy(work.0.join(file), root.join(file)).expect("copy");
    }
    let roots = [root.canonicalize().expect("root")];
    let absolute = json!(work.path("plate.sculta"));
    work.edited("root/up.json", |d| d["script"] = json!("../plate.sculta"));
    work.edited("root/absolute.json", |d| d["script"] = absolute.clone());
    let bare = |script: &str| json!({ "schema_version": "1", "script": script });
    work.edited("root/include.json", |d| *d = bare("include.sculta"));
    work.write("root/include.sculta", "include(\"../plate.sculta\")\n");
    let load = format!("plate = load({absolute})\n");
    work.edited("root/load.json", |d| *d = bare("load.sculta"));
    work.write("root/load.sculta", &load);
    let before = work.files();
    let refused = [
        json!({ "input": work.path("plate.json") }),
        json!({ "input": work.path("root/up.json") }),
        json!({ "input": work.path("root/absolute.json") }),
        json!({ "input": work.path("root/include.json") }),
        json!({ "input": work.path("root/load.json") }),
        json!({ "input": work.path("root/plate.json"), "out": work.path("leak.glb") }),
        json!({ "input": work.path("root/plate.json"), "out": work.path("root/../leak.glb") }),
    ];
    for args in refused {
        let err = tool(args.clone(), &roots).expect_err("outside");
        assert!(err.contains("outside the allowed"), "{args}: {err}");
    }
    assert_eq!(work.files(), before);
    let inside = json!({ "input": work.path("root/plate.json"), "out": work.path("root/ok.glb") });
    tool(inside, &roots).expect("inside the root");
}

#[test]
fn a_changed_script_or_document_is_read_again() {
    let work = Work::new("reread");
    let doc = work.path("plate.json");
    let top = |v: &Value| {
        let z = v["references"][0]["result"]["workplane"]["origin"][2].as_f64();
        (z.expect("z") * 1e6).round() / 1e6
    };
    assert_eq!(
        top(&tool(json!({ "input": doc }), &[]).expect("first")),
        6.0
    );
    let script = std::fs::read_to_string(work.path("plate.sculta")).expect("script");
    work.write("plate.sculta", &script.replace("thick = 6", "thick = 9"));
    assert_eq!(
        top(&tool(json!({ "input": doc }), &[]).expect("second")),
        9.0
    );
}
