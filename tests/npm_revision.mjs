// expected_revision and non-object JSON-RPC requests over MCP.
// SCULTA_TEST_MCP replays the same calls on a built native server.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const native = process.env.SCULTA_TEST_MCP;
const server = fileURLToPath(new URL("../bin/sculta-mcp.mjs", import.meta.url));

function send(lines) {
  const run = spawnSync(native ?? process.execPath, native ? [] : [server], {
    input: lines.map((l) => JSON.stringify(l)).join("\n") + "\n",
    encoding: "utf-8",
  });
  return run.stdout.trim().split("\n").map((l) => JSON.parse(l));
}
const call = (id, name, args) => ({ jsonrpc: "2.0", id, method: "tools/call", params: { name, arguments: args } });

const move = { code: "a = a | move(1,0,0)", expected_revision: 1 };
const replies = send(
  [
    ["eval", { code: "a = box(1,1,1)", expected_revision: 0 }],
    ["eval", move],
    ["eval", move],
    ["inspect", {}],
    ["eval", { code: "k = 1" }],
    ["tx", { action: "reset" }],
    ["inspect", {}],
    ["tx", { action: "undo", expected_revision: 2 }],
  ].map(([name, args], i) => call(i + 1, name, args))
).map((r) => r.result);
const [made, moved, retried, seen, , reset, after, old] = replies;

assert.equal(made.isError, false, made.content[0].text);
assert.equal(moved.isError, false, moved.content[0].text);
assert.equal(retried.isError, true);
const stale = retried.structuredContent.diagnostics[0];
assert.deepEqual([stale.code, stale.expected, stale.observed], ["STALE_REVISION", 1, 2]);
assert.match(seen.content[0].text, /sync: rev=r2 /);
assert.equal(reset.isError, false);
assert.match(after.content[0].text, /sync: rev=r4 /, "a scalar edit and a reset each take a revision");
assert.equal(old.structuredContent.diagnostics[0].observed, 4);

const [batch, scalar, ping] = send([[call(1, "inspect", {})], 7, { jsonrpc: "2.0", id: 2, method: "ping" }]);
for (const refused of [batch, scalar]) {
  assert.deepEqual([refused.id, refused.error.code], [null, -32600]);
}
assert.equal(ping.id, 2);
console.log("npm_revision: PASS");
