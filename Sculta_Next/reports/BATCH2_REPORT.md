# Implementation report — Batch 2: wasm blob truth, e2e Windows, fmt gate, Docker hardening

วันที่: 2026-12-13 | สถานะ: **implementation + verification เสร็จทั้ง 4 ข้อ (A–D) — commit ครบในเครื่อง, ยังไม่ push (รอ approval)**

## Commits (local main, ยังไม่ push)
| # | Commit | Scope | ไฟล์ |
|---|---|---|---|
| A | `cd1d3c2` | wasm blob ใหม่จาก source → `wasm-opt -Oz` จริง **1,487,426 B**; แก้ claim "~0.8 MB"/786,102 B ทุกที่ใน docs | 14 |
| C | `10dd4b9` | e2e helpers cross-platform (`.exe` suffix, `platform.system()`, threaded `_read_line` แทน `select.select`) + wasm baseline 1,487,426 | 3 |
| B | `9e35b46` | `cargo fmt --all` ทั้ง repo (~87 ไฟล์, formatting-only) + CI job `rust-fmt` | 88 |
| D | `262bc24` | bearer auth opt-in (`SCULTA_AUTH_TOKEN`) + non-root Dockerfile + แก้ build breakage เดิม + แก้ claim ขนาด image เก่า | 6 (+186/−15) |

หมายเหตุ: `Sculta_Next/reports/PHASE0_AUDIT.md` (บันทึกประวัติ) ไม่แก้ตามเดิม — claim "<5 MB" ในไฟล์นั้นคือ snapshot ณ ตอน audit

## Verification (รันจริงทั้งหมด)
- **A**: rebuild wasm จาก source (`--locked`, wasm-release, simd128, remap-path-prefix) → `wasm-opt -Oz` → smoke test ผ่าน node script (30 exports, zero imports); release workspace suite ผ่าน
- **C**: `py_compile` ผ่าน (Python 3.14.11); helpers logic ตรวจแล้ว — **หมายเหตุ: ยังไม่ได้รัน e2e suite เต็มบน Windows** (ดู open findings #3)
- **B**: `cargo fmt --all --check` EXIT=0; release tests + clippy `-D warnings` ผ่านหลังfmt (พิสูจน์ว่าไม่มี semantic drift)
- **D**: `cargo test --release -p sculta-server` 8/8 (รวม 3 เทสต์ใหม่: constant-time compare, bearer parsing, loopback detection), clippy clean, fmt clean; `docker build` EXIT=0 (~1m40s); runtime check ใน container จริง:
  - image USER = `65534:65534`; `/health` → 200 (เปิดเสมอ)
  - เมื่อตั้ง token แล้ว: no-auth → **401**, with-auth → **200** + eval จริงได้ `vol=1.000` watertight
  - ไม่มี token + bind `0.0.0.0` → startup warning ปรากฏใน logs
  - auth แบบ opt-in: unset/blank = server เปิดเหมือนเดิม (backward compatible)

## Bug เดิมที่พบและแก้ระหว่าง item D
- **Dockerfile build พังมาตลอดก่อนหน้านี้**: `RUSTFLAGS` ใส่ `-C target-feature=+crt-static` ไปทุก crate รวม proc-macros (`serde_derive`) ซึ่ง target musl สร้าง proc-macro แบบ static ไม่ได้ → error "cannot produce proc-macro ... does not support these crate types" ทั้ง rust:1.83-alpine (เดิม) และ 1.82-alpine (ใหม่) — CI ไม่เคย catch เพราะไม่มี job ไหน build Dockerfile (`server-release.yml` ใช้ stable toolchain บน runner ปกติ ซึ่งรับ flag ได้)
- **แก้**: ลบ `+crt-static` ออกจาก Dockerfile (musl link เป็น static โดย default อยู่แล้ว; remap-path-prefix สำหรับ reproducibility ยังอยู่) — build ผ่านยืนยันแล้ว
- **claim "< 5 MB scratch image" ผิดจริง**: วัดจาก `docker history` = binaries ~3.62 MB (server) + ~3.75 MB (CLI) ≈ 7.4 MB layer content; `docker images` รายงาน รวม 10.9 MB → แก้ claim ใน Dockerfile comment, README ×2, `docs/explanation/architecture.md`, `docs/how-to/deploy-http-server.md`, header ของ `main.rs` เป็นค่าที่วัดได้จริง

## Open findings (รอตัดสินใจ)
1. **README บรรทัด ~140 claim "~1.3 MB LTO musl binaries"** — จาก measurements: raw binary ~3.6–3.8 MB; release assets บน GitHub เป็น archive ที่บีบอัดแล้ว (~1.25–1.5 MB tar.gz, grows v0.4.3→v0.4.6) → claim ปน "ขนาดไฟล์ดาวน์โหลด" กับ "ขนาด binary ดิบ"; ควรแก้เป็นตัวเลขไหน (raw vs compressed) รอ user ตอบ
2. **ไม่มี CI job build Dockerfile** — bug ข้างบนรอดมานานเพราะไม่มีใคร build ใน CI; ควรเพิ่ม `docker-build` job ใน `ci.yml` ไหม (กันไม่ให้พังอีก)
3. **e2e suite เต็มบน Windows ยังไม่รัน** — ทำเฉพาะ py_compile + helper logic; แนะนำรันยืนยัน (ต้อง build binaries ก่อน; หมายเหตุ debug fuzz seed hang → ใช้ release เท่านั้น)
4. **BASELINE_SIZES native** (`sculta: 1818160`, `sculta-mcp: 1775040`) เป็นค่าที่ build บน Linux — T2-13-3 อาจต้อง per-platform handling ถ้ารัน e2e บน Windows แล้วไม่ผ่าน

## Next (รอ approval)
- Push `cd1d3c2` → `262bc24` (4 commits แยก review ได้) ไป origin/main (`jennarinmeethong/sculta`)
- เปิด PR ขึ้น upstream `wrong-nebula/sculta` หรือยัง — คำถามเดิมที่ยังไม่ได้รับคำตอบ