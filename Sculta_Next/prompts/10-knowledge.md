# Knowledge and RAG [P1]
Use MASTER_PROMPT.md and SPEC.md. Work only after phase approval. Inspect actual implementation and tests first; cite paths and symbols. Classify existing capabilities and reuse them.

## Scope
Versioned printer, material, fastener, standards metadata and measured tolerance database; retrieval with citations and confidence; license-aware ingestion.

## Acceptance criteria
Every numeric recommendation has source, units and applicability; unknown data not fabricated; copyrighted standards not copied wholesale.

## Execution
1. Identify dependencies and baseline tests; propose minimal changes and explicit non-goals.
2. Add reproducible fixtures for normal, boundary, invalid and unsupported cases.
3. Implement incrementally with versioned contracts and optional dependencies where appropriate.
4. Run actual tests and compare baseline; document commands, failures, limitations and migration.
5. Deliver diff summary, evidence, rollback instructions and remaining work. Stop if blocked; do not silently change requirements.
