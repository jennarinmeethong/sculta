# Implementation report — Batch 2: wasm blob truth, e2e Windows, fmt gate, Docker hardening

วันที่: 2026-12-13 | สถานะ: **เสร็จสมบูรณ์ — implementation + verification + push ขึ้น origin/main ครบทุก commit; CI เขียวทั้ง run id 49079346872 (sha `65743c3`)**

## Commits (push ขึ้น origin/main แล้วทั้งหมด — fork `jennarinmeethong/sculta`, ไม่มี PR ขึ้น upstream ตามคำสั่ง user)
| # | Commit | Scope | ไฟล์ |
|---|---|---|---|
| A | `cd1d3c2` | wasm blob ใหม่จาก source → `wasm-opt -Oz` จริง **1,487,426 B**; แก้ claim "~0.8 MB"/786,102 B ทุกที่ใน docs | 14 |
| C | `10dd4b9` | e2e helpers cross-platform (`.exe` suffix, `platform.system()`, threaded `_read_line` แทน `select.select`) + wasm baseline 1,487,426 | 3 |
| B | `9e35b46` | `cargo fmt --all` ทั้ง repo (~87 ไฟล์, formatting-only) + CI job `rust-fmt` | 88 |
| D | `262bc24` | bearer auth opt-in (`SCULTA_AUTH_TOKEN`) + non-root Dockerfile + แก้ build breakage เดิม + แก้ claim ขนาด image เก่า | 6 (+186/−15) |
| Report | `a5fa51c` | ไฟล์รายงานนี้ (batch report) | 1 |
| Follow-up | `7e11ad2` | แก้ README บรรทัด ~140: user เลือกให้ระบุทั้งสองตัวเลข → "~3.0 MB LTO musl binaries (~1.4 MB compressed release archives)" | 1 |
| Follow-up | `65743c3` | bump `serde_json` 1.0.154 → 1.0.157 ใน `Cargo.lock` (แก้ RUSTSEC-2026-0649/0650/0659 ที่ทำให้ dependency-audit job แดง); diff แค่ 2 บรรทัด, ไม่มี `Cargo.toml` ต้องแก้เพราะทุก crate ใช้ `"1"`/`"1.0"` | 1 |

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
- **CI บน GitHub (ยืนยันจริงหลัง push)**: run 49067673270 (sha `7e11ad2`) — แดงเพียง job เดียวคือ dependency-audit พบ advisory จริงของ serde_json; หลัง bump เป็น `65743c3` → run 49079346872 **เขียวทั้ง 6 job**: rust-tests 5m57s, wasm smoke 42s, fmt gate 11s, path guard 12s, OpenCASCADE STEP B-Rep 1m20s, audit 8s

## Bug เดิมที่พบและแก้ระหว่าง item D
- **Dockerfile build พังมาตลอดก่อนหน้านี้**: `RUSTFLAGS` ใส่ `-C target-feature=+crt-static` ไปทุก crate รวม proc-macros (`serde_derive`) ซึ่ง target musl สร้าง proc-macro แบบ static ไม่ได้ → error "cannot produce proc-macro ... does not support these crate types" ทั้ง rust:1.83-alpine (เดิม) และ 1.82-alpine (ใหม่) — CI ไม่เคย catch เพราะไม่มี job ไหน build Dockerfile (`server-release.yml` ใช้ stable toolchain บน runner ปกติ ซึ่งรับ flag ได้)
- **แก้**: ลบ `+crt-static` ออกจาก Dockerfile (musl link เป็น static โดย default อยู่แล้ว; remap-path-prefix สำหรับ reproducibility ยังอยู่) — build ผ่านยืนยันแล้ว
- **claim "< 5 MB scratch image" ผิดจริง**: วัดจาก `docker history` = binaries ~3.62 MB (server) + ~3.75 MB (CLI) ≈ 7.4 MB layer content; `docker images` รายงาน รวม 10.9 MB → แก้ claim ใน Dockerfile comment, README ×2, `docs/explanation/architecture.md`, `docs/how-to/deploy-http-server.md`, header ของ `main.rs` เป็นค่าที่วัดได้จริง

## Open findings — สถานะปัจจุบัน
1. ✅ **แก้แล้วใน `7e11ad2`** (เดิม: README บรรทัด ~140 claim "~1.3 MB LTO musl binaries" ปน "ขนาดไฟล์ดาวน์โหลด" กับ "ขนาด binary ดิบ") — user เลือกให้ระบุทั้งสองตัวเลขเป็น "~3.0 MB LTO `musl` binaries (~1.4 MB compressed release archives)" จาก measurements จริง v0.4.6 (raw forma 3,162,984 B; raw forma-server 3,035,944 B; tar.gz ~1.4–1.5 MB)
2. ⏸️ **deferred — user ไม่ได้เลือก**: ไม่มี CI job build Dockerfile (bug ข้างบนรอดมานานเพราะไม่มีใคร build ใน CI); เพิ่ม `docker-build` job ใน `ci.yml` ได้ในอนาคต
3. ⏸️ **deferred**: e2e suite เต็มบน Windows ยังไม่รัน (ทำเฉพาะ py_compile + helper logic; ต้อง build binaries ก่อน, ใช้ release เท่านั้น)
4. ⏸️ **deferred**: BASELINE_SIZES native (`sculta: 1818160`, `sculta-mcp: 1775040`) เป็นค่า Linux-built — T2-13-3 อาจต้อง per-platform handling ถ้ารัน e2e บน Windows
5. ℹ️ **หมายเหตุจาก CI annotations (warning เท่านั้น ไม่ทำให้ job แดง)**: `actions/checkout@v4` / `setup-node@v4` / `setup-uv@v5` เป็น Node 20 deprecated → GitHub force-run บน Node 24; uv cache glob ใน job OpenCASCADE `[**/uv.lock,**/requirements*.txt]` ไม่ match ไฟล์ใดใน repo (cache ไม่มีวัน invalidate); cargo audit ยังเตือน `serde`/`serde_core`/`serde_derive` 1.0.229 **yanked** — user เลือกแก้เฉพาะ serde_json, warning ไม่ทำให้ job แดง
6. ℹ️ **README ที่ยัง stale 2 จุด (นอก scope ที่เลือก)**: บรรทัด 29 claim server "~3.6 MB" vs วัดได้ ~2.9–3.0 MB; บรรทัด 147 อ้าง `sculta-sandbox-linux-x86_64.zip` แต่ asset จริงบน Releases ชื่อ `forma-sandbox-linux-x86_64.zip` (ยืนยันจาก GitHub API แล้ว)

## Next
- ✅ Push ครบแล้ว: `cd1d3c2` → `65743c3` ไป origin/main (`jennarinmeethong/sculta`) — CI เขียวทั้ง run 49079346872
- ❌ ไม่เปิด PR ขึ้น upstream `wrong-nebula/sculta` — ตามคำสั่ง user (ไม่แตะ upstream)
- ตัวเลือกที่ defer ไว้ถ้าจะทำต่อ: docker-build CI job, full e2e บน Windows, workflow annotation hygiene (bump actions เป็น Node 24-compatible + แก้ uv cache glob), bump serde family ให้ audit log สะอาดหมด, แก้ README บรรทัด 29 + 147 (open finding #6)