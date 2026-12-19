# Implementation report — Phase 1 งานค้าง: test ของ sweep/loft, work limit, diagnostics, #802

วันที่: 2026-12-19 | base: `94255a6` (`main`) | สถานะ: รอบ 1–2 commit และ push แล้ว (`3e066a2`, CI ผ่าน 8/8, e2e หลัง commit 222/222); รอบ "งานเล็ก 6 ข้อ" ท้ายรายงาน commit และ push แล้ว (`51eb36d`, CI ผ่าน 8/8)

## Approved scope / commit
- รอบแรก: ชุดตามตาราง Phase 1
- รอบสอง ("ทำ Phase 1 ที่ค้างต่อ"): ลองแก้ #802 ใน fork (รับเฉพาะการแก้เล็กที่ผ่าน test เดิม), ใช้ขอบเขต plugin แบบ crate เดิม, ยังไม่ทำ Python SDK, ใช้ binaryen ใน Docker ชั่วคราวได้

## Changes and affected contracts
### 1. Test ของ `sweep` และ `loft`
- `crates/sculta-lang/tests/sweep_loft.rs`: prism และ frustum เทียบปริมาตรกับ bbox แบบคำนวณได้ และ input ที่ต้องถูกปฏิเสธ

### 2. Work limit (ปิดเป็นค่าเริ่มต้น)
- `Scene::max_work_faces`, `reset_work`, `charge_work`, `parse_work_limit`: นับ face ที่แต่ละ operation สร้าง รวมต่อหนึ่ง script ใช้ได้ทั้ง pipe และ compact ไม่ใช้นาฬิกา
- เปิดด้วย `SCULTA_MAX_WORK_FACES` สำหรับ `sculta-mcp` (native, npm) และ `sculta-server`; ค่าที่ไม่ใช่จำนวนเต็มทำให้ server ไม่เริ่ม
- WASM export `sculta_session_set_work_limit`, `session.setWorkLimit()`; `tx reset` คงค่า limit ไว้
- ไฟล์: `sculta-core` (`scene.rs`, `lib.rs`), `sculta-lang` (`lib.rs`, `pipeline.rs`, `compact.rs`), `sculta-mcp`, `sculta-server`, `sculta-wasm`, `lib/edge.mjs`, `lib/index.d.ts`, `bin/sculta-mcp.mjs`, `docs/reference/apis.md`, `tests/work_limit.rs`

### 3. Diagnostics และ capabilities (เพิ่มเข้ามา ข้อความเดิมไม่เปลี่ยน)
- เมื่อ script ใน `eval` ล้มเหลว MCP ตอบ `structuredContent.diagnostics[]`: `code`, `severity`, `message`, `entity_ids`, `line`
- `code` จัดประเภทจากข้อความ error: `VALIDATION_FAILED`, `RESOURCE_LIMIT`, อื่น ๆ เป็น `INVALID_INPUT`
- `inspect topic=capabilities` (และ `sculta spec --topic capabilities`): ไม่เพิ่ม tool ใหม่; ตัวเลข limit ที่แสดงเป็นค่าเริ่มต้น (`sculta-server` จำกัด statement ต่ำกว่า)
- `tools/list`: 1,153 → 1,156 o200k tokens (cap 1,200), 3,576 → 3,591 B
- ไฟล์: `sculta-lang` (`lib.rs`, `pipeline.rs`), `sculta-mcp`, `bin/sculta-mcp.mjs`, `docs/reference/apis.md`, `tests/npm_limits.mjs`, `package.json`

### 4. #802 — พบ commit ต้นเหตุ ยังไม่แก้
ดูหัวข้อ Findings

