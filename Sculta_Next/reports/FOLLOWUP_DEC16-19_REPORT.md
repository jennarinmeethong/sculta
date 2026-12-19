# Implementation report — 16–19 ธ.ค. 2026: rollback test, module 04, CI gates, upstream merge

วันที่เขียน: 2026-12-19 (เขียนย้อนหลังจาก git history, CI และการรันซ้ำบางส่วน) | ช่วง commit: `645198a..94255a6` (`main`)

## Approved scope / commit
ไม่พบบันทึกการอนุมัติของงานช่วงนี้ใน `Sculta_Next/reports/` จึงระบุไม่ได้ว่าอนุมัติ scope ใดเมื่อไร

| Commit | เนื้อหา | Module |
|---|---|---|
| `b435db1` | เพิ่ม `sculta-cad` เข้า test list ของ CI | 15 |
| `550810e` | test: rollback หลัง export ได้ผล byte-identical | 01 |
| `9e3df44`, `186d318`, `28bf42f` | bounded weld-repair: core, CLI `--repair N`, MCP `repair` | 04 |
| `b0ee5d6` | build wasm ใหม่ และ re-pin baseline | — |
| `1203b8d`, `217399f`, `799d902` | pin toolchain SHA และเพิ่ม coverage gate | 15 |
| `9f50560` | แยก benchmark เป็น dev / held-out | 15 |
| `06f7a6d`, `fa5e352` | merge `upstream/main` และ re-pin baseline | — |
| `598c9c3` | checkout `docs/reference/cli.md` แบบ LF (test พังบน Windows) | 15 |
| `9259545`, `d0158c3` | รัน CI แบบ manual ได้ และย้าย Docker build ไป `ubuntu-latest` | 15 |
| `e2228bb`, `94255a6` | แก้ timing test และบันทึก regression (ดู `BOOLEAN_AUDIT.md`) | 02, 15 |

Module 04 อยู่ใน Phase 2 ตาม ROADMAP แต่ลงมือก่อน Phase 1 ครบ

commit ทั้งหมดในช่วงนี้อยู่บน `origin/main` แล้ว

## Changes and affected contracts
### Module 04 — bounded repair (`crates/sculta-core/src/repair.rs`, `scene.rs`)
- ลอง weld 2 ขั้น (`1e-5` และ `1e-4` × เส้นทแยง AABB) และรับผลเมื่อคะแนน defect ดีขึ้นจริงเท่านั้น
- public API ใหม่: `RepairOptions`, `RepairReport`, `Scene::repair_on_invalid`, `Scene::bounded_repair`
- ค่าเริ่มต้นปิด จึงไม่เปลี่ยนพฤติกรรมเดิมเมื่อไม่ได้เรียกใช้
- CLI native เพิ่ม `--repair N`; MCP native เพิ่ม argument `repair` ใน `eval`
- `tools/list` โตจาก 1,048 เป็น 1,074 o200k tokens (จาก commit message; cap 1,200)

### CI (`.github/workflows/ci.yml`)
- pin `dtolnay/rust-toolchain` เป็น SHA
- coverage job สำหรับ `sculta-core`/`lang`/`cli`: line floor 85%; ค่าที่บันทึกใน `799d902` คือ 87.13% บน Linux (core 89.28%, lang 74.37%, cli 62.40%)
- Docker build ย้ายจาก self-hosted runner ไป `ubuntu-latest` เพราะ repo เป็น public และ workflow รันบน `pull_request` จึงเสี่ยงให้โค้ดจาก fork รันบนเครื่องตัวเอง

### Upstream merge (`06f7a6d`)
- เทียบกับ parent ฝั่ง fork: 237 files, +23,218/−1,844
- การแก้เพื่อให้เข้ากับ fork: เพิ่ม `repair` ใน argument allowlist ของ MCP native และ build wasm ใหม่

