# Audit report — Sculta Phase 0 (Repository Audit)

วันที่จัดทำ: 2026-12-12 | สถานะ: **รอ approval** — ยังไม่มีโค้ดใดถูกแก้ไข/commit/push

## Commit / branch / dirty state / environment / license

| รายการ | ค่า |
|---|---|
| HEAD | `00e82449f6bc806a746f0d839e329c84250fed1c` ("Merge pull request #397 … perf/wave2a-simd-bvh4") |
| Branch | `main` |
| Dirty state | สะอาด ยกเว้น untracked `Sculta_Next/` (kit นี้เอง) และไฟล์รายงานนี้ |
| Remotes | origin = `https://github.com/jennarinmeethong/sculta.git`, upstream = `https://github.com/wrong-nebula/sculta.git` |
| Tags | v0.4.1 – v0.4.5 (workspace version ปัจจุบัน 0.4.6) |
| License | `GPL-3.0-or-later` (Cargo.toml + LICENSE บนดิสก์เป็น GPL-3.0 text) — ตรงกัน |
| Toolchain ท้องถิ่น | rustc/cargo **1.100.1** (ไม่อยู่บน PATH — เรียกผ่าน `%USERPROFILE%\.cargo\bin\cargo.exe`), target เดียวคือ `x86_64-pc-windows-msvc`; Node v26.13.1, npm 12.2.3, Python 3.14.11 |
| CI toolchain | `dtolnay/rust-toolchain@stable` (ไม่ pin ใน ci.yml; pin SHA ใน npm-publish.yml), Dockerfile pin Rust **1.83** vs workspace `rust-version = "1.82"` — minor mismatch |

## Workspace / crate tree

8 crates (`Cargo.toml`): default-members = `sculta-core`, `sculta-lang`, `sculta-cli`, `sculta-mcp`; opt-in (ไม่อยู่ใน default test run) = `sculta-server`, `sculta-wasm`, `sculta-print`, `sculta-cad` (standalone v0.1.0). Version 0.4.6, edition 2021, rust-version 1.82. Cargo.lock มี dependency 22 ตัว, ไม่มี `.cargo/` vendored. Workspace lints บังคับ clippy strict (`unwrap_used`, `panic_in_result_fn` = warn).

npm package: `sculta-3d@0.4.6`, zero runtime deps, `engines.node >= 18`; `wasm/sculta.wasm` git-tracked ขนาด **1,655,784 B (~1.58 MB)** พร้อม `bin/`, `lib/` wrappers — ตรงกับคำอ้าง "~0.8 MB WASM" ใน README/SKILL.md/package.json **ไม่ตรง (ใหญ่ ~2 เท่า)**; `build:wasm` ใช้ `wasm-opt -Oz … || true` (fail ได้แบบเงียบ) และ npm-publish rebuild จาก source เสมอ → artifact ที่ commit อาจ stale

## Baseline commands and actual results (รันจริงบนเครื่องนี้ — ไม่อ้างผลจากเอกสาร)

