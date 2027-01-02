//! Parametric model documents: a `.sculta` script with its sketches, face references and
//! named variants, rebuilt as one unit.
//!
//! ```json
//! {
//!   "schema_version": "1",
//!   "script": "plate.sculta",
//!   "sketches": { "sk": { "entities": [ ... ], "constraints": [
//!     { "kind": "fix_x", "name": "edge", "target": { "entity": "hole" }, "value": "width/2 - edge" }
//!   ] } },
//!   "references": [ { "id": "top", "part": "plate", "expected_normal": [0, 0, 1],
//!     "anchor": [0, 0, "thick/2"], "anchor_tol": 0.01 } ],
//!   "variants": { "wide": { "width": 80 } }
//! }
//! ```
//!
//! A rebuild applies the parameters, solves the sketches, gives their results to the script as
//! scalars such as `sk_hole_x`, runs the whole script and checks every reference. Any failure
//! returns an error and no scene. Numbers may be written as Sculta-Pipe expressions: sketches
//! see the script's parameters, references also see every scalar of the finished scene.

use crate::deps::{analyze_dependencies, DependencyReport};
use crate::params::{apply_param_overrides, eval_explaining_cycles, ParamSchema};
use crate::sketch_solver::{
    solve_sketch, SketchEntity, SketchSolveResult, SketchSpec, SketchStatus,
};
use crate::workplane::{
    resolve_face_reference, FaceReference, ReferenceResolution, ReferenceStatus,
};
use crate::{CadError, Result};
use sculta_core::fs_roots::check_inside_roots;
use sculta_core::Scene;
use sculta_lang::analysis::{statements, ReadKind};
use sculta_lang::{eval_script, Dialect};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The only document version this build reads.
pub const MODEL_SCHEMA_VERSION: &str = "1";

/// Limit for the document and for its script, the same as for `include(...)`.
const MAX_TEXT_BYTES: u64 = 2 * 1024 * 1024;
/// Meshes kept between rebuilds, the same as in `sculta-mcp`.
pub(crate) const OP_CACHE_BYTES: usize = 32 << 20;
/// Sketch fields that accept an expression.
const NUMBER_FIELDS: &[&str] = &[
    "x", "y", "r", "cx", "cy", "w", "h", "value", "axis_x", "axis_y",
];

type Scalars = BTreeMap<String, f64>;

/// A number, or a Sculta-Pipe expression that gives one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Number {
    Value(f64),
    Expr(String),
}

/// A planar face that must still exist after every rebuild.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelReference {
    pub id: String,
    pub part: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_normal: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_tol_deg: Option<f64>,
    /// Point on the face.
    pub anchor: [Number; 3],
    /// Farthest the face may lie from `anchor`.
    pub anchor_tol: Number,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_axis_hint: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependent_features: Vec<String>,
}

/// The JSON document. See the [module documentation](self) for the format.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelDocument {
    pub schema_version: String,
    /// Path of the `.sculta` script, relative to the document.
    pub script: String,
    /// Sketches in the form of [`SketchSpec`], with expressions allowed for numbers.
    #[serde(default)]
    pub sketches: BTreeMap<String, Value>,
    #[serde(default)]
    pub references: Vec<ModelReference>,
    /// Named sets of parameter values.
    #[serde(default)]
    pub variants: BTreeMap<String, Scalars>,
}

/// A checked document with its script, ready to rebuild.
#[derive(Debug, Clone)]
pub struct Model {
    document: ModelDocument,
    script: String,
    script_dir: Option<PathBuf>,
    roots: Vec<PathBuf>,
    /// Empty scene that owns the operation cache shared by all rebuilds.
    base: Scene,
}

/// One rebuild as asked for by the `cad_model` tool or `sculta-cad model`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRequest {
    /// Path of the document.
    pub input: String,
    pub variant: Option<String>,
    pub overrides: Option<Scalars>,
    /// File to export to.
    pub out: Option<String>,
    pub view: Option<String>,
    pub size: Option<usize>,
}

