# Image and blueprint [P1]
Use MASTER_PROMPT.md and SPEC.md. Work only after phase approval. Inspect actual implementation and tests first; cite paths and symbols. Classify existing capabilities and reuse them.

## Scope
Segmentation, calibrated orthographic views, dimension extraction, symmetry, multi-view fitting, silhouette comparison, blueprint generation; optional external vision models.

## Acceptance criteria
Known-scale synthetic fixtures recover dimensions within declared error; conflicting views reported; single unscaled image never claims exact dimensions.

## Execution
1. Identify dependencies and baseline tests; propose minimal changes and explicit non-goals.
2. Add reproducible fixtures for normal, boundary, invalid and unsupported cases.
3. Implement incrementally with versioned contracts and optional dependencies where appropriate.
4. Run actual tests and compare baseline; document commands, failures, limitations and migration.
5. Deliver diff summary, evidence, rollback instructions and remaining work. Stop if blocked; do not silently change requirements.
