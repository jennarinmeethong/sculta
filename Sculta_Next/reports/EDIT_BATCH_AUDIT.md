# Audit: semantic edits และ batch operations (prompt 05)

วันที่: 2026-12-20 | base: `51eb36d` | สถานะ: commit พร้อมรายงานนี้ (ยังไม่ push) | ส่วน audit ไม่เปลี่ยน behavior; ข้อเสนอ 1–3 ทำแล้ว (ดูหัวข้อสุดท้าย)

## วิธีตรวจ
- ส่ง `tools/call` ชุดเดียวกันให้ `sculta-mcp` native และ `bin/sculta-mcp.mjs` (npm, WASM); ผลด้านล่างตรงกันทั้งสองตัว
- เพิ่ม test 5 ข้อใน `crates/sculta-mcp/src/main.rs` (native); รอบ audit รันเฉพาะ `sculta-mcp` ผลชุดเต็มอยู่หัวข้อสุดท้าย

## สิ่งที่มีอยู่
| ความสามารถ | ทำผ่าน |
|---|---|
| แก้ part เดิม | กำหนดชื่อเดิมใหม่ `p = p \| op`, `del("p")` |
| batch | `eval` หนึ่งครั้งรับหลายคำสั่ง เป็น transaction เดียว และเป็น undo ขั้นเดียว |
| ย้อน | `tx` `checkpoint` / `rollback` / `undo` / `reset` |
| เลือกขอบ | semantic selector |

## เทียบกับข้อกำหนด
| ข้อกำหนด | ที่มา | ผล |
|---|---|---|
| Transactions atomic | 05, CONTRACTS | **ผ่าน** สำหรับ scene: คำสั่งใดล้ม part, ตัวแปร, revision, undo และ checkpoint ที่สร้างใน `eval` นั้นกลับเป็นเดิม ทั้ง `strict` true และ false |
| Never return success on partial failure | CONTRACTS | **ผ่าน**: export ล้มหลัง eval ได้ error ที่บอกว่า eval ถูกเก็บไว้แล้ว |
| Never return success / atomic ของไฟล์ export | CONTRACTS | **บางส่วน**: เมื่อ `out` มีหลายไฟล์และไฟล์ที่สองล้ม ไฟล์แรกยังอยู่บนดิสก์ |
| อ้างชื่อที่ไม่มี | 05 | **ผ่าน**: `del`, `rollback`, `inspect`, selector และชื่อ part ที่ไม่มี เป็น error ทั้งหมด |
| Diagnostic codes | CONTRACTS | **บางส่วน**: ชื่อหรือ selector ที่ไม่รู้จักได้ `INVALID_INPUT` และ `entity_ids` ว่าง; ไม่เคยส่ง `AMBIGUOUS_REFERENCE` (ยังไม่ได้ตรวจว่ามีกรณีกำกวมจริงหรือไม่) |
| Optimistic revision checks / `STALE_REVISION` | CONTRACTS | **ไม่มี**: ไม่มี tool ใดรับ revision ที่คาดไว้ และ response ไม่มีฟิลด์ revision (มีในข้อความบางกรณี) |
| Idempotency for retries | CONTRACTS ("where feasible") | **ไม่มี**: `a = a \| move(1,0,0)` สองครั้งย้ายสองครั้ง |

`sculta-server` สร้าง `Scene` ใหม่ทุก request (`handle_eval`) จึงไม่มีปัญหาข้าม request (อ่านจากโค้ด ไม่ได้ยิง HTTP)

## Findings
1. **Retry หลัง export ล้ม** ถ้า client ส่ง `eval` เดิมทั้งก้อนซ้ำ การแก้แบบสัมพัทธ์จะถูกใช้สองครั้ง ข้อความ error บอกว่า eval สำเร็จแล้ว (`scene at rN`) วิธีที่ถูกคือเรียก `export` อย่างเดียว
2. **JSON-RPC batch (array) ถูกเมินเงียบ** ทั้ง native และ npm ไม่ตอบ error; client ที่ส่งแบบนี้จะรอจนหมดเวลา server ประกาศ `2024-11-05`; ยังไม่ได้ตรวจกับ spec ว่ารุ่นนั้นบังคับให้รับ batch หรือไม่
3. **ไม่มีการคำนวณ part ที่พึ่งกันใหม่** `b = a | move(...)` แล้วเปลี่ยน `a` ค่า `b` ไม่เปลี่ยน
4. **ไม่มี rename และการแก้พารามิเตอร์ของ part** ต้องส่ง geometry ใหม่ ข้อนี้เป็นงานของ Phase 2 (03 parametric)

