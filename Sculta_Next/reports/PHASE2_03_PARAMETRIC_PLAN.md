# แผน Phase 2 — 03 parametric

วันที่: 2026-12-26 | ฐาน: `f83f6d2` (`main`, รวม upstream v0.5.1) | สถานะ: **อนุมัติแล้ว 26 ธ.ค.; PR 1–3 เสร็จ ดู `PHASE2_03_PR1_REPORT.md`, `PHASE2_03_PR2_REPORT.md` และ `PHASE2_03_PR3_REPORT.md`**

## สรุป
- upstream v0.5.x มีชิ้นส่วนหลักแล้ว: ตัวแก้ sketch, การอ้างอิงหน้า, parameter และ cache ของ operation งานนี้จึงเป็นการ **แก้จุดที่ผิดแบบเงียบ แล้วเชื่อมชิ้นส่วนเข้าด้วยกัน** ไม่ใช่สร้างใหม่
- Incremental evaluation ที่ `PHASE1_CLOSEOUT_REPORT.md` เสนอให้ทำใน Phase 2 **upstream ทำแล้ว** (`293f91b`, `sculta-core/src/op_cache.rs`) จึงตัดออกจากแผน
- งานเกือบทั้งหมดอยู่ใน `sculta-cad` ซึ่งเป็น opt-in ไม่เปลี่ยนความหมายของ DSL และไม่เพิ่ม tool ให้ `sculta-mcp`

## สิ่งที่มีอยู่
| ขอบเขตใน `03-parametric.md` | สถานะ | หลักฐาน | ที่ขาด |
|---|---|---|---|
| Sketch constraints | บางส่วน | `sculta-cad/src/sketch_solver.rs` `solve_sketch`, tool `cad_solve_sketch` | มีแค่จุด วงกลม สี่เหลี่ยม; ไม่มีเส้น ส่วนโค้ง มุม ขนาน ตั้งฉาก; ผลไม่เชื่อมกับ script |
| Dimensions | บางส่วน | constraint แบบ driving/reference | ค่าเป็นตัวเลขเท่านั้น อ้าง parameter ไม่ได้ |
| Expressions | มี | scalar, `def`, ternary ใน `sculta-lang/src/pipeline.rs` | - |
| Dependency graph | ไม่มี | parser คำนวณทันทีขณะอ่าน ไม่มี AST | ไม่รู้ว่า parameter ไหนกระทบ part ไหน |
| Feature history | บางส่วน | ตัว script; `tx` undo/checkpoint | ไม่มีรายการ feature ที่สอบถามได้ |
| Stable references | บางส่วน | `sculta-cad/src/workplane.rs` `resolve_face_reference`, tool `cad_resolve_workplane` | เลือกหน้าผิดแบบเงียบได้ (ข้อ 1 ด้านล่าง) |
| Regeneration | บางส่วน | `sculta-cad/src/params.rs` `eval_with_params`, tool `cad_params` | ไม่รวม sketch และ reference; ไม่ได้เปิด `op_cache` |
| Variants | บางส่วน | `diff_params` | ไม่มีชุดค่าที่ตั้งชื่อและบันทึกได้ |

test ของ `sculta-cad` รันใน CI แล้ว (`ci.yml` บรรทัด 29) ต่างจากที่ `PHASE0_AUDIT.md` บันทึกไว้

## ผลทดลอง
ใช้ binary `release` ที่มีอยู่ในเครื่อง (`sculta`/`sculta-mcp` build 25 ธ.ค. 23:38, `sculta-cad` 26 ธ.ค. 08:12) ยังไม่ได้รันชุด test ของ repo ในรอบนี้

ทำได้ถูกต้องแล้ว: แผ่นที่เขียน `hx = width/2 - edge` เปลี่ยน `width` 60 → 80 แล้วรูย้ายไป x = 34 และยังกว้าง Ø4.000

