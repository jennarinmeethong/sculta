# Manufacturing [P1]
Use MASTER_PROMPT.md and SPEC.md. Work only after phase approval. Inspect actual implementation and tests first; cite paths and symbols. Classify existing capabilities and reuse them.

## Scope
Extend existing sculta-print; printer/material/nozzle profiles; wall, bridge, overhang, shrinkage, orientation, support, multicolor, packing, cost; slicer adapters.

## Acceptance criteria
Build volume and thin wall fixtures detected; unknown profiles flagged; distinguish estimates from actual slicer output; never claim print success without physical evidence.

## Execution
1. Identify dependencies and baseline tests; propose minimal changes and explicit non-goals.
2. Add reproducible fixtures for normal, boundary, invalid and unsupported cases.
3. Implement incrementally with versioned contracts and optional dependencies where appropriate.
4. Run actual tests and compare baseline; document commands, failures, limitations and migration.
5. Deliver diff summary, evidence, rollback instructions and remaining work. Stop if blocked; do not silently change requirements.