| คำสั่ง | ผลจริง |
|---|---|
| `cargo test --workspace --no-fail-fast` (debug, log: `%TEMP%\sculta_baseline_test.txt`) | **460 tests / 47 binaries**: 459 ผ่าน, 1 fail, 1 binary crash |
| └─ `fs_roots::tests::mcp_root_args_reject_unknown_flags` FAIL | **Windows artifact** — เทสต์ hardcode `/tmp`, `/` ที่ `crates/sculta-core/src/fs_roots.rs:179/185/190/194`; logic ตรวจ folder ถูกต้อง (บรรทัด 120 `--root '<dir>' is not a folder`) ไม่ใช่ bug ของโค้ด |
| └─ `fuzz_invariants` binary crash (`0xc0000409` STATUS_STACK_BUFFER_OVERRUN) | **ไม่ใช่ thread contention** (reproduce ด้วย `--test-threads=1`, log `%TEMP%\sculta_fuzz_st.txt`) → ชี้ขาดแล้วว่า **debug-build artifact**: เทสต์ `test_seeded_extreme_argument_chains_end_valid_or_in_a_clean_error` รายงาน "chain seed 253 did not finish within 20 s (hang)" ใน debug แล้ว process fastfail; **รัน release mode เดียวกัน: PASS, 4.54s, exit=0** (`%TEMP%\sculta_fuzz_seed_release.txt`) — CI ใช้ `--release` และ skip fuzz 10k อยู่แล้ว |
| `node tests/npm_smoke.mjs` (log: `%TEMP%\sculta_npm_smoke.txt`, offline ทั้งหมด) | **PASS 3/5** (CLI bin/sculta.mjs), **PASS 4/5** (SKILL.md 5/5 recipes บน WASM CLI), **PASS 5/5** (MCP stdio server: fused eval+out, auto-lint, DAG provenance, batch paths[], inspect, delta-first, staleness, --log, native parity) แต่ crash ที่ `tests/npm_smoke.mjs:718` = stage 6 "MCP --root confinement" ตอน `fs.symlinkSync` → **EPERM** — ข้อจำกัด Windows (ต้อง Developer Mode/admin) ไม่ใช่ bug ของโค้ด; stage 1–2 (JS/WASM ESM API, edge/browser) ไม่ถูกบันทึกใน tail log ที่เก็บไว้ |
| `cargo clippy … -D warnings` (gate ของ CI) | **ยังไม่ได้รัน locally** — blocker เล็กน้อยสำหรับ baseline ครบ |
| Python e2e (`tests/e2e/run_e2e.py`) | **ยังไม่ได้รัน** — ต้องการ `target/release/sculta` + `sculta-mcp` (ไม่มีบนเครื่อง) และ `helpers.py:419` ใช้ `select.select()` บน pipe fd ซึ่งไม่รองรับบน Windows → suite นี้目前是 Linux/macOS-only ในทางปฏิบัติ |

**สรุป baseline**: ไม่มี failure ไหนเป็น logic bug ของโค้ดที่พบ — ทั้ง 3 ประเด็น (`fs_roots`, fuzz crash, npm symlink) เป็น environment/Windows artifacts ที่ยืนยันด้วยหลักฐานแล้ว; จุดที่ยังไม่ครบคือ clippy + e2e

## Capability matrix (Sculta_Next prompts 01–15 → โค้ดจริง)

