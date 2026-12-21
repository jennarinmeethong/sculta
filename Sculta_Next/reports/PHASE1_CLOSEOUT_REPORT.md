# Implementation report — เก็บงานค้าง Phase 1, `sculta-cad` `-32600`, #802

วันที่: 2026-12-20 | base: `b06c0b1` (`main`) | แก้ไข: 2026-12-21 | สถานะ: **commit ในเครื่อง ยังไม่ push**

## Approved scope
`sculta-cad` ตอบ `-32600`, ลองตามคอมเมนต์ใน #802 และเก็บงานค้าง Phase 1 (Python SDK ยังเลื่อนตามที่ตกลงไว้)

## Changes and affected contracts
| งาน | ผล | ไฟล์หลัก |
|---|---|---|
| `sculta-cad --mcp` | บรรทัดที่ไม่ใช่ JSON object ได้ `-32600` | `sculta-cad/src/mcp.rs`, `tests/stdio_requests.rs` |
| `sweep` | เลิกจำกัด 256 จุดเมื่อใช้ `twist`/`scale_end` ให้ตรงกับ `sweep` ปกติ (`tube` ยังจำกัด 256) | `sculta-core/src/curves.rs` |
| fillet ผิวโค้งชนผิวโค้ง | เมื่อวิธีเดิมต้อง clamp หรือปฏิเสธ จะกวาด tool ตามแนวขอบแล้วทำ Boolean: `bevel(sharp,0.03)` บนทรงกระบอกตัดกันได้เต็ม 0.03 ทั้ง union (เดิม 0.0004) และ cut (เดิม 0.0043) | `sculta-core/src/bevel_sweep.rs`, `fillet_chamfer_selectors.rs` |
| diagnostics | `sculta eval --json` (native, npm) และ `sculta-server` `/eval` ที่ล้มมี `diagnostics[]` เพิ่ม; ข้อความเดิมไม่เปลี่ยน | `sculta-lang/src/diagnostics.rs`, `lib/diagnostics.mjs` |
| capability registry | รายชื่อ export มาจากตารางของ exporter (ลำดับในข้อความเปลี่ยน) | `export.rs`, `sculta-lang/src/lib.rs` |
| ยกเลิกกลางคัน | time limit และ `notifications/cancelled` หยุดภายใน operation หนักทุกตัว, rollback และบอก `line N:`; ใช้ได้เฉพาะ native | `sculta-core/src/cancel.rs`, `sculta-mcp/src/main.rs` |
| revision ของ npm | ต่อจากเดิมหลัง WASM เริ่มใหม่ (WASM export และ `continueRevision` ใหม่) | `sculta-wasm`, `lib/edge.mjs`, `bin/sculta-mcp.mjs` |

ข้อจำกัดที่เหลือ:
- หยุดกลางคันไม่ครอบคลุมการเขียนไฟล์ export และการ render ภาพหลัง script จบ; work limit ยังตรวจหลังจบ operation
- npm/WASM ยังหยุดกลางคันไม่ได้ ต้นแบบที่ย้าย WASM ไป worker thread แล้วคืน memory หลังหยุดใช้ได้ แต่ต้องเปลี่ยนสัญญาเดิมที่ปฏิเสธ `SCULTA_EVAL_TIMEOUT_MS` จึงยังไม่ทำ
- fillet ที่แนวรอยต่อพบขอบอื่นที่เลือกไว้เป็นมุม และแนวที่สลับนูน/เว้า ยังถูก clamp แบบเดิม; `between(side,side)` เลือกได้เพียงบางส่วนของรอยต่อ ให้ใช้ `sharp` หรือ `seam`
- fillet แบบกวาดใช้เวลาเพิ่มราว 30–60 ms และได้ face ราวสองเท่า; ผลของ `bevel` ที่เคยถูก clamp อาจกว้างขึ้นจากเดิม (1,092 script ที่ไม่เคยถูก clamp ให้ผลเหมือนเดิมทุกตัว)

## #802 — แก้แล้ว
- สาเหตุ: ทรงกลมรัศมีเท่าทรงกระบอกทำให้ผลมีผิวสองแผ่นสัมผัสกัน ตาข่ายถูกต้องจนถึงขั้นเก็บกวาด แต่ `simplify_coplanar_mesh` ยุบจุดสัมผัสฝั่งผนังทิ้งฝั่งเดียว จุดของฝั่งโพรงจึงไปอยู่กลาง face ของผนัง และ strict mode มองว่าผิวตัดกันแล้ว rollback
- การแก้ (`boolean.rs`): ถ้าการเก็บกวาดปกติได้ผลที่ตัดตัวเองและมีจุดซ้อนตำแหน่ง ให้ทำใหม่โดยไม่ยุบจุดเหล่านั้น ใช้ผลใหม่เมื่อผ่านทั้ง manifold และ self-intersection เท่านั้น
- ทดลอง r = 0.499/0.5/0.501, แกนทรงกระบอก Z/X/Y, หมุนทรงกลม 7 แบบ รวม 63 กรณี ผ่าน strict ทั้งหมด (ไม่มี shifted tool) รวม 89.9° ที่เคยได้ `SCULTA_BOOLEAN_APPROXIMATE`
- `tangent_sphere_cut.rs`: ถอด `#[ignore]` สองข้อ เพิ่ม test เอียง 0–90° และตรวจปริมาตร
- จุดเริ่มของ regression: `6b7bdf7` เพิ่ม `split_touching_solids` ซึ่งสร้างจุดสัมผัสคู่ที่การเก็บกวาดมาทำลายภายหลัง
- ต้นทุน (median 41 รอบ, Windows release, ก่อน → หลัง): aligned 5.07 → 6.02 ms, เอียง 45° 6.68 → 8.30 ms, ไม่มีจุดสัมผัส 2.83 → 2.91 ms; กรณีที่เคยล้มไม่นำมาเทียบ (รวม aligned ความละเอียด 96 ซึ่งเดิมก็ล้ม) วัดก่อนใส่เพดาน budget
- การตรวจ self-intersection ใหม่ใช้เพดาน `OVERLAP_WORLD_BUDGET`; ถ้าตรวจไม่จบจะใช้ผลแบบเดิม
- ทดสอบเส้นทาง Boolean แบบ localized ที่มีตะเข็บ frozen แล้ว (`equal_radius_sphere_cut_on_a_localized_patch`); ไม่มี fix แล้ว test ใหม่ล้ม 4 จาก 5
- tear tests `contact`, `near-contact`, `contact-budget`, `strict-boolean`, `boolean-approximate` ผ่าน (Linux, 100 รอบ)
- ผลของกรณีที่แก้มี face มากกว่ากรณีที่ผ่านอยู่แล้ว (เช่น 1110 เทียบ 894) เพราะเก็บจุดสัมผัสไว้