/// A successful rebuild.
#[derive(Debug, Clone)]
pub struct ModelBuild {
    pub scene: Scene,
    pub params: ParamSchema,
    /// The script that ran, with parameter values in place.
    pub script: String,
    pub sketches: BTreeMap<String, SketchSolveResult>,
    /// Scalars the sketches gave to the script.
    pub sketch_scalars: Scalars,
    pub references: Vec<ReferenceResolution>,
}

fn invalid(message: impl Into<String>) -> CadError {
    CadError::InvalidModel(message.into())
}

fn is_ident(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn read_text(path: &Path, roots: &[PathBuf], what: &str) -> Result<String> {
    use std::io::Read;
    let shown = path.display();
    check_inside_roots(roots, &path.to_string_lossy(), what).map_err(invalid)?;
    let file =
        std::fs::File::open(path).map_err(|e| invalid(format!("cannot read '{shown}': {e}")))?;
    let mut text = String::new();
    file.take(MAX_TEXT_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| invalid(format!("cannot read '{shown}': {e}")))?;
    if text.len() as u64 > MAX_TEXT_BYTES {
        return Err(invalid(format!(
            "'{shown}' is larger than {MAX_TEXT_BYTES} bytes"
        )));
    }
    Ok(text)
}

impl Model {
    /// Read a document and its script. The document, the script and every file the script loads
    /// must be under `roots` (empty = unrestricted).
    pub fn load(path: &Path, roots: &[PathBuf]) -> Result<Self> {
        let json = read_text(path, roots, "model document")?;
        let document = parse_document(&json)?;
        let script_path = path
            .parent()
            .unwrap_or(Path::new(""))
            .join(&document.script);
        let script = read_text(&script_path, roots, "model script")?;
        let dir = script_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf);
        Self::build(document, script, dir, roots)
    }

    /// Use a document with the script text given directly instead of read from its path.
    pub fn from_text(json: &str, script: &str, roots: &[PathBuf]) -> Result<Self> {
        Self::build(parse_document(json)?, script.to_string(), None, roots)
    }

    fn build(
        document: ModelDocument,
        script: String,
        script_dir: Option<PathBuf>,
        roots: &[PathBuf],
    ) -> Result<Self> {
        let mut ids = BTreeSet::new();
        for r in &document.references {
            if !ids.insert(&r.id) {
                return Err(invalid(format!("duplicate reference id '{}'", r.id)));
            }
        }
        if let Some(name) = document.sketches.keys().find(|n| !is_ident(n)) {
            return Err(invalid(format!(
                "sketch name '{name}' must be letters, digits and '_', starting with a letter"
            )));
        }
        // A variant that names an unknown parameter should fail now, not when it is first used.
        for (name, values) in &document.variants {
            apply_param_overrides(&script, values, true)
                .map_err(|e| invalid(format!("variant '{name}': {e}")))?;
        }
        let mut base = Scene::new();
        base.enable_op_cache(OP_CACHE_BYTES);
        Ok(Self {
            document,
            script,
            script_dir,
            roots: roots.to_vec(),
            base,
        })
    }

    /// Keep cached operations in `owner` instead, so that they outlive this model.
    /// `owner` must have an operation cache; without one, rebuilds are not cached.
    pub fn with_cache_of(mut self, owner: &Scene) -> Self {
        self.base = owner.fresh_with_same_cache();
        self
    }

    pub fn document(&self) -> &ModelDocument {
        &self.document
    }

    /// Rebuild with the values of `variant`, if given, and then `overrides` on top.
    ///
    /// Bounds declared in the script are enforced. The model itself never changes, so a failed
    /// rebuild leaves earlier results and later rebuilds unaffected.
    pub fn regenerate(&self, variant: Option<&str>, overrides: &Scalars) -> Result<ModelBuild> {
        let mut values = match variant {
            None => Scalars::new(),
            Some(name) => self.document.variants.get(name).cloned().ok_or_else(|| {
                let known: Vec<&str> = self.document.variants.keys().map(String::as_str).collect();
                CadError::InvalidOption(format!(
                    "unknown variant '{name}' (available: {})",
                    if known.is_empty() {
                        "none".into()
                    } else {
                        known.join(", ")
                    }
                ))
            })?,
        };
        values.extend(overrides.iter().map(|(k, v)| (k.clone(), *v)));
        let (params, script) = apply_param_overrides(&self.script, &values, true)?;
        let graph = analyze_dependencies(&script).map_err(CadError::Lang)?;

        let (sketches, sketch_scalars) = self.solve_sketches(&params, &graph)?;
        let mut scene = self.base.fresh_with_same_cache();
        scene.set_fs_import_roots(self.roots.clone());
        scene.set_script_dir(self.script_dir.clone());
        for (name, value) in &sketch_scalars {
            scene.set_scalar(name.clone(), *value);
        }
        eval_explaining_cycles(&mut scene, &script)?;
        let references = self.check_references(&scene)?;
        Ok(ModelBuild {
            scene,
            params,
            script,
            sketches,
            sketch_scalars,
            references,
        })
    }

    fn solve_sketches(
        &self,
        params: &ParamSchema,
        graph: &DependencyReport,
    ) -> Result<(BTreeMap<String, SketchSolveResult>, Scalars)> {
        let known: Scalars = params
            .params
            .iter()
            .map(|p| (p.name.clone(), p.value))
            .collect();
        let assigned = |name: &str| {
            let hits = graph
                .statements
                .iter()
                .filter(|s| s.name.as_deref() == Some(name));
            hits.map(|s| s.line).collect::<Vec<_>>()
        };
        // A parameter that the script changes later has no single value to give a sketch.
        let env = |name: &str| {
            match assigned(name)[..] {
            [first, second, ..] if known.contains_key(name) => Err(format!(
                "'{name}' is assigned at line {first} and again at line {second}, so a sketch cannot use it"
            )),
            _ => Ok(()),
        }
        };
        let mut results = BTreeMap::new();
        let mut scalars = Scalars::new();
        for (name, raw) in &self.document.sketches {
            let fail = |e: String| invalid(format!("sketch '{name}': {e}"));
            let spec = sketch_spec(raw, &|expr| evaluate(expr, &known, &env)).map_err(fail)?;
            let solved = solve_sketch(&spec).map_err(|e| fail(e.to_string()))?;
            if solved.status == SketchStatus::Conflicting || !solved.converged {
                return Err(fail(format!(
                    "constraints cannot all be met: {}",
                    solved.conflicting_constraints.join(", ")
                )));
            }
            for (key, value) in solved.entities.iter().flat_map(entity_values) {
                let scalar = format!("{name}_{key}");
                if !is_ident(&scalar) {
                    return Err(fail(format!(
                        "'{scalar}' is not a usable name; entity ids must be letters, digits and '_'"
                    )));
                }
                if let Some(line) = assigned(&scalar).first() {
                    return Err(fail(format!(
                        "the script assigns '{scalar}' at line {line}, which would replace the sketch result"
                    )));
                }
                if scalars.insert(scalar.clone(), value).is_some() {
                    return Err(fail(format!(
                        "two sketch results are both named '{scalar}'"
                    )));
                }
            }
            results.insert(name.clone(), solved);
        }
        Ok((results, scalars))
    }

    fn check_references(&self, scene: &Scene) -> Result<Vec<ReferenceResolution>> {
        let mut out = Vec::new();
        for r in &self.document.references {
            let fail = |e: String| invalid(format!("reference '{}': {e}", r.id));
            let number = |n: &Number| match n {
                Number::Value(v) => Ok(*v),
                Number::Expr(e) => evaluate(e, scene.scalars(), &|_| Ok(())).map_err(fail),
            };
            let [x, y, z] = &r.anchor;
            let tol = number(&r.anchor_tol)?;
            if tol < 0.0 {
                return Err(fail(format!("anchor_tol must not be negative, got {tol}")));
            }
            let reference = FaceReference {
                id: r.id.clone(),
                part: r.part.clone(),
                face_tag: r.face_tag.clone(),
                expected_normal: r.expected_normal,
                normal_tol_deg: r.normal_tol_deg.unwrap_or(30.0),
                anchor_hint: Some([number(x)?, number(y)?, number(z)?]),
                anchor_tol: Some(tol),
                edge_axis_hint: r.edge_axis_hint,
                dependent_features: r.dependent_features.clone(),
            };
            let result = resolve_face_reference(scene, &reference);
            let (kind, message) = match &result {
                ReferenceStatus::Resolved { .. } => {
                    out.push(ReferenceResolution {
                        reference_id: r.id.clone(),
                        result,
                    });
                    continue;
                }
                ReferenceStatus::Missing { message, .. } => ("missing", message),
                ReferenceStatus::Split { message, .. } => ("split", message),
                ReferenceStatus::Ambiguous { message, .. } => ("ambiguous", message),
            };
            let features = match r.dependent_features.join(", ") {
                f if f.is_empty() => f,
                f => format!("; needed by {f}"),
            };
            return Err(invalid(format!("face is {kind}: {message}{features}")));
        }
        Ok(out)
    }
}