| # | สิ่งที่ลอง | ผลจริง | ที่ควรเป็น |
|---|---|---|---|
| 1 | อ้างหน้าบนของ boss (`anchor_hint` z=3) แล้วลบ boss | `resolved` ไปที่หน้าฐาน z=1 | `missing` |
| 2 | ส่ง `a = b + 1`, `b = a + 1`, `p = box(a,b,1)` ซ้ำใน session ที่มี `b` ค้างอยู่ | สำเร็จทั้งสองครั้ง แต่ปริมาตรโตจาก 42 เป็น 72 | ตรวจพบว่าเป็นวงจร |
| 3 | ระยะ 10 จากจุดคงที่ โดยจุดเริ่มต้นซ้อนกัน | `conflicting` | แก้ได้ เพราะมีคำตอบ |
| 4 | `radius = -2` หรือความกว้างสี่เหลี่ยม -5 | แก้สำเร็จ ได้ค่าติดลบ | ปฏิเสธ |
| 5 | constraint ซ้ำที่ค่าตรงกัน (`x=5` สองข้อ) | `fully_constrained` ไม่มีคำเตือน | บอกว่าข้อใดซ้ำ |
| 6 | `edge = 8` ไม่ได้ประกาศช่วง แล้วตั้งเป็น 30 | ปฏิเสธ เพราะเกิน 24 ที่ระบบเดาเอง | รับ เพราะผู้ใช้ไม่ได้ตั้งเพดาน |
| 7 | `w = 10` แล้ว `w = 20` ตั้งค่าเป็น 15 | รายงานว่าเปลี่ยน แต่แก้เฉพาะบรรทัดแรก ค่าที่ใช้จริงยังเป็น 20 | ปฏิเสธชื่อที่ซ้ำ |
| 8 | anchor `left` บนจุด | ไม่สนใจ anchor แล้วแก้ต่อ | ปฏิเสธ |

ใน `sculta-mcp` การส่ง `width = 80` บรรทัดเดียวไม่สร้าง part ใหม่ ข้อนี้เป็นพฤติกรรมตามแบบของ DSL ไม่ใช่บั๊ก และแผนนี้ไม่เปลี่ยน

`op_cache` กับ 6 part (วัดครั้งเดียว ใช้ดูแนวโน้มเท่านั้น): ครั้งแรก 36 ms, ส่งซ้ำ 14 ms, เปลี่ยน 1 มิติ 22 ms

## แนวทาง
1. **สร้างใหม่ทั้ง script ทุกครั้ง แล้วให้ `op_cache` ลดเวลา** ไม่ข้ามคำสั่งตาม dependency graph ถ้า graph พลาด ผลที่ได้จะแค่รายงานไม่ครบ แต่ geometry ไม่ผิด
2. **Graph ใช้เพื่อรายงานและตรวจวงจร** วิเคราะห์จาก token ของคำสั่งระดับบนสุด คำสั่งที่วิเคราะห์ไม่ได้ เช่น `include` ให้ถือว่าขึ้นกับทุกอย่างและบอกไว้ในรายงาน
3. **วงจรตรวจเฉพาะในโหมด parametric** ชื่อที่ถูกอ่านก่อนกำหนดค่าใน script เดียวกันถือว่าผิด ส่วน `a = a | cut(...)` หลังมี `a` แล้วยังใช้ได้
4. **ตำแหน่งอ้างอิงเขียนเป็นสูตรได้** เช่น `[0, 0, "thick/2"]` จึงใช้ระยะคลาดเคลื่อนที่แคบได้แม้หน้าจะย้ายตาม parameter

รูปแบบเอกสารที่เสนอ (ชื่อยังเปลี่ยนได้):

```json
{
  "schema_version": "1",
  "script": "plate.sculta",
  "sketches": { "sk": { "entities": [], "constraints": [
    { "kind": "distance_x", "name": "edge", "a": {"entity": "plate", "anchor": "left"},
      "b": {"entity": "hole_l"}, "value": "edge" } ] } },
  "references": [ { "id": "top", "part": "plate", "expected_normal": [0, 0, 1],
    "anchor": [0, 0, "thick/2"], "anchor_tol": 0.01, "dependent_features": ["boss"] } ],
  "variants": { "wide": { "width": 80 } }
}
```

ลำดับการสร้าง: parameter → sketch → ส่งผลเข้า script เป็น scalar เช่น `sk_hole_l_x` → สร้าง scene ใหม่ → ตรวจ reference ถ้าขั้นใดไม่ผ่านจะไม่คืน scene และไม่เขียนไฟล์

