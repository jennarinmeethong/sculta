# `sculta-cad` — Opt-In Pure-Rust CAD, STEP/NURBS, CNC DFM & Spatial Probing Plugin

`sculta-cad` is an optional companion crate, CLI binary, and stdio MCP server for [Sculta](../../README.md) (mirroring [`sculta-print`](../sculta-print/)). It stays **out of `workspace.default-members`**, so core `sculta`, `sculta-mcp`, and `sculta.wasm` keep zero extra binary weight or token overhead unless you opt in.

Core analytic B-Rep STEP AP214 **export** remains built into `sculta-core` (`sculta eval --out part.step`). `sculta-cad` layers the deeper mechanical engineering & interactive CAD workflows on top:

| Module | Capability |
|---|---|
| `step_import` | Pure-Rust ISO 10303-21 STEP AP203/AP214/AP242 parser, inspector, and analytic importer (`PLANE`, `CYLINDRICAL_SURFACE`, `CONICAL_SURFACE`, `SPHERICAL_SURFACE`, `TOROIDAL_SURFACE`, `B_SPLINE_SURFACE_WITH_KNOTS`, `NEXT_ASSEMBLY_USAGE_OCCURRENCE` trees, and AP214 `COLOUR_RGB` materials), preserving `sculta_core::AnalyticSurface` tags on imported faces. |
| `nurbs` | Rational tensor-product NURBS surface evaluation (Cox-de Boor Algorithm A2.3 basis & first partials), Coons patches, clamped-uniform constructors, and quad/triangle tessellation. |
| `cnc_dfm` | 6 deterministic subtractive CNC machinability checks powered by `sculta-core`'s exact `AnalyticSurface` & feature extraction: `watertight_solid`, `bore_depth_ratio`, `internal_corner_radius`, `thin_wall_chatter`, `standard_drill_size`, and `setup_accessibility` (`3axis`/`5axis`/`lathe`, `alu6061`/`steel304`/`brass360`/`delrin`). |
| `fits` | ISO 286-1/2 hole/shaft tolerance & clearance/transition/interference fit calculator (`1..500 mm`, `IT5..IT11`) plus built-in ISO metric fastener hardware table (`M2`..`M12` clearance holes, tap drills, SHCS counterbores, and hex nut pockets). |
| `params` | Bidirectional parametric schema extraction for `.sculta` scripts (turns top-level scalar declarations + optional `# [min..max, step=s] unit: Label` comments into slider specs, bounded override evaluation, and variant drift diffs). |
| `deps` | Dependency graph of a `.sculta` script without evaluating it: what a parameter affects, names read before they are assigned, and cycles (`a = b + 1`, `b = a + 1`). Library API only. |
| `model` | Parametric model documents (JSON): a script with its sketches, face references and named variants, rebuilt as one unit. |
| `spatial` | Point-at-the-part analytic surface probing (`Plane`, `Cylinder` bore/boss diameter & axis, `Cone`, `Sphere`, `Torus`) and persistent Named Spot anchor verification (`on_surface` / `drifted` / `detached`) across parametric rebuilds. |

---

## Build & Run

```bash
cargo build --release -p sculta-cad
```

### CLI Examples

```bash
# Inspect an external or Sculta-exported STEP assembly without tessellating
sculta-cad inspect-step assembly.step --json

# Import a STEP file into Sculta (preserving analytic surfaces & colors) and render/convert
sculta-cad import-step assembly.step --out preview.png --view quad
# Exits 3 and writes nothing when faces could not be tessellated or a solid is not watertight.
# --no-strict exports anyway and prints the skipped surface kinds as a warning
sculta-cad import-step assembly.step --out preview.png --no-strict

# Run subtractive CNC machinability DFM checks
sculta-cad cnc-check bracket.sculta --machine 3axis --material alu6061

# Compute an ISO 286 hole/shaft fit or look up metric fastener clearance/counterbore dims
sculta-cad fit 20 H7 g6
sculta-cad hardware M4

# Extract parametric slider schema or re-evaluate a .sculta script with bounded overrides
sculta-cad params flange.sculta --json
sculta-cad params flange.sculta --set width=80 --set bore_r=10 --out flange_v2.step

# Rebuild a parametric model document (see below) and export one of its variants
sculta-cad model crates/sculta-cad/examples/plate.json --variant wide --set bore=5 --out plate.step

# Probe the exact analytic surface (plane vs cylindrical bore diameter) at a 3D point
sculta-cad probe bracket.sculta --point 7.9,0,0 --json
```

### Parametric model documents

A JSON document keeps a script together with its sketches, the faces it relies on and its variants. [`examples/plate.json`](examples/plate.json) is a complete one; the main parts are:

```json
{
  "schema_version": "1",
  "script": "plate.sculta",
  "sketches": { "sk": {
    "entities": [ { "kind": "point", "id": "hole", "x": 0, "y": 0 } ],
    "constraints": [
      { "kind": "fix_x", "name": "from_edge", "target": { "entity": "hole" }, "value": "width/2 - edge" },
      { "kind": "fix_y", "name": "middle", "target": { "entity": "hole" }, "value": 0 }
    ]
  } },
  "references": [ { "id": "top", "part": "plate", "expected_normal": [0, 0, 1],
    "anchor": [0, 0, "thick/2"], "anchor_tol": 0.01, "dependent_features": ["boss"] } ],
  "variants": { "wide": { "width": 80 } }
}
```

Use it from the CLI, the `cad_model` MCP tool or Rust:

```bash
sculta-cad model plate.json --json                               # rebuild and check only
sculta-cad model plate.json --variant wide --set bore=5 --out plate.step
```

```rust
let model = sculta_cad::Model::load(Path::new("plate.json"), &[])?;
let build = model.regenerate(Some("wide"), &BTreeMap::new())?;
build.export(Path::new("plate.step"), "iso", 512)?;
```

- The script reads sketch results as scalars named `<sketch>_<entity>_<field>`: `sk_hole_x`, `sk_hole_y`, `_r` for circles, `_w` and `_h` for rectangles.
- Numbers may be expressions. Sketches can use parameters written as plain numbers in the script (`width = 60`); references can use every scalar of the finished scene.
- A conflicting sketch, or a referenced face that is missing, split or ambiguous, is an error. Then there is no scene and no file is written.
- A sketch with free degrees of freedom is allowed, but its result depends on the start values. The CLI prints a warning; elsewhere check `degrees_of_freedom`.
- `--set` and `overrides` are applied on top of the variant, within the bounds the script declares.
- The CLI exits 2 for wrong arguments, unknown parameters or variants and values out of bounds, and 1 when the rebuild fails.
- `script` is relative to the document. With `--root`, the MCP server also checks the document, the script and every file the script loads.

Rebuilds from one `Model`, and `cad_model` calls to one server, reuse unchanged operations. The gain depends on what an edit touches: in `cargo run --release -p sculta-cad --example model_bench`, a housing that takes 51 ms without the cache took 1 to 44 ms (Windows, median of 15 edits). A plate that takes under 1 ms got up to 0.2 ms slower for two of three parameters. The CLI starts a new process each time, so it reuses nothing between runs.

### Opt-In MCP Server (`sculta-cad --mcp`)

Add alongside `sculta-mcp` when doing mechanical CAD / STEP import / CNC DFM work:

```json
{
  "mcpServers": {
    "sculta-cad": {
      "command": "/path/to/sculta-cad",
      "args": ["--mcp"]
    }
  }
}
```

Exposes 9 focused tools: `cad_inspect_step`, `cad_import_step`, `cad_cnc_check`, `cad_iso_fit`, `cad_params`, `cad_probe`, `cad_solve_sketch`, `cad_resolve_workplane`, and `cad_model`.

`cad_params` enforces only the bounds a script declares (`# [20..120]`). For other parameters `min`/`max` are slider suggestions, marked `min_declared: false` / `max_declared: false`. An override that a later line would discard (`w = 10`, then `w = 20`) is an error. When evaluation fails because values need each other, the error shows the cycle, such as `a -> b -> a`.

`cad_solve_sketch` lists constraints that repeat earlier ones in `redundant_constraints`. A sketch that can only be met with a negative radius, width or height is an error, and so is an edge anchor such as `left` on a point or circle.

`cad_resolve_workplane` should be given `anchor_tol` together with `anchor_hint`, a point on the face:

```json
{ "id": "boss_top", "part": "a", "expected_normal": [0, 0, 1],
  "anchor_hint": [0, 0, 3], "anchor_tol": 0.01, "dependent_features": ["boss_hole"] }
```

If no matching face lies within `anchor_tol` of that point, the result is `missing`. Without `anchor_tol` the hint only ranks candidates, so a removed face resolves to the next best one; check `anchor_distance` in the result. Two equal-height bosses count as one `split` face, with or without a tolerance.

`cad_import_step` reports `watertight`, `skipped_faces` and `open_parts` in its result. It still writes a requested output even if the import is incomplete. To check a solid first, omit `out` and verify `watertight` before requesting an export.

When an agent can be steered by untrusted content, add `"--root", "/path/to/workdir"` to `args` (repeatable, or set `SCULTA_MCP_ROOT=DIR[:DIR]`). Every file a tool reads or writes, including `load()` inside scripts, must then resolve (through symlinks and `..`) inside a root; a call that names any other path is refused before anything is written. Without a root the server can read and write anywhere the user can. A blank root, a `--root` with no folder, or a root that is not an existing folder stops the server with exit 2.