### 5. รอบสอง
- **Fillet/chamfer และ selector** (`tests/fillet_chamfer_selectors.rs`): ปริมาตรของ `bevel` ที่ `segs` 1/2/4/8 ตรงกับสูตร, width เกินถูก clamp พร้อม `WARN`, selector ที่ไม่ match หรือชื่อไม่รู้จักเป็น error ไม่ต้องแก้ kernel
- **Time limit** (`SCULTA_EVAL_TIMEOUT_MS`, ปิดเป็นค่าเริ่มต้น): เฉพาะ `sculta-mcp` native และ `sculta-server`; ตรวจระหว่าง operation แล้ว rollback; npm/WASM ไม่มีนาฬิกาจึง**ไม่ยอมเริ่ม**ถ้าตั้งตัวแปรนี้ `parse_work_limit` เปลี่ยนชื่อเป็น `parse_limit`
- **ผลวัดแบบ JSON**: `inspect {json:true, part?}` คืน invariants และ `unit` เหมือนกันทั้ง native และ npm (ไม่ระบุ `part` = part ที่แก้ล่าสุด แบบเดียวกับ `export`); `session.invariants()` มี `unit` เพิ่ม
- **Diagnostics**: เพิ่ม `gate` ตามชื่อใน SPEC.md (`dimensional` เมื่อเป็นผล Boolean ที่ขยับ tool, `topology` เมื่อ part ผิด invariant อื่น, มิฉะนั้น `null`) และ `expected` (ค่าลิมิตที่เกิน); ยังไม่มี `observed`
- **ขอบเขต plugin**: `tests/optional_crates.rs` กันไม่ให้ crate อื่นพึ่ง `sculta-print`/`sculta-cad` และเขียนไว้ใน `architecture.md`; ไม่มี plugin loader
- **Lint**: `Scene` ใหญ่ขึ้นจนชน `large_enum_variant` ใน `sculta-cad` และ `sculta-print` จึงใส่ `#[expect]` พร้อมเหตุผล
- `tools/list`: 1,163 o200k tokens (cap 1,200), 3,617 B
- **Determinism**: time limit ปิดเป็นค่าเริ่มต้น แต่เมื่อเปิดแล้ว script เดียวกันอาจผ่านหรือไม่ผ่านตามความเร็วและภาระของเครื่อง ต้องการผลแน่นอนให้ใช้ work limit; test ของ time limit ใช้ script ที่ใช้เวลาราว 65 ms เทียบกับลิมิต 1 ms
- **`#[expect]` กับ Linux**: ตรวจแล้วด้วย clippy บน Linux ผ่าน (ดู "ผลบน Linux")

### Baseline
`wasm/sculta.wasm` (build จาก source ชุดสุดท้าย, `wasm-opt` ใน Docker, ค้นไม่พบ path ของเครื่อง), `tests/e2e/helpers.py`, `test_tier3_cross_feature.py`, `efficiency_justification.md`

## Tests executed
ผลของ source ชุดสุดท้าย:

| คำสั่ง | ผล |
|---|---|
| `cargo fmt`, `cargo clippy … -D warnings` | ผ่าน |
| คำสั่ง test เดียวกับ CI (7 crates, ข้าม fuzz 10,000 ตามที่ CI ข้าม) | 692 ผ่าน, 0 fail, 2 ignored (หลังจากนั้นเพิ่ม test ใน `sculta-mcp` 2 ข้อ และรันซ้ำเฉพาะ crate นั้น) |
| `npm_repair`, `npm_limits` (npm และ native), `boolean_nudge_policy`, `npm_docs_examples` | ผ่าน |
| `npm_smoke` | stage 1–5 ผ่าน แล้วหยุดที่ symlink `EPERM` (ข้อจำกัด Windows เดิม) ส่วนหลังจากนั้นไม่ได้รัน |
| `python tests/e2e/run_e2e.py --tier all` | 221/222; `T2-13-2` ไม่ผ่านเพราะ core crates ยังไม่ commit |

Smoke ของ `sculta-server` บน loopback (ด้วยมือ): work limit ตอบ 422 (รอบแรก), `SCULTA_EVAL_TIMEOUT_MS=1` กับ union 400 กล่องตอบ 422 `time limit`, ค่าที่ไม่ใช่ตัวเลขทำให้ exit 2

## Tests not executed and why
- tear tests (`tests/*.tear.ts`): ไม่ได้ติดตั้ง dependency
- CI ยังไม่ได้รันเพราะยังไม่ push; tear tests ไม่ได้รัน
- `sculta-server` กับ `SCULTA_MAX_WORK_FACES`: smoke ด้วยมือเท่านั้น ไม่มี test อัตโนมัติที่ยิง HTTP
- `npm_smoke` ส่วนหลัง symlink: อ่านโค้ดแล้ว เทียบเฉพาะข้อความ ไม่ได้เทียบ `result` ทั้งก้อน
- `npm_smoke` ต้องแก้ข้อความ unknown-argument ของ `inspect` ให้มี `json`

## Baseline comparison
| | ก่อนรอบนี้ | หลัง |
|---|---|---|
| wasm (bytes) | 1,708,064 | 1,712,700 |
| `tools/list` (o200k tokens) | 1,153 | 1,163 |
| `sculta` / `sculta-mcp` Windows | 4,663,296 / 4,703,232 | 4,669,440 / 4,734,976 |

## Security/license review
ไม่เพิ่ม dependency; work limit ลดความเสี่ยงจาก script ที่สร้างงานสะสมจำนวนมาก แต่ปิดเป็นค่าเริ่มต้น

