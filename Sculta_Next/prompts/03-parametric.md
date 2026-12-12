# Parametric CAD [P0]
Use MASTER_PROMPT.md and SPEC.md. Work only after phase approval. Inspect actual implementation and tests first; cite paths and symbols. Classify existing capabilities and reuse them.

## Scope
Sketch constraints, dimensions, expressions, dependency graph, feature history, stable references, regeneration, variants; evaluate SolveSpace or OCCT adapter before adding solver.

## Acceptance criteria
Detect under/over-constrained sketches and cycles; changing width regenerates dependent holes without scaling their diameters; ambiguous topology references fail safely.

## Execution
1. Identify dependencies and baseline tests; propose minimal changes and explicit non-goals.
2. Add reproducible fixtures for normal, boundary, invalid and unsupported cases.
3. Implement incrementally with versioned contracts and optional dependencies where appropriate.
4. Run actual tests and compare baseline; document commands, failures, limitations and migration.
5. Deliver diff summary, evidence, rollback instructions and remaining work. Stop if blocked; do not silently change requirements.