| Sculta_Next module | status | path/symbol หลัก | test evidence | gap | proposed action |
|---|---|---|---|---|---|
| **01 Core architecture** [P0] | implemented | `sculta-core/src/{scene,mesh,ops,invariants}.rs`; transaction state ใน `sculta-lang/src/pipeline.rs` (checkpoint/rollback/undo/reset); wasm mirror `sculta-wasm/src/lib.rs` | rollback parity: `sculta-lang/tests/ergonomics_scent.rs`, `audit_regressions.rs` ~198–204; fuzz 500 episodes `fuzz_expressiveness.rs`; npm smoke PASS 5/5 (tx, staleness) | rollback ตรวจเชิงโครงสร้าง ไม่ใช่ byte-compare full scene หลัง export; ไม่มี test "rollback หลัง export แล้ว re-verify ไฟล์" | เพิ่ม round-trip test สำหรับ sync/staleness ใน Phase 1 |
| **02 Geometry kernel** [P0] | implemented (audit ตื้น — ไฟล์ใหญ่) | `boolean.rs` (~250 KB), `primitives.rs`, `math.rs`, `bvh4.rs`, `cdt.rs`, `remesh.rs`, `curves.rs`, `deform.rs`, `simd.rs` | 204 unit tests + 15 integration files ใน core; deterministic seed fuzz (`Rng(0xDEAD_BEEF_CAFE_BABE)`); byte-identical GLB replay tests; release fuzz PASS | การ audit เชิงลึกในไฟล์ >100 KB ยังไม่เสร็จ (subagent infra ล้ม) — "unknown" สำหรับ robustness ของ boolean solver extremes | Phase 1: re-audit `boolean.rs`/`ops.rs` แบบ targeted grep |
| **03 Parametric CAD** [P0] | partial | `sculta-cad/src/{params,fits,nurbs,step_import,cnc_dfm}.rs`; `gear()`, `def` macros, list comprehensions ใน lang | `sculta-cad/tests/cad_pipeline.rs` (9 tests) — **ไม่รันใน CI**; STEP ถูกตรวจด้วย OCCT ภายนอก (`bench/verify_occt_step.py --suite` อยู่ใน CI) | sculta-cad ไม่อยู่ใน default-members และไม่มีใน CI test list; `.step`/`.3mf` ไม่มี re-import round-trip ใน Rust suite | เพิ่ม `-p sculta-cad` เข้า CI test list (Phase 1) |
| **04 AI planning and correction** [P0] | partial | `inspect`/lint/critique ใน mcp+cli (`sculta-core/src/features.rs`, selector, invariants); DAG provenance (npm smoke 5/5 ยืนยัน) | lint/critique tests ใน lang/cli; MCP schema <800 tokens (VERIFICATION_REPORT v0.2 — stale banner) | ยังไม่มี "bounded repair loop" แบบ transactional ตาม SPEC (repair มีแต่ตรวจ+lint, ไม่มี auto-repair cycle ที่ bound ด้วย iterations/time) | Phase 2 (prompt 04) — ไม่แตะตอนนี้ |
| **05 MCP and SDK** [P0] | implemented | `sculta-mcp/src/main.rs` (4 tools: eval/inspect/tx/export); npm bindings `bin/sculta.mjs`, `bin/sculta-mcp.mjs`, `lib/*.mjs`; wasm crate | npm smoke PASS 3/5+5/5 รันจริง offline; `root_args.rs` sandbox tests; CI wasm-npm-smoke job (node 22, ubuntu) | symlink confinement stage รันไม่ได้บน Windows (EPERM); `tests/wasm_loader_retry.mjs` ไม่ถูกเรียกใน `npm test`; wasm blob git-tracked ขัดกับคำอ้าง size | แก้ size claim หรือ rebuild+commit artifact; เพิ่ม loader-retry เข้า smoke script |
| **06 Image and blueprint** [P1] | implemented (preview) / partial (vision-in) | `sculta-core/src/render.rs` (zero-GPU PNG ~2.8 ms), SVG blueprint export, `draw_svg`; `.blend` bridge | npm smoke asserts PNG magic + size; server-release workflow asserts `"OK rendered"`/PNG/SVG | **ไม่มี vision input** (image→model) — ทิศทาง prompt 06 คือรับภาพ reference ซึ่งยัง completely missing | Phase 4 ตาม ROADMAP |
| **07 Assembly and joints** [P1] | partial | multi-part scenes (`--scene`/`scene:true`), pairwise contact graph + interpenetration lint ใน `features.rs`/`invariants.rs`; STEP XCAF assembly (OCCT suite) | npm smoke 5/5 (multi-object export); OCCT suite 18-part assembly | ไม่มี joint/constraint solver, ไม่มี mating/motion; "assembly" = spatial placement เท่านั้น | Phase 3 ตาม ROADMAP |
| **08 Manufacturing / print** [P1] | implemented | `sculta-print/src/{dfm,profiles,orient,heatmap,export_3mf}.rs` (~206 KB dfm.rs); printer volume profiles (Bambu A1/P1S/X1C/H2D ฯลฯ ใน `helpers.py`) | 92 unit tests + 2 integration files; STL re-import wall-thickness/sliver tests ใน dfm.rs; e2e tiers 1–4 (ยังไม่รัน — ต้อง release bin) | DFM audit เชิงลึกยังไม่เสร็จ; e2e รันไม่ได้บน Windows (`select` บน pipe, ต้องการ release binaries) | Phase 3 + แก้ e2e ให้ cross-platform |
| **09 Engineering simulation** [P2] | missing | — (ไม่มี FE/thermal/flow ใน repo) | — | ทั้งหมด | Phase 5 ตาม ROADMAP; ต้อง adapter (prompt 12) ก่อน |
| **10 Knowledge and RAG** [P1] | partial-weak | `sculta spec --topic {deform,curves,uv,remesh,scene}` = static docs topics เท่านั้น | CLI spec tests ใน lang | ไม่มี retrieval/vector store/provenance knowledge base ตาม SPEC | Phase 3 |
| **11 Component library** [P1] | partial | `gear(z, module=…)` primitives; printer profiles; `def` macros | gear meshing pitfalls เอกสารใน AGENTS.md §5 | ไม่มี parametric component catalog (fasteners, bearings, standards) + no fits/tolerances library ที่เชื่อมกับ 03 | Phase 3; ผูกกับ `sculta-cad/fits.rs` |
| **12 External engines** [P2] | partial | `.blend` Blender bridge; OCCT ผ่าน external script เท่านั้น (`bench/verify_occt_step.py`, uv+cadquery-ocp ใน CI); `sculta-server` (HTTP, Docker scratch <5 MB) | server-release workflow smoke (ldd static, WT=ok asserts) | Blender/OCCT ไม่อยู่ใน core path (ดีตาม SPEC) แต่ไม่มี adapter contract อย่างเป็นทางการ; **Dockerfile bind `0.0.0.0:8080` โดยไม่มีการ auth** — security flag | Phase 5 + แก้ Docker bind หรือเพิ่ม auth layer |
| **13 Web editor** [P2] | missing (bindings มี) | wasm crate + `lib/edge.mjs` (browser/workerd condition exports) พร้อม browser-safe smoke assertions | npm smoke edge/browser stage (PASS 1–2 ตาม script; tail log เก็บแค่ 3–5) | ไม่มี UI/editor; bindings พร้อมแต่ยังไม่มี product | Phase 6 |
| **14 Files and projects** [P1] | partial-strong | `fs_roots.rs` (`--root`, `SCULTA_MCP_ROOT`, symlink-following confinement); `import.rs` (OBJ/STL re-import), `sculta-cli/tests/cli_fs_guard.rs` (`--no-fs`, `--allow-import-dir`) | root_args.rs + npm smoke stage 6 (รันบน Linux/CI เท่านั้น) | ไม่มี project/session persistence format ตาม SPEC (DesignSpec JSON schema ยังไม่มีใน repo — มีแค่ตัวอย่างใน kit); path-traversal fuzzing ไม่มี | Phase 3; สร้าง DesignSpec schema จาก `Sculta_Next/examples/design_spec.json` |
| **15 Testing and security** [P0] | implemented-strong / gaps | ~469 `#[test]` ทั้ง workspace (core 204, lang 129, print 92); 25 issue-keyed regression fns; fixed-seed fuzz ทุกตัว deterministic; sandbox tests strong ที่ MCP boundary | baseline รันจริงแล้ว (ตารางบน); CI: clippy -D warnings + release test + wasm smoke + local-path guard + OCCT | **ไม่มี cargo-audit/deny, ไม่มี fmt gate, ไม่มี coverage**; `sculta-cad`+10k fuzz ไม่รันใน CI; LLM eval matrices repro ไม่ได้ (live models, archived JSONL); 12-task set ไม่มี held-out split (Sculta_Next/BENCHMARK.md กำหนดไว้แต่ยังไม่ implement) | Phase 1: เพิ่ม audit/fmt gate + ย้าย fs_roots test ให้ cross-platform |

