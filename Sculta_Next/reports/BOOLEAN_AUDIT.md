# Audit report — Boolean kernel after upstream merge (Phase 1, prompt 02)

วันที่: 2026-12-19 | HEAD: `e2228bb` (`main`) | สถานะ: **ตรวจเสร็จ ไม่มีการแก้ kernel ยังไม่ commit**

## ขอบเขต
ทบทวน diff ของ `boolean.rs` / `boolean/boxes.rs` จาก merge `06f7a6d` ร่วมกับการทดสอบแบบ black-box และเทียบกับ build ก่อน merge (`06f7a6d^1`)
**ไม่ใช่** การอ่านทีละบรรทัดทั้ง 8,422 บรรทัด และไม่ได้ตรวจ performance, เส้นทาง MCP/WASM หรือขนาด binary บน Linux

## ผลการรัน
| รายการ | ผล |
|---|---|
| `python tests/e2e/run_e2e.py --tier all` (release) | 222/222 ผ่าน |
| `cargo test --locked --release -p sculta-core -p sculta-lang --no-fail-fast` | 514/514 ผ่าน |
| Probe กรณีสัมผัส edge/vertex/face, cavity, tangent, thin overlap, พิกัดไกล, สเกลใหญ่ (16 ข้อ รวมกล่องหมุนสุ่ม 40 ชุด) | ผ่านทั้งหมด (เทียบปริมาตร + WT/NM/B) |
| สุ่มคู่ box/cyl/sphere/cone/torus 4 seed รวม 1,200 คู่ | ไม่พบปริมาตรผิดแบบเงียบ (ตรวจ d+n=p, u=p+q−n); ไม่มี warning `APPROXIMATE` ปรากฏ |

## Findings
ใน 1,200 คู่ รุ่นปัจจุบันปฏิเสธเพิ่ม 3 เคสที่ build ก่อน merge รับ (ไม่นับเคสตัดตัวเองจนว่าง ซึ่งทั้งสองรุ่นปฏิเสธถูกต้อง)
ใน strict mode (ค่าเริ่มต้นของ CLI และ MCP) ทุกเคส rollback
ส่วน `--no-strict` (ลองกับ F1) คืน part ที่ผิวตัดกันเอง โดยขึ้นสถานะ `ERR`, `WARN` และ exit code 0
(แก้จากฉบับแรกที่ระบุว่า non-strict ก็ rollback ซึ่งผิด)

### F1, F2 — regression จริง
ทรงกลมรัศมีเท่ากระบอก อยู่บนแกนเดียวกัน (ผิวสัมผัสกันเป็นวงกลม)

```
a = cyl(0.5,1) | move(0,-0.5,0.25) | cut(sphere(0.5) | rot(0,90,0) | move(0,-0.5,0))
a = cyl(0.5,1) | rot(0,90,0) | move(0,1.0,-0.5) | cut(sphere(0.5) | rot(90,0,0) | move(0.25,1.0,-0.5))
```
- ก่อน merge: `WT=ok NM=0 B=0 vol=0.345`; import mesh นั้นเข้ารุ่นปัจจุบันก็ผ่าน จึงเป็นผลจาก kernel ไม่ใช่ validator ที่เข้มขึ้น
- ปัจจุบัน: `self-intersecting surface on result`
- **Workaround:** เปลี่ยนรัศมีทรงกลมเป็น 0.499 หรือ 0.501 (ลองแล้ว 0.49/0.499/0.501/0.51 ผ่านทั้งสองเคส)

### F3 — ไม่นับเป็น regression
```
a = sphere(0.5) | move(-0.5,0.25,0.5) | cut(sphere(0.5) | rot(0,90,0) | move(-0.5,0.25,0.5))
```
ทรงกลมสองลูกซ้อนกันสนิทแต่ tessellation ต่างทิศ ผลเป็นเศษบางมาก (vol≈0.0016) build ก่อน merge รับ แต่เมื่อ export OBJ แล้ว import กลับ ทั้งรุ่นเก่าและใหม่ปฏิเสธ (อาจมีผลจากความละเอียดตัวเลขใน OBJ)

## ที่มา
- `upstream` tip ที่ merge (`06f7a6d^2`) ก็พังทั้ง 3 เคส จึงมาจาก upstream ไม่ใช่การ merge ของ fork
- ค้นแบบ binary search บน commit ของ `crates/sculta-core/src` พบจุดแรกที่พังที่ `ab7834c` (integration ของ #418) เป็น merge commit (parents `b23b6f3`, `17e9091`) จึงยังระบุ commit ย่อยไม่ได้
- ลองปิด `split_touching_solids`, `conform_touching_edges` และการแยก tag ตาม `op_id` ใน scratch copy แล้วไม่หาย **root cause ยังไม่ทราบ**

## ข้อสังเกตอื่น (จากการอ่านโค้ด ยังไม่ได้ทดสอบ)
เส้นทาง perturbation retry คืนผลว่างเมื่อผล cut/intersect บางกว่า `5e-4 × ขนาด tool + 1e-4` (normalized) เป็นพฤติกรรมที่มีมาก่อน merge

## ติดตามผล (อนุมัติแล้ว)
- เพิ่ม `crates/sculta-lang/tests/tangent_sphere_cut.rs`: F1/F2 เป็น `#[ignore]` และมี test ปกติสำหรับรัศมี 0.499/0.501
  - อัปเดต 2026-12-20: แก้ #802 แล้ว test ทั้งหมดรันจริง ไม่มี `#[ignore]` (ดู `PHASE1_CLOSEOUT_REPORT.md`)
  - ณ เวลาตรวจ: ปกติ 1 passed, 2 ignored; `-- --ignored`: 2 failed ตามที่คาด; fmt และ clippy (`sculta-lang`) ผ่าน
- ร่าง issue อยู่ที่ `UPSTREAM_ISSUE_DRAFT.md` — ส่งแล้ว: https://github.com/wrong-nebula/sculta/issues/802
