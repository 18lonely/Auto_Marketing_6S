import assert from "node:assert/strict";
import { createHmac } from "node:crypto";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";

const [binary, approveId, approveToken, rejectId, rejectToken, expiredId, expiredToken] = process.argv.slice(2);
const child = spawn(binary, [], {
  env: { ...process.env, AUTOMARKETING_WEB_PORT: "0", AUTOMARKETING_META_APP_SECRET: "fixture-only", AUTOMARKETING_META_APP_ID: "123" },
  stdio: ["ignore", "pipe", "inherit"],
  windowsHide: true,
});
const stopped = once(child, "exit");
const lines = createInterface({ input: child.stdout });
const timeout = setTimeout(() => child.kill(), 30000);
try {
  const first = await lines[Symbol.asyncIterator]().next();
  const address = /^Listening on (127\.0\.0\.1:\d+)$/.exec(first.value)?.[1];
  assert(address, "web did not start");
  const call = async (method, path, status, body, headers = {}) => {
    const res = await fetch("http://" + address + "/api/v1/" + path, {
      method, headers: { "Content-Type": "application/json", ...headers },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(5000),
    });
    assert([].concat(status).includes(res.status), method + " " + path + ": " + res.status);
    assert.equal(res.headers.get("cache-control"), "no-store");
    return res;
  };
  const login = async email => {
    const res = await call("POST", "sessions", 201, {email,password:"approval-test-password"});
    const cookie = res.headers.get("set-cookie");
    for (const flag of ["HttpOnly", "Secure", "SameSite=Strict", "Path=/"]) assert(cookie.includes(flag));
    const headers = {cookie:cookie.split(";")[0]};
    const current = await (await call("GET","sessions/current",200,undefined,headers)).json();
    assert.equal(current.user.email,email);
    return {...headers,"x-csrf-token":current.csrf_token};
  };
  const path = "approvals/" + approveId;
  const action = path + "/decisions";
  const choice = {decision:"approve", revision:1, token:approveToken};
  await call("GET",path,401);
  await call("POST","sessions",401,{email:"owner@example.invalid",password:"incorrect"});
  const member = await login("fixture@example.invalid");
  const owner = await login("owner@example.invalid");
  await call("GET",path,404,undefined,member);
  await call("POST",action,403,choice,member);
  const snapshot = await (await call("GET",path,200,undefined,owner)).json();
  assert.equal(snapshot.text,"pending reply");
  assert.equal(snapshot.page,"page-A");
  assert.equal(snapshot.status,"pending");
  assert.equal(snapshot.revision,1);
  await call("POST",action,403,choice,{cookie:owner.cookie});
  await call("POST",action,403,choice,{...owner,"x-csrf-token":member["x-csrf-token"]});
  await call("POST",action,409,{...choice,revision:2},owner);
  await call("POST",action,403,{...choice,token:"00".repeat(32)},owner);
  await call("POST","approvals/"+expiredId+"/decisions",409,{...choice,token:expiredToken},owner);
  const timings = new Map();
  async function timed(label, operation) {
    const start = performance.now();
    await operation();
    if (!timings.has(label)) timings.set(label, []);
    timings.get(label).push(performance.now() - start);
  }
  async function callback(batch, size) {
    const messaging = Array.from({length: size}, (_, i) => ({
      sender: {id: "load-" + batch}, recipient: {id: "page-A"}, timestamp: Date.now(),
      message: {mid: "load-" + batch + "-" + i, text: "fixture"},
    }));
    const body = JSON.stringify({object: "page", entry: [{id: "page-A", messaging}]});
    const signature = createHmac("sha256", "fixture-only").update(body).digest("hex");
    const res = await fetch("http://" + address + "/webhooks/meta", {
      method: "POST", headers: {"x-hub-signature-256": "sha256=" + signature}, body,
    });
    assert.equal(res.status, 200);
    await res.text();
  }
  for (let i=0; i<20; i++) {
    const size = i % 2 === 0 ? 1 : 4;
    await Promise.all([
      ...[1,2].map(() => timed("webhook_" + size, () => callback(i, size))),
      timed("preview", () => call("GET",path,200,undefined,owner)),
      timed("decision", async () => {
        if (i === 0) {
          const responses = await Promise.all([1,2].map(() => call("POST",action,[200,201],choice,owner)));
          assert.deepEqual(responses.map(r=>r.status).sort(),[200,201]);
        } else {
          await call("POST",action,200,choice,owner);
        }
      }),
    ]);
  }
  for (const [label, samples] of timings) {
    samples.sort((a,b) => a-b);
    console.log(label, "n=" + samples.length, "p95_ms=" + samples[Math.ceil(samples.length * .95)-1].toFixed(1));
  }
  await call("POST",action,200,choice,owner);
  await call("POST",action,409,{...choice,decision:"reject"},owner);
  await call("POST","approvals/"+rejectId+"/decisions",201,{decision:"reject",revision:1,token:rejectToken},owner);
  for (let i = 0; i < 9; i++) {
    await call("POST","sessions",401,{email:"fixture@example.invalid",password:"incorrect"});
  }
  await call("POST","sessions",429,{email:"fixture@example.invalid",password:"approval-test-password"});
  await call("GET",path,200,undefined,owner);
  await call("DELETE","sessions/current",204,undefined,owner);
  await call("GET",path,401,undefined,owner);
  await call("POST",action,401,choice,owner);
} finally {
  clearTimeout(timeout);
  lines.close();
  child.kill();
  await stopped;
}