impl ModelRequest {
    /// Rebuild, export if asked, and describe the result as JSON. Every file read or written
    /// must be under `roots` (empty = unrestricted). Operations are cached in `cache`.
    pub fn run(&self, roots: &[PathBuf], cache: &Scene) -> Result<Value> {
        if let Some(out) = &self.out {
            check_inside_roots(roots, out, "output path").map_err(invalid)?;
        }
        let model = Model::load(Path::new(&self.input), roots)?.with_cache_of(cache);
        let none = Scalars::new();
        let overrides = self.overrides.as_ref().unwrap_or(&none);
        let build = model.regenerate(self.variant.as_deref(), overrides)?;
        let mut report = build.report();
        report["variants"] = model.document.variants.keys().cloned().collect();
        report["exported"] = match &self.out {
            None => Value::Null,
            Some(out) => {
                let view = self.view.as_deref().unwrap_or("iso");
                let bytes = build.export(Path::new(out), view, self.size.unwrap_or(512))?;
                json!({ "out": out, "bytes": bytes })
            }
        };
        Ok(report)
    }
}

impl ModelBuild {
    /// The rebuild as JSON, without geometry.
    pub fn report(&self) -> Value {
        let sketch = |s: &SketchSolveResult| {
            json!({
                "degrees_of_freedom": s.degrees_of_freedom,
                "redundant_constraints": s.redundant_constraints,
                "reference_dimensions": s.reference_dimensions,
            })
        };
        let mut references = json!(self.references);
        for reference in references.as_array_mut().into_iter().flatten() {
            if let Some(plane) = reference["result"]["workplane"].as_object_mut() {
                // Long, and only useful together with the mesh.
                plane.remove("face_indices");
            }
        }
        let sketches: BTreeMap<_, _> = self.sketches.iter().map(|(k, s)| (k, sketch(s))).collect();
        json!({
            "schema": self.params,
            "parts": self.scene.part_names(),
            "sketches": sketches,
            "sketch_scalars": self.sketch_scalars,
            "references": references,
        })
    }