## Tests executed (command, exit status, evidence)
| คำสั่ง / แหล่ง | ผล |
|---|---|
| `cargo test --locked --release -p sculta-core --test repair --test mcp_ergonomics` (รันตอนเขียนรายงาน) | exit 0; 6/6 และ 8/8 ผ่าน |
| Smoke `repair` กับ part ที่ปกติ: binary ใน `target/release` เทียบกับ `bin/*.mjs` (รันตอนเขียนรายงาน; `cargo build --release` ของ CLI และ MCP ยืนยันว่า binary เป็นปัจจุบัน) | ดูหัวข้อ Findings |
| GitHub Actions run `50452095259` (`94255a6`, push) | success |
| Python e2e 222/222 และ `cargo test` core+lang 514/514 | อ้างจาก `BOOLEAN_AUDIT.md` ไม่ได้รันซ้ำ |

CI ระหว่างทาง: `9f50560` (run `50127432477`) และ `217399f` (run `50149010835`) ไม่ผ่าน; ตาม commit message สาเหตุคือการย่อหน้า YAML และ Docker daemon บน self-hosted runner ไม่ได้รัน. `799d902` ผ่าน. run manual ของ `9259545` ถูก cancel

## Tests not executed and why
- ไม่ได้รัน workspace test, clippy, fmt, e2e ซ้ำ — งานรอบนี้เป็นการเขียนรายงาน
- ไม่ได้ build wasm ใหม่
- ไม่พบ test พฤติกรรมของ `--repair` หรือ MCP argument `repair` ทั้งใน integration test และ `#[cfg(test)]` (มีเพียงรายชื่อ argument ใน error message ที่ test อื่นตรวจ); test ของ repair ครอบคลุมเฉพาะ core
- Python e2e ไม่อยู่ใน `ci.yml`
- ไม่ได้ลอง `repair` กับ mesh ที่แตกจริงผ่าน CLI/MCP

## Findings จากการตรวจตอนเขียนรายงาน
1. **`repair` ไม่มีในฝั่ง npm/WASM**
   - `node bin/sculta.mjs eval --repair 2 …` → `ERR: unknown flag '--repair'`, exit 2
   - `bin/sculta-mcp.mjs` ส่ง `repair` → `ERR: eval: unknown argument 'repair'`
   - ขัดกับคำอ้าง "full Native ↔ WASM parity" ใน `AGENTS.md` และข้อกำหนด WASM portability ใน MASTER_PROMPT
2. **MCP native รับค่า `repair` ที่ผิดโดยไม่แจ้ง:** `-1` และ `"x"` ได้ `OK` และถือว่าปิด repair ส่วน CLI ปฏิเสธค่าเหล่านี้ด้วย exit 2

## แก้ Findings แล้ว (19 ธ.ค. 2026, ยังไม่ commit)
ผู้ใช้สั่งให้แก้ทั้งสองข้อ และอนุญาตให้ดาวน์โหลด binaryen ลง Docker container ชั่วคราวเพื่อรัน `wasm-opt`

- **npm/WASM:** เพิ่ม export `sculta_session_set_repair`, option `repair` ใน `session.eval`, `--repair N` ใน CLI และ argument `repair` ใน MCP
- **MCP native:** ค่า `repair` ที่ไม่ใช่จำนวนเต็มตั้งแต่ 0 ขึ้นไปถูกปฏิเสธก่อน build
- **Test:** เพิ่ม `tests/npm_repair.mjs` (อยู่ใน `npm test`) และ unit test ใน `sculta-mcp`
- **WASM:** build ใหม่แล้วย่อด้วย `wasm-opt` 108 จาก image `rust:1-bookworm`: 1,708,064 bytes (เดิม 1,707,864); re-pin แล้ว. blob นี้ build จาก source ชุดสุดท้าย และค้นไม่พบ path ของเครื่อง

