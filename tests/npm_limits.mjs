// Work limit, structured diagnostics and the capabilities topic over MCP.
// SCULTA_TEST_MCP replays the same calls on a built native server.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const native = process.env.SCULTA_TEST_MCP;
const server = fileURLToPath(new URL("../bin/sculta-mcp.mjs", import.meta.url));

function mcp(calls, env = {}) {
  const input = calls
    .map(([name, args], i) =>
      JSON.stringify({ jsonrpc: "2.0", id: i + 1, method: "tools/call", params: { name, arguments: args } })
    )
    .join("\n") + "\n";
  return spawnSync(native ?? process.execPath, native ? [] : [server], {
    input,
    encoding: "utf-8",
    env: { ...process.env, ...env },
  });
}
const results = (run) =>
  run.stdout.trim().split("\n").map((l) => JSON.parse(l)).sort((a, b) => a.id - b.id).map((r) => r.result);

const box = ["eval", { code: "a = box(1,1,1)" }];
const many = ["eval", { code: "b = union([box(1,1,1, at=(3*i,0,0)) for i in range(50)])" }];
const [fits, heavy, reset, again, open, typo, caps] = results(
  mcp(
    [
      box,
      many,
      ["tx", { action: "reset" }],
      many,
      ["eval", { code: "s = loft([(0,[(0,0),(1,1),(1,0),(0,1)]),(1,[(0,0),(1,1),(1,0),(0,1)])])" }],
      ["eval", { code: "a = nope(1)" }],
      ["inspect", { topic: "capabilities" }],
    ],
    { SCULTA_MAX_WORK_FACES: "20" }
  )
);

const only = (result) => result.structuredContent.diagnostics[0];
assert.equal(fits.isError, false, fits.content[0].text);
assert.equal(fits.structuredContent, undefined, "success carries no diagnostics");
for (const stopped of [heavy, again]) {
  assert.equal(only(stopped).code, "RESOURCE_LIMIT", stopped.content[0].text);
  assert.equal(only(stopped).message, stopped.content[0].text);
}
assert.equal(reset.isError, false);
assert.equal(only(open).code, "VALIDATION_FAILED", open.content[0].text);
assert.deepEqual(only(open).entity_ids, ["s"]);
assert.equal(only(typo).code, "INVALID_INPUT", typo.content[0].text);
assert.equal(only(typo).line, 1);
assert.match(caps.content[0].text, /capabilities:\ndialects: pipe, compact\ncalls: box /);

const unlimited = results(mcp([many]));
assert.equal(unlimited[0].isError, false, "no limit by default");
assert.equal(mcp([box], { SCULTA_MAX_WORK_FACES: "lots" }).status, 2, "a typo must not start an unlimited server");
assert.equal(only(heavy).expected, 20);
assert.ok(only(heavy).observed > 20, only(heavy).message);
assert.equal(only(heavy).unit, "faces");
assert.equal(only(open).gate, "topology");
assert.equal(only(typo).gate, null);

const [built, measured, one, both] = results(
  mcp([box, ["inspect", { json: true }], ["inspect", { json: true, part: "a" }], ["inspect", { json: true, lint: true }]])
);
assert.equal(built.isError, false);
for (const result of [measured, one]) {
  const facts = JSON.parse(result.content[0].text);
  assert.equal(facts.volume, 1);
  assert.equal(facts.surface_area, 6);
  assert.deepEqual(facts.size, [1, 1, 1]);
  assert.equal(facts.unit, "m");
}
assert.equal(both.isError, true);
const missing = results(mcp([box, ["inspect", { json: true, part: "zz" }]]))[1];
assert.equal(missing.isError, true);
assert.match(missing.content[0].text, /^ERR: .*zz/);
console.log(`missing part: ${missing.content[0].text}`);

const timed = mcp([box], { SCULTA_EVAL_TIMEOUT_MS: "60000" });
if (native) {
  assert.equal(results(timed)[0].isError, false);
  assert.equal(mcp([box], { SCULTA_EVAL_TIMEOUT_MS: "soon" }).status, 2);
  const slow = results(
    mcp([["eval", { code: "b = union([box(1,1,1, at=(3*i,0,0)) for i in range(400)])" }]], { SCULTA_EVAL_TIMEOUT_MS: "1" })
  )[0];
  assert.equal(only(slow).code, "RESOURCE_LIMIT", slow.content[0].text);
  assert.equal(only(slow).expected, 1);
  assert.ok(only(slow).observed >= 1, only(slow).message);
  assert.equal(only(slow).unit, "ms");
  assert.match(slow.content[0].text, /time limit/);
} else {
  assert.equal(timed.status, 2, "the WASM server cannot enforce a timeout");
}
console.log(`PASS: work limit, diagnostics, capabilities (${native ? "native" : "npm"} MCP)`);