## Dependency graph and risks

ลำดับการพึ่งพาที่ค้นจากโค้ดจริง: `sculta-core` (kernel, ไม่มี dep ในกลุ่ม) → `sculta-lang` (parser/pipeline/tx, ใช้ core) → `sculta-cli` / `sculta-mcp` (thin wrappers เหนือ lang+core; contract ที่ agent ใช้) → `sculta-wasm` (compile ของ core+lang เป็น wasm) → npm bindings (`bin/`, `lib/`) ; `sculta-print`, `sculta-cad` = addons ที่ consume core/lang แบบ opt-in; `sculta-server` = HTTP wrapper.

**Risks (เรียงตามความสำคัญ):**
1. **CI Linux-only + partial coverage** — `sculta-cad` tests, 10k fuzz, `gate_verify.py`, e2e tiers ไม่รันใน CI; การเปลี่ยนแปลง kernel อาจผ่าน CI แต่พัง additive paths
2. **Committed wasm blob (~1.58 MB) ขัดคำอ้าง "~0.8 MB"** ใน 6 ไฟล์ root — ความเสี่ยงต่อ trust/agent docs; npm-publish rebuild บัง mask แต่ repo consumers เห็น blob เดิม
3. **ไม่มี dependency security audit** (cargo-audit/deny) ทั้งที่ MCP server facing agents + GPL-3.0
4. **Dockerfile `SCULTA_BIND=0.0.0.0:8080` ไม่มี auth** — container expose ทุก interface
5. **Windows dev experience broken** 3 จุด (fs_roots test, debug fuzz hang/crash, npm symlink EPERM) — agent บน Windows จะเข้าใจผิดว่า repo เสีย
6. **Toolchain unpinned (`stable`)** + SIMD perf work ล่าสุด → byte-identical claims ผูกกับ compiler version
7. **Subagent audit infra ล้มเหลวช่วงนี้** (3 timeouts + 1 context overflow) — การ audit ไฟล์ใหญ่ (`boolean.rs` ~250 KB, `dfm.rs` ~206 KB, `pipeline.rs` ~138 KB, `ops.rs` ~124 KB, `step_import.rs` ~59 KB) ยังเป็น "unknown" ลึก

