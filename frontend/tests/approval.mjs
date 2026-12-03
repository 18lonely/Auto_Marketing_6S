import assert from "node:assert/strict";
import http from "node:http";
import https from "node:https";
import { once } from "node:events";
import { spawn, execFileSync } from "node:child_process";
import { createInterface } from "node:readline";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright-core";

const [web, worker, approve, reject] = process.argv.slice(2);
const temp = await mkdtemp(join(tmpdir(), "am-approval-"));
const children = [],
  servers = [],
  calls = [],
  successes = new Map();
let browser;
function start(binary, env) {
  const proc = spawn(binary, [], {
    env: { ...process.env, ...env },
    stdio: ["ignore", "pipe", "inherit"],
    windowsHide: true,
  });
  children.push(proc);
  return proc;
}
async function listen(server) {
  servers.push(server);
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  return "127.0.0.1:" + server.address().port;
}
try {
  execFileSync(
    process.env.OPENSSL || "openssl",
    [
      "req",
      "-x509",
      "-newkey",
      "rsa:2048",
      "-nodes",
      "-days",
      "1",
      "-subj",
      "/CN=localhost",
      "-keyout",
      "key.pem",
      "-out",
      "cert.pem",
    ],
    { cwd: temp, stdio: "ignore" },
  );
  const app = start(web, { AUTOMARKETING_WEB_PORT: "0" });
  const lines = createInterface({ input: app.stdout });
  const first = await lines[Symbol.asyncIterator]().next();
  const port = /^Listening on 127\.0\.0\.1:(\d+)$/.exec(first.value)?.[1];
  assert(port);
  const requests = [];
  const proxy = https.createServer(
    {
      key: await readFile(join(temp, "key.pem")),
      cert: await readFile(join(temp, "cert.pem")),
    },
    (req, res) => {
      requests.push(req.url);
      const upstream = http.request(
        {
          host: "127.0.0.1",
          port,
          path: req.url,
          method: req.method,
          headers: req.headers,
        },
        (reply) => {
          res.writeHead(reply.statusCode, reply.headers);
          reply.pipe(res);
        },
      );
      upstream.on("error", () => {
        res.writeHead(502);
        res.end();
      });
      req.pipe(upstream);
    },
  );
  const origin = "https://" + (await listen(proxy));
  const mock = http.createServer(async (req, res) => {
    let data = "";
    for await (const chunk of req) data += chunk;
    const body = JSON.parse(data);
    const link = new URL(body.text.trim().split("\n").at(-1));
    const id = link.pathname.split("/").at(-1);
    calls.push({ id, body, link: link.href, path: req.url });
    res.setHeader("content-type", "application/json");
    if (id === approve && calls.filter((c) => c.id === approve).length === 1) {
      res.writeHead(503);
      res.end("{}");
      return;
    }
    successes.set(id, link.href);
    res.end(
      JSON.stringify({ ok: true, result: { message_id: "fixture-" + id } }),
    );
  });
  const workerEnv = {
    AUTOMARKETING_PUBLIC_ORIGIN: origin,
    AUTOMARKETING_ZALO_MOCK_ORIGIN: "http://" + (await listen(mock)),
  };
  start(worker, workerEnv);
  start(worker, workerEnv);
  const deadline = Date.now() + 60000;
  while (successes.size < 2 && Date.now() < deadline)
    await new Promise((resolve) => setTimeout(resolve, 150));
  assert.equal(successes.size, 2);
  for (const c of calls) {
    assert.equal(c.path, "/botfixture/sendMessage");
    assert.equal(c.body.chat_id, "fixture-reviewer");
    assert.equal(new URL(c.link).origin, origin);
  }
  const retries = calls.filter((c) => c.id === approve);
  assert.equal(retries.length, 2);
  assert(retries[0].link === retries[1].link, "retry link changed");
  browser = await chromium.launch({
    executablePath: process.env.AUTOMARKETING_BROWSER,
    headless: true,
  });
  const context = await browser.newContext({
    ignoreHTTPSErrors: true,
    locale: "vi-VN",
  });
  const page = await context.newPage();
  await page.goto(successes.get(approve));
  await page.getByLabel("Email").fill("owner@example.invalid");
  await page.getByLabel("Mật khẩu").fill("approval-test-password");
  await page.getByRole("button", { name: "Đăng nhập", exact: true }).click();
  await page
    .getByText("Dạ, hộp trà sen có giá 85.000 đồng.", { exact: true })
    .waitFor();
  await page.getByText("Chờ duyệt", { exact: true }).waitFor();
  assert(!requests.some((r) => r.endsWith("/decisions")));
  await page
    .getByRole("button", { name: "Duyệt tin nhắn", exact: true })
    .click();
  await page.getByText("Đã duyệt", { exact: true }).waitFor();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(successes.get(reject));
  await page.getByRole("button", { name: "Từ chối", exact: true }).click();
  await page.getByText("Đã từ chối", { exact: true }).waitFor();
  assert(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  );
  await page.reload();
  await page.getByText("Đã từ chối", { exact: true }).waitFor();
  assert(!requests.some((r) => r.includes("token=")));
} finally {
  await browser?.close();
  for (const child of children) {
    if (child.exitCode === null && child.signalCode === null) {
      const done = once(child, "exit");
      child.kill();
      await done;
    }
  }
  for (const server of servers) {
    server.closeAllConnections();
    await new Promise((r) => server.close(r));
  }
  await rm(join(temp, "key.pem"), { force: true });
  await rm(join(temp, "cert.pem"), { force: true });
  const { rmdir } = await import("node:fs/promises");
  await rmdir(temp);
}