## ข้อเสนอ (ต้องอนุมัติ เพราะแตะ contract)
| ลำดับ | งาน | ขนาด |
|---|---|---|
| 1 | ตอบ JSON-RPC error (`-32600`) เมื่อได้ array แทนการเมิน | เล็ก |
| 2 | `eval` และ `tx` รับ `expected_revision` (ไม่บังคับ) ได้ `STALE_REVISION` เมื่อไม่ตรง และส่ง revision ใน `structuredContent` แก้ปัญหา retry ซ้ำได้ด้วย | กลาง |
| 3 | เขียนในเอกสารว่าไฟล์ export ไม่ atomic และให้ retry ด้วย `export` | เล็ก |

ไม่เสนอ tool ใหม่สำหรับ semantic edits หรือ batch: `eval` ครอบคลุมแล้ว

## แก้แล้ว (อนุมัติ 2026-12-20)
1. บรรทัดที่ไม่ใช่ JSON object (รวม batch array) ได้ `-32600` กับ `id: null` ทั้ง native และ npm
2. `eval` และ `tx` รับ `expected_revision` (ไม่บังคับ) ค่าไม่ตรงได้ `STALE_REVISION` โดยไม่เปลี่ยนอะไร
3. เอกสาร `docs/reference/apis.md` ระบุการใช้ และว่าไฟล์ export ไม่ atomic

ที่เปลี่ยนใน core เพื่อให้การตรวจเชื่อถือได้:
- `eval` ที่เปลี่ยนแค่ตัวแปรเพิ่ม revision (จึงอาจเห็น render/export เป็น stale)
- `tx reset` ไม่ตั้ง revision กลับเป็น 0 แต่เพิ่มต่อจากเดิม

ต่างจากข้อเสนอ: ไม่ส่ง revision ใน `structuredContent` ของ response ที่สำเร็จ เพราะ client บางตัวอาจแสดงแทนข้อความผลลัพธ์ อ่านได้จาก `sync: rev=rN` ของ `inspect` หรือ `observed` ใน error

`tools/list`: 1,163 → 1,179 `o200k_base` tokens (cap 1,200), 3,617 → 3,695 B

ยังค้าง:
- npm: เมื่อ WASM trap แล้วเปิด session ใหม่ revision เริ่มจาก 0 อีกครั้ง
- `sculta-cad` MCP ยังเมิน batch array แบบเดิม (อ่านจากโค้ด)
- `sculta-print --mcp` ตอบ `-32600` อยู่แล้ว (อ่านจากโค้ด)
- `tools/list` เหลือ 21 tokens ก่อนถึง cap

## ผลทดสอบหลังแก้ (ก่อน commit)
| รายการ | Windows | Linux (Docker) |
|---|---|---|
| fmt / clippy `-D warnings` | ผ่าน / ผ่าน | clippy ผ่าน |
| test คำสั่งเดียวกับ CI | 705 ผ่าน, 0 fail, 2 ignored | 706 ผ่าน, 0 fail, 2 ignored |
| `cargo test --release` | ไม่ได้รันแยก | 594 ผ่าน, 0 fail, 2 ignored |
| npm (npm และ native) | ผ่าน; `npm_smoke` หยุดที่ symlink `EPERM` | ผ่านครบรวม `npm_smoke` |
| e2e | 220/222: `T2-13-2` เพราะยังไม่ commit; `T3-11` ยอด token รวมเก่า แก้แล้วรันข้อนั้นซ้ำผ่าน | 212/222: ไม่มี `tiktoken` 8 ข้อ, `T2-13-2`, `T2-13-5` (เกินกรอบเวลา; คำสั่งเดียวกันนอกกรอบผ่าน) |

ขนาดใหม่: Windows `sculta-mcp` 4,724,224; Linux `sculta` 4,119,288, `sculta-mcp` 4,139,896; WASM 1,712,996

หลังตารางนี้เพิ่ม `crates/sculta-mcp/tests/stdio_requests.rs` (batch array และ scalar ผ่าน binary จริง); รันเฉพาะไฟล์นี้บน Windows
