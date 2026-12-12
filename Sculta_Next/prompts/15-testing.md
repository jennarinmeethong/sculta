# Testing and security [P0]
Use MASTER_PROMPT.md and SPEC.md. Work only after phase approval. Inspect actual implementation and tests first; cite paths and symbols. Classify existing capabilities and reuse them.

## Scope
Unit/integration/property/fuzz/regression tests; held-out AI benchmarks; sandbox, resource limits, dependency audit, CI and release checks; physical print protocol.

## Acceptance criteria
No baseline regression without approval; record seeds, model versions, tokens, latency, failures; no fabricated results; path traversal and timeout tests.

## Execution
1. Identify dependencies and baseline tests; propose minimal changes and explicit non-goals.
2. Add reproducible fixtures for normal, boundary, invalid and unsupported cases.
3. Implement incrementally with versioned contracts and optional dependencies where appropriate.
4. Run actual tests and compare baseline; document commands, failures, limitations and migration.
5. Deliver diff summary, evidence, rollback instructions and remaining work. Stop if blocked; do not silently change requirements.
