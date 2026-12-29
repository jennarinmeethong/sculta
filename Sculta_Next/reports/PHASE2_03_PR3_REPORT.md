# Implementation report — 03 parametric PR 3: เอกสาร parametric

วันที่: 2026-12-29 | ฐาน: `main` `a70cd96` | branch: `feat/parametric-pr3-model` | สถานะ: **เสร็จ รอ review**

แผน: `PHASE2_03_PARAMETRIC_PLAN.md`

## สิ่งที่เปลี่ยน (เฉพาะ `sculta-cad`)
- `src/model.rs` (ใหม่): `Model::load` อ่านเอกสาร JSON กับ script, `regenerate` สร้างใหม่ทั้งชุดจาก variant และค่าที่ตั้งเพิ่ม, `ModelBuild::export` เขียนไฟล์
- ลำดับการสร้างตามแผน: parameter → sketch → scalar เช่น `sk_hole_x` → ทั้ง script → ตรวจ reference ถ้าขั้นใดไม่ผ่านจะได้ error และไม่มี scene
- `export` เขียนไฟล์ชั่วคราวก่อนแล้วค่อยแทนที่ ไฟล์เดิมจึงไม่เสียถ้าเขียนไม่สำเร็จ
- การสร้างทุกครั้งใช้ `op_cache` ร่วมกัน (32 MiB เท่ากับ `sculta-mcp`)
- `--root`: เอกสาร, script และไฟล์ที่ script โหลด ต้องอยู่ใน root ที่กำหนด

รูปแบบเอกสารอยู่ใน `crates/sculta-cad/README.md`

## บั๊กเดิมที่แก้ใน `params.rs`
- ค่าที่ตั้งถูกปัดเหลือทศนิยม 6 ตำแหน่ง เช่น `1e-7` กลายเป็น 0 ตอนนี้ใช้ค่าเต็ม
- การตั้งค่าเปลี่ยน CRLF เป็น LF ทั้ง script ตอนนี้แก้เฉพาะบรรทัดของ parameter

ทั้งสองข้อมีผลกับ `cad_params` และ `sculta-cad params` ด้วย

## สิ่งที่ปฏิเสธ
| กรณี | ผล |
|---|---|
| หน้าอ้างอิงหาย ถูกแบ่ง หรือกำกวม | error พร้อมชื่อ feature ที่ใช้หน้านั้น |
| sketch ขัดแย้ง | error พร้อมชื่อ constraint |
| สูตรที่ไม่ได้ตัวเลข มีหลายคำสั่ง หรืออ่าน/แก้ scene | error |
| script กำหนดชื่อทับผลของ sketch หรือผลสองตัวชื่อซ้ำ | error |
| field สะกดผิด, `schema_version` อื่น, reference ที่ไม่มี `anchor_tol` | error |
| variant ที่ใช้ parameter ที่ไม่มี หรือเกินช่วงที่ประกาศ | error ตั้งแต่ตอนโหลด |

## ผลตรวจ (Windows)
| รายการ | ผล |
|---|---|
| test ใหม่ `model.rs` | ผ่าน 17 |
| test คำสั่งเดียวกับ CI | 1,232 ผ่าน, 0 fail |
| clippy `-D warnings` / fmt | ผ่าน / ผ่าน |
| e2e | 222/222 (`T2-13-2` ผ่านหลังปรับ `main` ในเครื่องให้ตรงกับ `origin/main`) |

**เทียบผลแบบใช้และไม่ใช้ cache:**
- test ถาวรเปลี่ยนค่า 30 รอบ ได้ mesh เหมือนกันทุก field
- script จาก test เดิม 2,309 ชุดที่สร้าง part ได้ สร้างผ่าน `Model` ชุดละ 2 ครั้ง: เหมือนการรันตรงๆ ทุก field ทั้งหมด

**ไม่ได้รัน:** Linux, WASM, tear tests, OCCT, coverage, fuzz 10,000 operation; ยังไม่ได้วัดเวลาที่ cache ช่วยลด (อยู่ใน benchmark ของ PR 4)

## ข้อจำกัด
- สูตรใน sketch ใช้ได้เฉพาะ parameter ที่เขียนเป็นตัวเลขใน script (`width = 60`) ใช้ค่าที่คำนวณต่อเช่น `half = width / 2` ไม่ได้ ให้เขียน `width / 2` ในสูตรแทน
- sketch แต่ละอันใช้ผลของ sketch อื่นไม่ได้
- sketch ที่ยังมีอิสระเหลือสร้างได้ และรายงานใน `degrees_of_freedom`; ผลจะขึ้นกับจุดเริ่มต้นในเอกสาร
- หน้าสูงเท่ากันสองหน้ายังได้ `split` ตามข้อจำกัดของ PR 1
- ยังไม่มี CLI หรือ MCP tool อยู่ใน PR 4

## พบระหว่างตรวจ (แก้แล้วแยกต่างหาก)
`hull()` เคยให้ mesh ต่างกันทุกครั้งที่รัน script เดิม แก้แล้วใน PR #4 บน GitHub

## การย้อนกลับ
revert ได้ทันที ไม่มีข้อมูลเดิมที่เปลี่ยนรูปแบบ