ร่างคอมเมนต์สำหรับ upstream (**ยังไม่ได้ส่ง**):

> Root cause: the result has two sheets in contact. The mesh is still valid after T-junction repair; `simplify_coplanar_mesh` then collapses the contact vertices on the wall side only, leaving the cavity's vertices inside wall faces, which the strict self-intersection check rejects. Keeping coincident vertices (only when the normal cleanup produces an overlap) fixes all 6 cases in Ekko82's table, a third cylinder axis, and pole tilts up to 90° with no shifted tool. Fix: <commit or PR link>

## Incremental evaluation — ยังไม่ทำ ต้องตัดสินใจ
- session ของ MCP เก็บ scene ไว้อยู่แล้ว `eval` ถัดไปคำนวณเฉพาะคำสั่งใหม่ และ invariants ถูก cache ต่อ part
- memo ของคำสั่งหรือ Boolean ที่เหมือนเดิมจะไม่ hit ถ้าไม่ปรับ `op_id` ใหม่: `Scene::op_counter` เพิ่มทุก operation และถูกเขียนลง `Face.op_id`
- ทางเลือก: (ก) cache ผล Boolean แล้วปรับ `op_id`/lineage ใหม่ ต้องแตะภายใน kernel และเสี่ยงผลต่างแบบเงียบ (ข) ทำพร้อม dependency graph ของ 03 parametric ใน Phase 2 (ค) ตัดออกจาก Phase 1
- ข้อเสนอ: (ข) ยังไม่มีการวัดว่า workload จริงส่งคำสั่งซ้ำบ่อยแค่ไหน (ตัวอย่างเล็ก: sphere + cut + bevel ใช้ราว 16 ms)

## Tests executed
รันที่ commit `4a6bee9`

| รายการ | Windows | Linux (Docker, `rust:1-bookworm`) |
|---|---|---|
| clippy `-D warnings` / fmt | ผ่าน / ผ่าน | clippy ผ่าน |
| test คำสั่งเดียวกับ CI | 727 ผ่าน, 0 fail, 0 ignored | 728 ผ่าน, 0 fail, 0 ignored |
| fuzz 10,000 operation | ผ่าน | ไม่ได้รัน |
| `tests/*.mjs` (WASM และ native) | ผ่านทั้ง 7 ไฟล์ | ผ่านทั้ง 7 ไฟล์ |
| e2e | 221/222 | 220/222 |
| tear tests | ไม่ได้รัน | 91/91 ไฟล์ × 100 รอบ |
| coverage (เกณฑ์ 85%) | ไม่ได้รัน | 89.27% ของบรรทัด |
| OCCT STEP | ไม่ได้รัน | ผ่านทั้งชุด |
| `cargo audit` | ไม่ได้รัน | ไม่พบช่องโหว่ (22 dependencies) |
| Docker image build | - | ผ่าน (12,953,827 bytes) |

- e2e ที่ล้มทั้งสองระบบคือ `T2-13-2` (core crates ต้องตรงกับ `main`) เพราะงานยังไม่รวมเข้า `main`; บน Linux `T2-13-1` ล้มด้วยเพราะ clone ที่ใช้ทดสอบไม่มี branch `main` (ข้อนี้ผ่านบน Windows)
- `npm_smoke` และ `npm_docs_examples` แก้ให้รันบน Windows ได้แล้ว (junction แทน symlink, launcher แทนสคริปต์ `#!`, `tar` ด้วย path สัมพัทธ์)
- เส้นทางกู้คืนของ npm หลัง trap ลองด้วยการจำลองเท่านั้น ไม่มี test อัตโนมัติ

## Baseline (re-pin แล้ว ต้องการการยอมรับ)
| bytes | ก่อน | หลัง |
|---|---|---|
| `sculta` Windows / Linux | 4,670,464 / 4,119,288 | 4,843,008 / 4,275,680 |
| `sculta-mcp` Windows / Linux | 4,724,224 / 4,139,896 | 4,942,848 / 4,319,472 |
| `wasm/sculta.wasm` | 1,712,996 | 1,741,179 |

`tools/list` ไม่เปลี่ยน (1,179 `o200k_base` tokens)

## Migration and rollback
ไม่มี data migration; `git revert` ได้ทั้งก้อน ต้อง build WASM ใหม่เมื่อย้อน