    /// Export the scene like [`crate::export_scene_to_path`], replacing `out` only once the new
    /// file is complete. Returns the number of bytes written.
    pub fn export(&self, out: &Path, view: &str, size: usize) -> Result<usize> {
        let name = out
            .file_name()
            .ok_or_else(|| CadError::Export(format!("'{}' has no file name", out.display())))?;
        // Same folder, so that the rename cannot cross drives; same file name, because some
        // formats store it.
        let dir = tempfile_dir(out.parent().unwrap_or(Path::new("")))?;
        let temp = dir.join(name);
        let written = crate::export_scene_to_path(&self.scene, &temp, view, size)
            .and_then(|n| Ok(std::fs::rename(&temp, out).map(|()| n)?));
        if written.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        let _ = std::fs::remove_dir(&dir);
        written
    }
}

/// Create a new empty folder in `parent`.
fn tempfile_dir(parent: &Path) -> Result<PathBuf> {
    let pid = std::process::id();
    let mut n = 0u32;
    loop {
        let dir = parent.join(format!(".sculta-{pid}-{n}"));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 1000 => n += 1,
            Err(e) => return Err(e.into()),
        }
    }
}

fn parse_document(json: &str) -> Result<ModelDocument> {
    let json = json.strip_prefix('\u{feff}').unwrap_or(json);
    let value: Value =
        serde_json::from_str(json).map_err(|e| invalid(format!("not valid JSON: {e}")))?;
    // Check the version first: other versions may have other fields.
    match value.get("schema_version") {
        Some(Value::String(v)) if v == MODEL_SCHEMA_VERSION => {}
        found => {
            return Err(invalid(format!(
                "schema_version must be \"{MODEL_SCHEMA_VERSION}\", got {}",
                found.unwrap_or(&Value::Null)
            )))
        }
    }
    serde_json::from_value(value).map_err(|e| invalid(e.to_string()))
}

