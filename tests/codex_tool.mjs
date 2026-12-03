// Offline end-to-end fixture. Run with the example binary, a seeded run ID and its source ID.
import assert from "node:assert/strict";
import { spawn, execFileSync } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import readline from "node:readline";

const [binary, run, source] = process.argv.slice(2);
assert(binary && run && Number.isSafeInteger(Number(source)) && Number(source) > 0);
const spec = JSON.parse(execFileSync(binary, ["--spec"], { encoding: "utf8" }));
const home = await mkdtemp(path.join(os.tmpdir(), "automarketing-codex-"));
const scope = { thread: null, turn: null };
const outcomes = [];
let round = 0;
// The fourth call repeats the permitted read after the run has spent its only slot.
const model = http.createServer(async (req, res) => {
  if (req.method !== "POST" || !req.url.endsWith("/responses")) {
    res.writeHead(404).end(); return;
  }
  for await (const _ of req) { /* drain fixture prompt */ }
  const n = ++round;
  res.writeHead(200, { "content-type": "text/event-stream" });
  function emit(type, fields) {
    res.write("event: " + type + "\ndata: " + JSON.stringify({ type, ...fields }) + "\n\n");
  }
  const response = { id: "resp_" + n, object: "response", status: "in_progress", output: [] };
  emit("response.created", { response });
  if (n <= 4) {
    const args = { sourceId: Number(source) };
    if (n === 1) args.runId = 12345;
    if (n === 2) args.sourceId = Number(source) + 1;
    const item = { type: "function_call", name: spec.name, id: "fc_" + n,
      call_id: "call_" + n, arguments: JSON.stringify(args), status: "completed" };
    emit("response.output_item.added", { output_index: 0, item: { ...item, arguments: "", status: "in_progress" } });
    emit("response.output_item.done", { output_index: 0, item });
    response.output.push(item);
  }
  emit("response.completed", { response: { ...response, status: "completed" } });
  res.end();
});
model.listen(0, "127.0.0.1");
await once(model, "listening");
const childEnv = { CODEX_HOME: home };
for (const key of ["SystemRoot", "WINDIR", "TEMP", "TMP", "USERPROFILE", "LOCALAPPDATA", "APPDATA", "ProgramData", "PATH"]) {
  if (process.env[key]) childEnv[key] = process.env[key];
}
const child = spawn("codex", ["app-server", "--stdio", "-c", 'model_provider="fixture"',
  "-c", 'model_providers.fixture.name="fixture"', "-c", 'model_providers.fixture.wire_api="responses"',
  "-c", 'model_providers.fixture.base_url="http://127.0.0.1:' + model.address().port + '/v1"'],
  { cwd: home, env: childEnv, stdio: ["pipe", "pipe", "ignore"], windowsHide: true });
const exited = once(child, "exit");
const timer = setTimeout(() => child.kill(), 45000);
const send = (message) => child.stdin.write(JSON.stringify(message) + "\n");
try {
  send({ id: 1, method: "initialize", params: { clientInfo: { name: "automarketing", version: "1" },
    capabilities: { experimentalApi: true } } });
  const lines = readline.createInterface({ input: child.stdout });
  for await (const line of lines) {
    const m = JSON.parse(line);
    if (m.error) throw Error("app-server: " + JSON.stringify(m.error));
    if (m.id === 1 && m.result) {
      send({ method: "initialized" });
      send({ id: 2, method: "thread/start", params: { model: "fixture", modelProvider: "fixture",
        ephemeral: true, cwd: home, sandbox: "read-only", approvalPolicy: "never", dynamicTools: [spec] } });
    } else if (m.id === 2 && m.result) {
      scope.thread = m.result.thread.id;
      send({ id: 3, method: "turn/start", params: { threadId: scope.thread,
        input: [{ type: "text", text: "Check the fixture source status." }] } });
    } else if (m.id === 3 && m.result) {
      scope.turn = m.result.turn.id;
    } else if (m.method === "item/tool/call") {
      assert(scope.thread && scope.turn);
      if (!outcomes.length) {
        const mismatch = { ...m, params: { ...m.params, turnId: scope.turn + "_other",
          arguments: { sourceId: Number(source) } } };
        const rejected = JSON.parse(execFileSync(binary, [run, scope.thread, scope.turn], {
          input: JSON.stringify(mismatch), encoding: "utf8", timeout: 10000 }));
        assert.equal(rejected.result.success, false);
      }
      const result = JSON.parse(execFileSync(binary, [run, scope.thread, scope.turn], {
        input: JSON.stringify(m), encoding: "utf8", timeout: 10000 }));
      outcomes.push([result.result.success, result.result.contentItems[0].text]);
      send(result);
    } else if (m.method === "turn/completed") {
      assert.equal(m.params.turn.status, "completed", JSON.stringify(m.params.turn.error));
      break;
    }
  }
  assert.deepEqual(outcomes, [[false, "Tool unavailable for this run."], [false, "Tool unavailable for this run."], [true, "ready"],
    [false, "Tool unavailable for this run."]]);
  console.log("Codex -> worker -> MySQL: invalid arguments and foreign source denied, source ready, budget exhausted");
} finally {
  child.stdin.end();
  await exited;
  clearTimeout(timer);
  model.closeAllConnections();
  await new Promise(resolve => model.close(resolve));
  assert.equal(path.dirname(home), path.resolve(os.tmpdir()));
  assert(path.basename(home).startsWith("automarketing-codex-"));
  await rm(home, { recursive: true, force: true, maxRetries: 8, retryDelay: 150 });
}
