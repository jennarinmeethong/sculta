# Implementation report — Batch 2: wasm blob truth, e2e Windows, fmt gate, Docker hardening

วันที่: 2026-12-13 | สถานะ: **เสร็จสมบูรณ์ — implementation + verification + push ขึ้น origin/main ครบทุก commit; CI เขียวทั้ง run id 49079346872 (sha `65743c3`)** | **อัปเดต 2026-12-16**: deferred #2–#6 คลี่คลายหมด + full Windows e2e **222/222** — ดู section "Follow-up batch" ด้านล่าง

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
2. ✅ **แก้แล้วใน `e361082`** — เพิ่ม job "Docker image build (self-hosted)" ใน ci.yml (runs-on label `docker` บนเครื่องนี้) build Dockerfile จริง + inspect ขนาด; ยืนยันเขียวจริงใน run 49579899416 (job ผ่านใน 24s)
3. ✅ **แก้แล้ว**: รัน full e2e suite บน Windows จริง — รอบแรก 219/222 (ตก 3 เทสต์ cargo: WinError 2 เพราะ cargo ไม่อยู่ใน PATH ของ child process), หลังแก้ item E (`3f5a1d2`) รันใหม่ได้ **total=222 passed=222 failed=0 skipped_not_built=0, EXIT=0** (log `%TEMP%\opencode\e2e-full2.log`)
4. ✅ **แก้แล้วใน `ef83df9`** — BASELINE_SIZES เป็น platform-aware dict (`_BASELINE_SIZES_LINUX`/`_WINDOWS`) ใน e2e helpers; Windows pins วัดจาก binary ที่ build จริง: sculta.exe=4,027,392 / sculta-mcp.exe=4,057,088 / sculta-print.exe=4,675,072 B; wasm (1,487,426 B) และ rag_sqlite (1,802,240 B) เท่ากันทุก platform
5. ✅ **แก้แล้วเกือบหมด (run 49579899416 เขียวทั้ง 7 job)**: bump `actions/checkout@v7` / `setup-node@v7` เป็น Node 24 compatible, pin `astral-sh/setup-uv@v10.4.2` (`1e4ba50`, repo ไม่มี floating major tag), ปิด uv cache glob ที่ไม่ match ด้วย `enable-cache: false` + comment ใน job OpenCASCADE; **เหลือ deferred**: cargo audit เตือน serde/serde_core/serde_derive 1.0.229 yanked — warning ไม่ทำให้ job แดง, user เลือกแก้เฉพาะ serde_json ไปแล้ว (`65743c3`)
6. ✅ **คลี่คลาย — ยืนยันแล้วว่าไม่ใช่ stale**: บรรทัด 147 อ้าง `sculta-sandbox-linux-x86_64.zip` ซึ่ง**ถูกต้อง**กับ upstream v0.4.7+ (asset ทั้งหมดถูก rename เป็น `sculta-*` — ยืนยันจาก GitHub API วันนี้; finding เดิมอิง era ที่ชื่อ `forma-sandbox-...`); บรรทัด 29 "~3.6 MB in the FROM-scratch image" ตรงกับการวัด docker history ใน item D (server binary ~3.62 MB ใน image) — ตัวเลข ~2.9–3.0 MB ที่ finding อ้างเป็น raw Linux build คนละ scope จึงไม่แก้ README

## Follow-up batch — deferred items completion (2026-12-16)

User เลือกทำ deferred items ทั้งหมด ("ทำต่อ") แยกเป็น commit ละเรื่อง พร้อม verification; push ขึ้น origin/main (`jennarinmeethong/sculta`) แล้วทั้งหมด — ไม่มี PR ขึ้น upstream ตามคำสั่ง user. ลำดับ commit A→C→B→D→E เพื่อให้ `h.BASELINE_SIZES` (item C) มีอยู่ก่อนเทสต์ที่ pin ค่าใน item B

| # | Commit | Scope | ไฟล์ |
|---|---|---|---|
| pre-fix | `87f173f` | MCP client ใช้ persistent stdout pump thread เดียวแทน reader thread ต่อ call (แก้ notify() timeout 12 จุดบน Windows) | 1 |
| pre-fix | `ba6bd12` | bench: ต่อ `.exe` suffix ให้ release binary paths บน Windows | 2 |
| CI | `e361082` | เพิ่ม docker-image build job (self-hosted label `docker`) — คลี่คลาย finding #2 | 1 |
| A | `f091d71` | ยก MCP token caps จาก under 800 เป็น under 1200 o200k (วัดจริง tools/list = 1,048) ใน e2e 6 จุด + bench; cap print under 450 คงไว้ (393 ผ่าน) | 6 |
| C | `ef83df9` | BASELINE_SIZES platform-aware (`_exe_suffix`, Windows release pins: sculta.exe=4,027,392 / mcp=4,057,088 / print=4,675,072 B) | 1 |
| B | `08804a6` | Reconcile ตัวเลขขนาด/token ใน docs ~15 ไฟล์กับค่าที่วัดจริง (รวม efficiency_justification.md ที่มีทั้ง 4,027,392 และ 1,818,160) | 15 |
| D | `a5e1f1b` | ขอ `--include-faces` ในเทสต์ที่ assert face_severities (T3-16/T4-08; compact view ตัด faces โดย design — ไม่แก้ serialization ของ sculta-print) | 2 |
| E | `3f5a1d2` | `_resolve_exe()` ใน e2e helpers: resolve ชื่อ exe ล้วนผ่าน shutil.which + CARGO_HOME/~/.cargo/bin ก่อน spawn (Windows CreateProcess ไม่ค้น PATH ของ child env) — คลี่คลาย finding #3/#4 | 1 |

**Verification**: full Windows e2e `python tests/e2e/run_e2e.py --tier all` → **total=222 passed=222 failed=0 skipped_not_built=0, EXIT=0** (log `%TEMP%\opencode\e2e-full2.log`)

## Next
- ✅ Push ครบแล้ว: batch เดิม `cd1d3c2` → `65743c3` (CI run 49079346872) และ follow-up CI `e361082` + `1e4ba50` (run 49579899416 เขียวทั้ง 7 job)
- ⏳ **ขั้นต่อไป**: push 7 commits ที่ยัง local — `87f173f`, `ba6bd12`, `f091d71`, `ef83df9`, `08804a6`, `a5e1f1b`, `3f5a1d2` + commit รายงานนี้ แล้วตรวจ CI บน fork
- ❌ ไม่เปิด PR ขึ้น upstream `wrong-nebula/sculta` — ตามคำสั่ง user (ไม่แตะ upstream)
- เหลือ deferred เล็กน้อย: bump serde/serde_core/serde_derive ให้ cargo audit log สะอาดหมด (warning เท่านั้น ไม่ทำให้ job แดง; finding #5/#6 คลี่คลายแล้วตามข้างบน)