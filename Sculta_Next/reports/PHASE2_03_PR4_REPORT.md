# Implementation report — 03 parametric PR 4: CLI, MCP และ benchmark

วันที่: 2026-12-29 | ฐาน: PR 3 (`74cf18a`) | branch: `feat/parametric-pr4-cli-mcp` | สถานะ: **เสร็จ รอ review**

แผน: `PHASE2_03_PARAMETRIC_PLAN.md` (PR สุดท้ายของแผน 03)

## สิ่งที่เปลี่ยน (เฉพาะ `sculta-cad`)
- คำสั่ง `sculta-cad model <document.json> [--variant] [--set] [--out] [--view] [--size] [--json]`
- MCP tool `cad_model` หนึ่งตัว รับค่าชุดเดียวกัน และปฏิเสธชื่อหรือชนิดของค่าที่ผิด แทนการข้ามไปเงียบๆ
- ทั้งสองทางเรียก `ModelRequest::run` ตัวเดียวกัน ผลและไฟล์จึงตรงกัน
- การเรียก `cad_model` ใน server เดียวกันใช้ cache ร่วมกัน (32 MiB); CLI เริ่ม process ใหม่ทุกครั้งจึงไม่ได้ใช้ข้ามการรัน
- `--root` ตรวจเอกสาร, script, ทุกไฟล์ที่ script โหลด และไฟล์ output
- ตัวอย่างใช้งานได้จริง `examples/plate.json` และ benchmark `examples/model_bench.rs`

## บั๊กเดิมที่แก้
`workplane.rs`: จุดกลางและพื้นที่ของหน้าอ้างอิงต่างกันระดับ 1e-15 ในแต่ละครั้ง เพราะรวมค่าตามลำดับสุ่มของ `HashMap` ตอนนี้ได้ค่าเดิมทุกครั้ง มีผลกับ `cad_resolve_workplane` ด้วย

## Benchmark
`cargo run --release -p sculta-cad --example model_bench` (Windows, ค่ากลางจาก 15 ครั้ง, เปลี่ยนเป็นค่าใหม่ทุกครั้ง)

| ชิ้นงาน | แก้ | ไม่ใช้ cache (ms) | ใช้ cache (ms) | เร็วขึ้น |
|---|---|---:|---:|---:|
| plate | width | 0.69 | 0.89 | 0.8x |
| plate | bore | 0.66 | 0.81 | 0.8x |
| plate | rib | 0.65 | 0.28 | 2.4x |
| housing | width | 51.42 | 8.49 | 6.1x |
| housing | bore | 50.92 | 7.28 | 7.0x |
| housing | lid | 50.68 | 1.24 | 41.0x |
| housing | knob | 50.57 | 43.90 | 1.2x |

- ช่อง "ใช้ cache" รวมเวลาแก้ sketch และตรวจ reference ด้วย ส่วนช่อง "ไม่ใช้ cache" รันเฉพาะ script
- ชิ้นงานเล็กอาจช้าลงเล็กน้อย (ไม่เกิน 0.2 ms) และถ้าแก้ส่วนที่หนักที่สุดเอง เช่น `knob` จะแทบไม่ได้ประโยชน์
- โปรแกรมเทียบ mesh กับการรันแบบไม่ใช้ cache ทุกครั้ง และหยุดถ้าต่างกัน
- ผ่าน MCP จริง (housing, เปลี่ยน `lid`): ครั้งแรก 67 ms ครั้งต่อไป 1.5–1.7 ms
- `cad_model` เพิ่มคำอธิบาย tool 196 token (`o200k_base`) รวม 9 tool เป็น 1,282 token เฉพาะผู้ที่เปิด `sculta-cad --mcp`; `sculta` และ `sculta-mcp` ขนาดเท่าเดิม

## ผลตรวจ (Windows)
| รายการ | ผล |
|---|---|
| test ใหม่ `model_cli_mcp.rs` | ผ่าน 7 |
| test คำสั่งเดียวกับ CI | 1,239 ผ่าน, 0 fail |
| clippy `-D warnings` / fmt | ผ่าน / ผ่าน |
| e2e | 222/222 |

ผลจาก CLI และ MCP ตรงกันทุก field และไฟล์ STEP, GLB, STL, PNG เหมือนกันทุก byte; export ผ่านครบ 19 format

**ไม่ได้รัน:** Linux, WASM, OCCT, coverage, fuzz 10,000 operation, export `.blend`

## ข้อจำกัด
- `sculta-cad model` ไม่มี `--root` เหมือนคำสั่ง CLI อื่น; การจำกัดไฟล์มีเฉพาะ MCP
- CLI สร้างได้ครั้งละหนึ่ง variant
- ผลจาก `cad_model` ไม่มี `face_indices` ของหน้าอ้างอิง เพราะยาวและใช้ไม่ได้ถ้าไม่มี mesh

## นอกขอบเขตของแผน 03
sketch แบบ 3D, เส้น/ส่วนโค้ง/มุม, การลากใน UI และ parametric ผ่าน npm/WASM

## การย้อนกลับ
revert ได้ทันที ไม่มีข้อมูลเดิมที่เปลี่ยนรูปแบบ
