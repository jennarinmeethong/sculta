// `--repair` / `eval.repair` parity for the npm CLI and MCP server.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { loadSculta } from "../lib/index.mjs";

const bin = (name) => fileURLToPath(new URL(`../bin/${name}.mjs`, import.meta.url));
const dir = mkdtempSync(join(tmpdir(), "sculta-repair-"));

// A unit box whose top face uses its own vertices, 1e-9 away from the walls: a weldable seam crack.
const h = 0.5;
const e = 1e-9;
const verts = [
  [-h, -h, -h], [h, -h, -h], [h, h, -h], [-h, h, -h],
  [-h, -h, h], [h, -h, h], [h, h, h], [-h, h, h],
  [-h + e, -h, h], [h + e, -h, h], [h + e, h, h], [-h + e, h, h],
];
const faces = [[1, 4, 3, 2], [1, 2, 6, 5], [2, 3, 7, 6], [3, 4, 8, 7], [4, 1, 5, 8], [9, 10, 11, 12]];
const code = 'a = load("crack.obj")';

try {
  writeFileSync(
    join(dir, "crack.obj"),
    verts.map((v) => `v ${v.join(" ")}\n`).join("") + faces.map((f) => `f ${f.join(" ")}\n`).join("")
  );
  // The npm CLI cannot load() files, so it only gets the flag contract; the healing itself
  // is checked through the library here and through MCP below.
  writeFileSync(join(dir, "box.sculta"), "a = box(1,1,1)");
  const cli = (...flags) =>
    spawnSync(process.execPath, [bin("sculta"), "eval", ...flags, "box.sculta"], { cwd: dir, encoding: "utf-8" });
  const accepted = cli("--repair", "2");
  assert.equal(accepted.status, 0, accepted.stderr);
  for (const bad of ["-1", "x", "1.5"]) {
    const run = cli("--repair", bad);
    assert.equal(run.status, 2, `--repair ${bad}: ${run.stderr}`);
    assert.match(run.stderr, /invalid --repair/);
  }

  const session = (await loadSculta()).createSession();
  session.insertAsset("crack.obj", readFileSync(join(dir, "crack.obj")));
  assert.throws(() => session.eval(code), /non-manifold/, "the fixture must fail strict mode without repair");
  assert.throws(() => session.eval(code, { repair: 0 }), /non-manifold/, "a zero budget repairs nothing");
  assert.throws(() => session.eval(code, { repair: -1 }), TypeError);
  assert.match(session.eval(code, { repair: 2 }).text, /WT=ok/);
  session.free();

  // One session: a refused call must not build, and the budget must not persist to the next call.
  const calls = [{ repair: -1 }, { repair: "x" }, { repair: 1.5 }, { repair: 2 }, {}];
  const input = calls
    .map((extra, i) =>
      JSON.stringify({ jsonrpc: "2.0", id: i + 1, method: "tools/call", params: { name: "eval", arguments: { code, ...extra } } })
    )
    .join("\n") + "\n";
  // SCULTA_TEST_MCP replays the same calls on a built native server.
  const native = process.env.SCULTA_TEST_MCP;
  const run = spawnSync(native ?? process.execPath, native ? [] : [bin("sculta-mcp")], { cwd: dir, input, encoding: "utf-8" });
  const replies = run.stdout.trim().split("\n").map((l) => JSON.parse(l)).sort((a, b) => a.id - b.id);
  assert.equal(replies.length, calls.length, run.stderr);
  const [negative, text, fraction, repaired, plain] = replies.map((r) => r.result);
  for (const refused of [negative, text, fraction]) {
    assert.equal(refused.isError, true, refused.content[0].text);
    assert.match(refused.content[0].text, /'repair' must be a non-negative integer/);
  }
  assert.equal(repaired.isError, false, repaired.content[0].text);
  assert.equal(plain.isError, true, "repair must be off again when the argument is absent");
  console.log("PASS: repair parity (CLI + MCP)");
} finally {
  rmSync(dir, { recursive: true, force: true });
}