| คำสั่ง | ผล |
|---|---|
| `cargo clippy … -D warnings`, `cargo fmt --all --check` | ผ่าน |
| `cargo test --release` 7 crates ตาม CI | 677 ผ่าน, 0 fail, 2 ignored |
| `npm_repair`, `boolean_nudge_policy`, `npm_docs_examples` | ผ่าน (`npm_docs_examples` ต้องรันจาก PowerShell) |
| `npm_repair` กับ MCP native (`SCULTA_TEST_MCP`) | ผ่าน |
| `npm_smoke` | ผ่าน stage 1–5 แล้วหยุดที่ symlink `EPERM` (ข้อจำกัด Windows เดิม); ส่วนหลังจากนั้นไม่ได้รัน |
| `python tests/e2e/run_e2e.py --tier all` | 221/222; `T2-13-2` ไม่ผ่านเพราะ test ต้องการให้ core crates ตรงกับ `main` จะผ่านได้เมื่อ commit |

ข้อจำกัดที่เหลือ:
- CLI ของ npm ใช้ `load()` ไม่ได้ จึง test ได้แค่การรับ flag; ผลการซ่อมจริง test ผ่าน library และ MCP
- ขนาด `sculta-mcp` บน Linux ใน `tests/e2e/helpers.py` ไม่ได้วัดใหม่
- tear tests (`tests/*.tear.ts`) ไม่ได้รัน

## Baseline comparison
| | ก่อน | หลัง |
|---|---|---|
| wasm (bytes) | 1,487,426 | 1,492,307 ที่ `b0ee5d6`; 1,707,864 หลัง merge |
| `sculta` / `sculta-mcp` บน Windows (bytes) | 4,042,752 / 4,073,984 | 4,663,296 / 4,702,208 หลัง merge |
| MCP `tools/list` (o200k) | 1,048 | 1,074 ที่ `b0ee5d6` |
| Boolean kernel | — | หลัง merge มี 2 เคสที่เคยผ่านแล้วถูกปฏิเสธ (wrong-nebula/sculta#802) |

ขนาดหลัง merge pin ไว้ใน `tests/e2e/helpers.py` ที่ `fa5e352`; latency และขนาด binary บน Linux ไม่ได้วัดใหม่

## Security/license review
- `Cargo.lock` เปลี่ยน 6 บรรทัดเข้า 6 บรรทัดออกตลอดช่วง; run `50452095259` ผ่านรวม job `dependency-audit`; ไม่ได้ทำ license review ของการเปลี่ยนแปลงจาก upstream
- การเอา self-hosted runner ออกจาก workflow ลดความเสี่ยงจาก fork PR
- `--repair` เปลี่ยน geometry ได้: weld อาจรวม vertex ที่ห่างกันไม่เกิน tolerance ทั้ง mesh และเกณฑ์รับผลไม่ได้ตรวจปริมาตรหรือขนาด

## Migration and rollback
- ไม่มี data migration
- **เปลี่ยน contract:** MCP native ตอบ error กับ `repair` ที่ผิดชนิดหรือติดลบ (เช่น `-1`, `"2"`) จากเดิมที่เมินค่าแล้วทำงานต่อ
- ถอด module 04: revert `28bf42f`, `186d318`, `9e3df44` และต้องเอา `repair` ออกจาก allowlist ที่เพิ่มใน `06f7a6d`, re-pin baseline, build wasm ใหม่ (ยังไม่ได้ลอง)
- งาน CI/test revert แยก commit ได้; การ revert `d0158c3` จะนำ self-hosted runner กลับมา

## Known limitations / assumptions / next approval
- Module 04 ยังเป็นบางส่วน: ไม่มี DesignSpec, plan DAG, งบเวลา/token, การให้คะแนนทางเลือก และซ่อมได้เฉพาะ defect ที่ weld ช่วยได้
- budget ใน strict hook นับใหม่ทุกครั้งที่ใส่ part ไม่ใช่ต่อหนึ่ง `eval`; มี weld ladder 2 ขั้น ค่า `N` เกิน 2 จึงไม่เพิ่มผลต่อ mesh หนึ่งชิ้น
- รอตัดสินใจ: commit และ push การแก้ Findings พร้อมรายงานนี้