## Proposed first PR (รอ approval — ยังไม่ลงมือ)

**Scope: "Windows test hygiene + CI safety gates" (เล็ก, ไม่แตะ runtime behavior)**
1. แก้ `fs_roots.rs` tests ให้ใช้ `std::env::temp_dir()` / platform-aware paths แทน hardcode `/tmp`, `/` (บรรทัด 176–194) — เทสต์ยังตรวจ logic เดิมบนทุก OS
2. เพิ่ม `cargo-audit` (หรือ `cargo deny`) + `cargo fmt --check` gate ใน `ci.yml` job เดิม
3. เอกสารสั้นใน CONTRIBUTING.md: debug-mode fuzz seed 253 hang >20s (ใช้ `--release` หรือ set `SCULTA_FUZZ_CHAINS` เล็ก), npm symlink stage ต้อง Developer Mode บน Windows

**Acceptance:** `cargo test --workspace` ผ่าน 100% บน Windows นี้ (460/460); clippy `-D warnings` ผ่าน; CI job ใหม่รันบน ubuntu และไม่เพิ่มเวลา >2 นาที; ไม่มี public API/DSL semantics เปลี่ยน
**Rollback:** git revert commit เดียว — ไม่มีการ migrate state, ไม่แตะ `wasm/sculta.wasm`, ไม่เปลี่ยน export formats

## Open decisions and blockers (ต้องตอบก่อน implementation)

1. **อนุมัติ first PR ข้างต้น หรือเลือก scope อื่น?** (ทางเลือก: แก้ wasm size claim ก่อน / เพิ่ม `-p sculta-cad` เข้า CI ก่อน / ทำ targeted re-audit `boolean.rs` ก่อน)
2. **wasm artifact**: จะ rebuild + commit blob ใหม่ (และแก้คำอ้างเป็นขนาดจริง) หรือแก้แค่คำอ้างในเอกสาร?
3. **Docker bind 0.0.0.0 ไม่มี auth**: จะให้แก้ใน PR แยก (bind default → 127.0.0.1 + opt-in env) หรือไม่ — นี่คือ security decision ของเจ้าของ repo
4. **e2e suite บน Windows**: ต้องการให้ทำ cross-platform (แทน `select` ด้วย polling / thread) หรือถือว่า Linux-only ไปก่อน?
5. **ยืนยันว่า baseline ที่บันทึกไว้พอ** หรือต้องการรัน clippy/e2e เพิ่มก่อนอนุมัติ (clippy รันได้ทันที ~หลายนาที; e2e ต้อง build release ก่อน)

**Approval required before implementation.** — Phase 0 จบลงที่รายงานนี้; จะไม่แตะโค้ด/commit/push ใดๆ จนกว่าจะได้รับคำตอบข้อ 1–5