## Migration and rollback
- ไม่มี data migration ทุกอย่างเป็นของใหม่และปิดเป็นค่าเริ่มต้น ยกเว้น `structuredContent` ที่แนบมากับ error เสมอ
- MCP client บางตัวอาจแสดง `structuredContent` แทนข้อความ `content` จึงใส่ข้อความเต็มไว้ใน `message` ด้วย (ยังไม่ได้ลองกับ client จริง)
- rollback: รวมเป็น commit เดียว ย้อนด้วย `git revert`

- `structuredContent` มาจาก MCP spec รุ่นหลัง `2024-11-05` ที่ server ประกาศ และ error ส่งข้อความสองชุด จึงใช้ token เพิ่มทุกครั้งที่ล้มเหลว
- working tree มีการแก้ `repair` ที่ยังไม่ commit ปนอยู่ (ดู `FOLLOWUP_DEC16-19_REPORT.md`)

## สิ่งที่ยังค้างใน Phase 1
- 01: capability registry เต็มรูป (ตอนนี้รายชื่อ export เขียนด้วยมือ), incremental evaluation
- 02: #802; audit fillet/chamfer ครอบคลุมเฉพาะกล่อง ยังไม่ครอบคลุมผิวโค้งหรือผลจาก Boolean
- 05: Python SDK (ตกลงเลื่อน), semantic edits และ batch operations audit แล้ว (ดู `EDIT_BATCH_AUDIT.md`)
- 15: ไม่มีการยกเลิกงาน และหยุด operation หนักตัวเดียวกลางคันไม่ได้

## Findings
1. **#802:** `git bisect` ระหว่าง `17e9091` (ผ่าน) กับ `ab7834c` (ไม่ผ่าน) ชี้ที่ `6b7bdf7` "fix(boolean): preserve touching solids and skip tangent cuts" และยืนยันแล้วว่า parent ของมันผ่าน
   - ที่ `6b7bdf7`: ปิดการเรียก `split_touching_solids` ทั้งสองจุด → ผ่าน; ปิดจุดเดียว → ยังไม่ผ่าน; ปิด `conform_touching_edges` อย่างเดียว → ยังไม่ผ่าน
   - ที่ `94255a6`: ปิดทั้ง split และ conform แล้ว error เปลี่ยนเป็น `SCULTA_BOOLEAN_APPROXIMATE` (ผลต้องขยับ tool) จึงแก้โดยถอด split ออกเฉย ๆ ไม่ได้
   - รอบสอง: รูปทรงนี้เป็นกรณีเสื่อม โพรงลูกบอลแตะผนังทรงกระบอกตามเส้นศูนย์สูตร ผนังตรงนั้นหนาเป็นศูนย์ คู่สามเหลี่ยมที่ตัวตรวจฟ้องคือผนังด้านนอกกับผิวโพรงที่แตะกลางหน้า
   - ปิด split ที่ `94255a6` แล้ว `--repair 1` ก็ยังได้ `SCULTA_BOOLEAN_APPROXIMATE` เพราะ `repair` เชื่อมเฉพาะรอยแตก
   - ทางที่เหลือคือยอมรับผลที่ขยับ tool หรือผ่อนตัวตรวจ self-intersection ทั้งสองทางลดการตรวจความถูกต้อง จึง**ไม่แก้** (`boolean.rs` ไม่เปลี่ยน) และอธิบายไว้ใน `tangent_sphere_cut.rs`; test ยัง `#[ignore]`
   - ยังไม่ได้ส่งข้อมูลนี้ไปที่ issue
2. `sweep(..., scale_end=)` ถูก clamp เป็น [0.05, 10] โดยไม่เตือน (`scale_end=100` ได้ผลเท่ากับ 10)
3. `sweep` ปกติรับ path เกิน 256 จุดได้ (ลอง 300) แต่เมื่อมี `twist`/`scale_end` จำกัดที่ 256
4. ข้อ 2–3 บันทึกไว้เท่านั้น เพราะการแก้จะเปลี่ยนพฤติกรรม

## Known limitations / next approval
- Work limit และ time limit ตรวจหลังจบแต่ละ operation จึงหยุด Boolean หรือ `array` หนักตัวเดียวกลางคันไม่ได้
- `diagnostics` มีเฉพาะ MCP `eval`; ยังไม่มีใน CLI และ HTTP server และยังไม่มี `observed` ตาม CONTRACTS.md
- รอตัดสินใจ: จะส่งผล bisect ไปที่ wrong-nebula/sculta#802 หรือไม่

## ผลบน Linux (2026-12-19)

