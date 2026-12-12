# Technical specification (proposed)
Keep native Rust core deterministic and lightweight; preserve WASM-compatible subset. Optional CAD, vision, simulation and slicer adapters run outside core where appropriate. No mandatory LLM provider. Pipeline: requirements -> plan DAG -> geometry transaction -> inspect -> validate -> bounded repair -> export -> optional slicer/physical test.

DesignSpec: schema_version, units, coordinate convention, components, parameters, hard_constraints, soft_preferences, reference_assets, printer/material profile IDs, uncertainty, provenance. Each dimension has value or null, unit, tolerance, source and confidence. Never infer absolute scale without calibration. Store canonical units internally only after auditing current conventions; explicit conversions at boundaries.

Validation: separate topology, dimensional, assembly, visual, manufacturing and engineering gates. Each returns pass/fail/unknown/not_applicable with evidence. Required unknown blocks release; optional unknown is disclosed. Hard constraints never overridden by weighted scores. Repair is transactional, bounded by iterations/time/tokens, with no-improvement detection and best valid snapshot. Record seeds and backend versions.

Geometry: distinguish mesh from exact B-Rep, preserve semantic IDs where possible, report ambiguous references. Export manifests include units, transforms, format fidelity, checksums and validation state. Project format versioned with migrations.

Security: no arbitrary command interpolation; subprocess argument arrays, allowlists, isolated temp dirs, file size/triangle/time/memory limits, cancellation, safe archive extraction, no secret logging, explicit remote permissions. Review dependency licenses and redistribution obligations.

Architecture decisions to approve: solver/backend selection, plugin ABI vs process boundary, persistence format, remote authentication, UI framework. Do not assume any new crate name is required.