## งานแยกเป็น PR
| PR | งาน | ไฟล์หลัก | เกณฑ์ผ่าน |
|---|---|---|---|
| 1. แก้จุดที่ผิดแบบเงียบ | ข้อ 1 และ 3–8: เพิ่ม `anchor_tol`, `redundant_constraints`, ขยับจุดเริ่มแบบกำหนดตายตัว, ปฏิเสธขนาดติดลบ, บังคับเฉพาะช่วงที่ประกาศ, ปฏิเสธ parameter ซ้ำ | `sketch_solver.rs`, `workplane.rs`, `params.rs` | test ใหม่ของทุกข้อล้มก่อนแก้และผ่านหลังแก้; test เดิมผ่านหมด |
| 2. Dependency graph | ฟังก์ชันวิเคราะห์คำสั่งใน `sculta-lang` และรายงานผลกระทบกับวงจรใน `sculta-cad` | `sculta-lang` (ไฟล์ใหม่), `sculta-cad/src/deps.rs` | พบวงจรข้อ 2; ลำดับถูกเมื่อมี `def`, comprehension และการกำหนดซ้ำ; ไม่รายงานวงจรผิดกับ script ที่รันผ่านใน `docs/`, `bench/` และ test เดิม |
| 3. เอกสาร parametric | อ่านเอกสาร, sketch ที่ใช้สูตร, สร้างใหม่แบบ atomic, variants, ใช้ `op_cache` ร่วมกัน | `sculta-cad/src/model.rs` | เปลี่ยน `width` แล้วรูย้ายแต่รัศมีคงเดิม; reference หาย แยก หรือกำกวมแล้วล้มโดยไม่เขียนไฟล์; ผลตรงกับการสร้างแบบไม่ใช้ cache |
| 4. ช่องทางใช้งาน | `sculta-cad model` และ tool `cad_model` หนึ่งตัว พร้อมเอกสารและ benchmark | `main.rs`, `mcp.rs`, README | CLI กับ MCP ให้ผลตรงกัน; `--root` ครอบคลุมทุก path ในเอกสาร |

PR 2 กับ 3 ขึ้นกับ PR 1 และ PR 4 ขึ้นกับ PR 3 ทุก PR ต้องผ่าน clippy, fmt, test, e2e และเพดานขนาดเดิมของ core

**ไม่ทำในรอบนี้:** sketch 3 มิติ, เส้น/ส่วนโค้งและ constraint มุม, แก้ขนาดด้วยการลากใน UI, parametric บน npm/WASM, เปลี่ยนพฤติกรรมของ `sculta-mcp`

## ตัวแก้ constraint
เสนอให้ใช้ตัวที่มีอยู่ต่อ (ข้อมูลของ SolveSpace และ OCCT มาจากความรู้ทั่วไป ยังไม่ได้ตรวจกับต้นทาง)

| ทางเลือก | ข้อดี | ข้อเสีย |
|---|---|---|
| `solve_sketch` เดิม | pure Rust ไม่มี dependency ใหม่ | ชนิด constraint น้อย และใช้ Jacobian เชิงตัวเลข |
| SolveSpace (`libslvs`) | constraint ครบกว่า; GPLv3 เข้ากับ license ของ repo | ต้อง build C++ และยุ่งกับ WASM |
| OCCT | แข็งแรงด้าน B-Rep | ขนาดใหญ่ และไม่มีตัวแก้ constraint ของ sketch โดยตรง |

ควรทบทวนเมื่อมีงานจริงที่ต้องใช้เส้น ส่วนโค้ง หรือมุม

## สัญญาที่เปลี่ยนและการย้อนกลับ
- field ใหม่เป็นแบบเพิ่ม ผู้เรียกเดิมไม่ต้องแก้
- **พฤติกรรมที่เปลี่ยนใน PR 1:** ขนาดติดลบ, anchor ผิดชนิด และ parameter ชื่อซ้ำ จะได้ error แทนผลที่ผิด; ช่วงที่ระบบเดาเองเป็นเพียงคำแนะนำสำหรับ slider
- `anchor_hint` ที่ไม่มี `anchor_tol` ยังเลือกหน้าแบบเดิม แต่ผลจะบอกระยะห่างเพิ่ม ส่วนเอกสาร parametric บังคับให้มี `anchor_tol`
- ไม่มี data migration; revert ทีละ PR ได้โดยเริ่มจาก PR หลังสุด

## ความเสี่ยง
- upstream แก้ `sculta-cad` บ่อย จึงควรทำ PR เล็กและเสนอ PR 1 กลับไป upstream เพื่อลด conflict (จะถามก่อนส่ง)
- การวิเคราะห์จาก token อาจตามไวยากรณ์ใหม่ไม่ทัน จึงต้องมี test ที่ไล่ script จริงใน `docs/`, `bench/` และ test เดิม (`examples/` มี `.sculta` เพียงไฟล์เดียว)
- การขยับจุดเริ่มอาจเลือกคำตอบคนละด้านเมื่อมีหลายคำตอบ จึงขยับเฉพาะเมื่อ Jacobian เสื่อม และต้องให้ผลเดิมทุกครั้ง

## ขออนุมัติ
1. ใช้ตัวแก้ constraint เดิมต่อ
2. เก็บเอกสาร parametric เป็น JSON แยกจาก `.sculta`
3. พฤติกรรมที่เปลี่ยนใน PR 1
4. เริ่ม PR 1