รันใน Docker บนเครื่องพัฒนา (`rust:1-bookworm`, Rust 1.100.1) กับ clone ใหม่แบบ LF ที่วาง diff ของ working tree ทับ
ไม่ได้ใช้ homeserver: ไม่มี toolchain และเป็น Proxmox ที่รันบริการอยู่

| รายการ | ผล |
|---|---|
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | ผ่าน |
| คำสั่ง test เดียวกับ CI | 695 ผ่าน, 0 fail, 2 ignored |
| `cargo test --release` (ทั้ง default members) | 583 ผ่าน, 0 fail, 2 ignored |
| `boolean_nudge_policy`, `npm_docs_examples` | ผ่าน |
| `npm_smoke` | ผ่านครบ 1–6 รวม symlink confinement ที่ Windows รันไม่ได้ |
| `npm_repair`, `npm_limits` (npm และ native) | ผ่าน |
| `check_local_paths.py` | ผ่าน |
| e2e | 211/222 |

e2e 11 ข้อที่ไม่ผ่าน:
- `bench_efficiency`/token tests: image ไม่มี `tiktoken` จึงไม่ได้ตรวจบน Linux (ผ่านบน Windows)
- `T2-13-2`: core crates ยังไม่ commit
- `T2-13-3`: ค่า pin Linux เก่า (ข้างล่าง)
- `T2-13-5`: compile ใหม่เกินกรอบ 180 วินาที; รันคำสั่งเดียวกันนอกกรอบแล้วผ่าน
- `T3-12`: อยู่ในกลุ่ม workflow รวม (test + build + token + ขนาด) ไม่ได้แยกดูข้อความ error

ขนาด binary บน Linux (toolchain เดียวกัน):

| | `main` 94255a6 | working tree | pin ใน `helpers.py` |
|---|---|---|---|
| `sculta` | 4,112,272 | 4,117,664 | 3,596,472 |
| `sculta-mcp` | 4,106,944 | 4,132,800 | 3,601,872 |

pin Linux ไม่ตรงตั้งแต่ `main` แล้ว จึงไม่ได้แก้ค่า

วิธีรัน node: มีเฉพาะ image Alpine จึง mount glibc จาก rust image ให้ binary native ทำงาน

## รอบ 3: งานเล็ก 6 ข้อ (2026-12-19, base `3e066a2`)

1. `sweep` เตือนเมื่อ `scale_end`/`taper` ถูก clamp เป็น [0.05, 10]; รูปทรงไม่เปลี่ยน
2. diagnostics เพิ่ม `observed` และ `unit` (`faces` หรือ `ms`) สำหรับ work/time limit. ข้อความ error เปลี่ยนแบบเพิ่มท้าย: `(max_work_faces=N, observed=M)`. ค่า `observed` ของ time limit ต่างกันได้ในแต่ละรอบ
3. test fillet/chamfer หลัง union (เท่ากับกล่องชิ้นเดียว), บนทรงกระบอก และบนชิ้นที่ถูกตัด (chamfer แนวตั้งตรงกับปริมาตรคำนวณมือ); ไม่พบข้อบกพร่อง ไม่ได้แก้ kernel. ยังไม่ครอบคลุมขอบโค้งระหว่างผิวโค้งสองผิว
4. ข้อความช่วยเหลือ CLI/server/npm/WASM ระบุ topic `capabilities`
5. pin ใหม่: Linux (`rust:1-bookworm`, rustc 1.100.1) `sculta` 4,119,256 / `sculta-mcp` 4,134,856; Windows 4,670,464 / 4,737,024; WASM 1,712,972 (`wasm-opt` 108 ใน container ชั่วคราว ไม่พบ path ของเครื่อง)
6. หัวรายงานอัปเดตแล้ว

ผลทดสอบ:

| รายการ | Windows | Linux (Docker) |
|---|---|---|
| fmt / clippy `-D warnings` | ผ่าน / ผ่าน | clippy ผ่าน |
| test คำสั่งเดียวกับ CI | 698 ผ่าน, 0 fail, 2 ignored | 699 ผ่าน, 0 fail, 2 ignored |
| npm (ทั้ง npm และ native) | ผ่าน (ไม่ได้รัน `npm_smoke`) | ผ่านครบรวม `npm_smoke` |
| e2e (ก่อน commit) | 221/222: `T2-13-2` เพราะยังไม่ commit | 213/222: ไม่มี `tiktoken` 8 ข้อ และ `T2-13-2` เพราะยังไม่ commit |

ค้างอยู่: path ของ `sweep` จำกัด 256 จุดเฉพาะเมื่อใช้ twist/scale_end; capability registry, incremental evaluation, การยกเลิกงาน, audit semantic edits/batch, #802, Python SDK