/// Turn a sketch with expressions into the solver's input.
fn sketch_spec(
    raw: &Value,
    number: &dyn Fn(&str) -> std::result::Result<f64, String>,
) -> std::result::Result<SketchSpec, String> {
    let mut value = raw.clone();
    fill_numbers(&mut value, number)?;
    let spec: SketchSpec = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
    // The solver's types ignore fields they do not know, which would hide a misspelled option.
    let kept = serde_json::to_value(&spec).map_err(|e| e.to_string())?;
    match dropped_field(&value, &kept) {
        Some(field) => Err(format!("unknown field '{field}'")),
        None => Ok(spec),
    }
}

fn fill_numbers(
    value: &mut Value,
    number: &dyn Fn(&str) -> std::result::Result<f64, String>,
) -> std::result::Result<(), String> {
    match value {
        Value::Array(items) => items.iter_mut().try_for_each(|v| fill_numbers(v, number)),
        Value::Object(map) => map.iter_mut().try_for_each(|(key, v)| match v {
            Value::String(expr) if NUMBER_FIELDS.contains(&key.as_str()) => {
                *v = number(expr)?.into();
                Ok(())
            }
            v => fill_numbers(v, number),
        }),
        _ => Ok(()),
    }
}

/// First object key of `given` that `kept` lacks.
fn dropped_field<'a>(given: &'a Value, kept: &Value) -> Option<&'a str> {
    match (given, kept) {
        (Value::Object(a), Value::Object(b)) => a.iter().find_map(|(key, v)| match b.get(key) {
            Some(k) => dropped_field(v, k),
            None => Some(key.as_str()),
        }),
        (Value::Array(a), Value::Array(b)) => {
            a.iter().zip(b).find_map(|(x, y)| dropped_field(x, y))
        }
        _ => None,
    }
}

fn entity_values(entity: &SketchEntity) -> Vec<(String, f64)> {
    let fields = match entity {
        SketchEntity::Point { x, y, .. } => vec![("x", *x), ("y", *y)],
        SketchEntity::Circle { x, y, r, .. } => vec![("x", *x), ("y", *y), ("r", *r)],
        SketchEntity::Rect { cx, cy, w, h, .. } => {
            vec![("x", *cx), ("y", *cy), ("w", *w), ("h", *h)]
        }
    };
    let named = |(field, value)| (format!("{}_{field}", entity.id()), value);
    fields.into_iter().map(named).collect()
}

/// Evaluate one expression with `known` as its variables. `check` may refuse a name it uses.
fn evaluate(
    expr: &str,
    known: &Scalars,
    check: &dyn Fn(&str) -> std::result::Result<(), String>,
) -> std::result::Result<f64, String> {
    const RESULT: &str = "expression_result";
    let fail = |e: String| format!("expression \"{expr}\": {e}");
    let script = format!("{RESULT} = {expr}");
    let parsed = statements(&script).map_err(fail)?;
    let [statement] = &parsed[..] else {
        return Err(fail("must be a single expression".into()));
    };
    if !statement.now.effects.is_empty() {
        return Err(fail("must not change or read the scene".into()));
    }
    for read in &statement.now.reads {
        if read.kind == ReadKind::Value {
            check(&read.name).map_err(fail)?;
        }
    }
    let mut scene = Scene::new();
    scene.allow_fs_import = false;
    for (name, value) in known.iter().filter(|(n, _)| *n != RESULT) {
        scene.set_scalar(name.clone(), *value);
    }
    eval_script(&mut scene, Dialect::Pipe, &script).map_err(|e| {
        let names: Vec<&str> = known.keys().map(String::as_str).collect();
        fail(format!("{e} (available: {})", names.join(", ")))
    })?;
    scene
        .get_scalar(RESULT)
        .filter(|v| v.is_finite())
        .ok_or_else(|| fail("does not give a number".into()))
}
