# Implementation report — PR 1: Windows test hygiene + CI safety gates

วันที่: 2026-12-12 | สถานะ: **implementation เสร็จ + verified — ยังไม่ commit/push (รอ approval)**

## Approved scope / commit
Scope ที่ user อนุมัติแล้ว ("อนุมัติ" ตอบจาก Phase 0 report): แก้ `fs_roots` tests ให้ cross-platform + เพิ่ม CI security gate + เอกสาร Windows notes; **ตัด fmt gate ออกจาก scope** เพราะพบข้อจำกัดด้านล่าง; ข้อ 2–5 ของ Phase 0 (wasm blob, Docker bind, e2e cross-platform) ยังค้างรอคำตอบแยกต่างหาก
Commit: **ยังไม่มี** — working tree มี changes อยู่ (agent ยังไม่ได้ `git add`/`commit` ใด ๆ; หมายเหตุ: `Sculta_Next/` ถูก stage อยู่ใน index แล้วก่อนหน้านี้ ไม่ใช่การกระทำของ agent)

## Changes and affected contracts
| ไฟล์ | เปลี่ยนอะไร | contract ผลกระทบ |
|---|---|---|
| `crates/sculta-core/src/fs_roots.rs` | เทสต์ `mcp_root_args_reject_unknown_flags` ใช้ `std::env::temp_dir()` + `current_dir()` แทน hardcode `/tmp`, `/` (บรรทัดเดิม 176–204) — logic ที่เทสต์อยู่ (`parse_mcp_root_args`) ไม่แตะเลย | ไม่มี — test-only change; DSL/CLI/MCP semantics เดิมทั้งหมด |
| `.github/workflows/ci.yml` | เพิ่ม job `dependency-audit` (ubuntu, `taiki-e/install-action@v2` → `cargo audit` ทบกับ RUSTSEC) | ไม่มี runtime effect; CI เท่านั้น |
| `CONTRIBUTING.md` | เพิ่ม "Windows local-run notes": debug fuzz seed 253 hang >20s (ใช้ `--release`) + npm symlink stage ต้อง Developer Mode/elevated | เอกสารเท่านั้น |

Diff รวม: **3 files, +32/−9** — ไม่มีไฟล์อื่นเปลี่ยน (ยืนยันด้วย `git status --short` + `git diff --stat`)

## Tests executed (command, exit status, evidence)
| คำสั่ง | ผล | Evidence |
|---|---|---|
| `cargo test -p sculta-core --lib fs_roots` (debug) | **2 passed / 0 failed, exit=0** — เทสต์ที่เดิม fail บน Windows ผ่านแล้ว | log ในเซสชันนี้ |
| `cargo test --workspace --no-fail-fast --release` | **469 passed / 0 failed, `test_exit=0`**, 51 test-result lines ทั้งหมด ok (รวม fuzz_invariants ที่ crash เฉพาะ debug — ผ่านใน release run นี้ด้วย) | `%TEMP%\sculta_pr_release_test.txt` |
| `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` (gate เดิมของ CI) | **exit=0** ไม่มี warning ใหม่จากโค้ดที่แก้ | `%TEMP%\sculta_pr_clippy.txt` |
| YAML validation `.github/workflows/ci.yml` | `yaml.safe_load` → OK | python 3.14 + pyyaml |

## Tests not executed and why
- **`cargo audit` ในเครื่องนี้** — ไม่ได้ติดตั้ง (การติดตั้งเป็น toolchain change ต้องขอ approval) และต้องการเครือข่ายถึง RUSTSEC advisory DB; gate นี้จะ validate บน CI (ubuntu) ครั้งแรก; ความเสี่ยงแดงต่ำเพราะ deps ทั้ง 22 ตัวเป็น crate มาตรฐานเวอร์ชันปัจจุบัน (itoa, memchr, proc-macro2/quote/syn, serde*, serde_json, smallvec, thiserror, unicode-ident…)
- **Python e2e suite** — ยังต้องการ release binaries + `helpers.py:419` ใช้ `select.select()` (Unix-only) → ค้างเป็น decision ข้อ 4 ของ Phase 0
- **npm smoke stage 6 (symlink confinement)** — EPERM บน Windows ต้อง Developer Mode; เอกสารไว้ใน CONTRIBUTING แล้ว

## Baseline comparison
| | Baseline (Phase 0, debug) | หลังแก้ |
|---|---|---|
| `cargo test --workspace` | 459/460 pass + 1 fail (`fs_roots`) + fuzz binary crash | **release: 469/469 pass, exit=0** (ตัวเลข 469 = จำนวน `#[test]` ทั้ง workspace ตามนับ Phase 0; baseline debug นับ 460 เพราะ fuzz binary ตายก่อนรายงานผล) |
| clippy gate | ยังไม่ได้รัน | **ผ่าน** (`-D warnings`, ทั้ง workspace/all-targets/all-features) |
| CI jobs | ไม่มี dependency audit | เพิ่ม `dependency-audit` (รันบน ubuntu, คาดว่า <2 นาที — ไม่วัดเวลาจริงใน CI ได้จากเครื่องนี้) |

## Security/license review
License GPL-3.0-or-later ไม่เปลี่ยน; **ไม่เพิ่ม dependency ใด ๆ ใน Cargo.lock/Cargo.toml** (cargo-audit เป็นแค่ consumer ของ lockfile); job ใหม่ใช้ `taiki-e/install-action@v2` แบบ tag — ถ้าต้องการความสม่ำเสมอแบบที่ `npm-publish.yml` pin SHA ควร pin ตามโอกาสถัดไป (ต้องดึง SHA จริง ณ เวลานั้น ไม่เดา)

## Migration and rollback
ไม่มี data/state migration; rollback = `git revert` commit เดียว (หรือ discard working tree changes ก่อน commit)

## Known limitations / assumptions / next approval
1. **fmt gate ถูกตัดออก** — `cargo fmt --check` **ไม่สะอาดอยู่แล้วใน repo** (diff ใน `sculta-cad/src/cnc_dfm.rs` เป็นต้นไป เป็น drift เดิม ไม่ใช่จาก PR นี้) การเพิ่ม gate จะทำให้ CI แดงทันที → ต้องการ PR แยก: `cargo fmt --all` ทั้ง repo + แล้วค่อยเพิ่ม gate (large diff, ต้อง approval แยก)
2. **รอ approval: commit/push/เปิด PR** — จะไม่ทำจนกว่าจะสั่ง; ถ้าอนุมัติ ควรกำหนดว่าจะรวม `Sculta_Next/` (ที่ staged อยู่) ใน commit เดียวกันหรือไม่
3. ข้อค้างจาก Phase 0 ยังเปิดอยู่: (2) wasm blob ~1.58 MB vs คำอ้าง "~0.8 MB", (3) Dockerfile bind `0.0.0.0:8080` ไม่มี auth, (4) e2e cross-platform หรือ Linux-only, (5) clippy/e2e เพิ่ม — clippy รันแล้วผ่านใน PR นี้