# Files and projects [P1]
Use MASTER_PROMPT.md and SPEC.md. Work only after phase approval. Inspect actual implementation and tests first; cite paths and symbols. Classify existing capabilities and reuse them.

## Scope
Audit import/export STL OBJ 3MF STEP GLB SVG BLEND bridge; project manifest, history, dependency versions, technical reports; explicit format fidelity.

## Acceptance criteria
Round-trip tests where supported; STL units explicit; STEP analytic vs faceted status reported; do not promise editable Blender or CAD history when unavailable.

## Execution
1. Identify dependencies and baseline tests; propose minimal changes and explicit non-goals.
2. Add reproducible fixtures for normal, boundary, invalid and unsupported cases.
3. Implement incrementally with versioned contracts and optional dependencies where appropriate.
4. Run actual tests and compare baseline; document commands, failures, limitations and migration.
5. Deliver diff summary, evidence, rollback instructions and remaining work. Stop if blocked; do not silently change requirements.
