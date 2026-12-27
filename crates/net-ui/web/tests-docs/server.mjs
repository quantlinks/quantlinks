// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { createServer } from "node:http";
import { readFileSync, statSync } from "node:fs";
import { extname, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const PORT = Number(process.env.DOCS_E2E_PORT ?? 4174);
const HOST = "127.0.0.1";
const SITE = resolve(fileURLToPath(new URL("../../../../docs/site", import.meta.url)));
const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".svg": "image/svg+xml",
  ".txt": "text/plain; charset=utf-8",
  ".json": "application/json; charset=utf-8",
};

function safePath(rawPathname) {
  let pathname;
  try {
    pathname = decodeURIComponent(rawPathname);
  } catch {
    return null;
  }
  if (pathname.endsWith("/")) {
    pathname += "index.html";
  }
  const candidate = resolve(SITE, `.${pathname}`);
  if (candidate !== SITE && !candidate.startsWith(`${SITE}${sep}`)) {
    return null;
  }
  return candidate;
}

const server = createServer((req, res) => {
  const requestUrl = new URL(req.url ?? "/", `http://${HOST}:${PORT}`);
  if (req.method !== "GET" && req.method !== "HEAD") {
    res.writeHead(405, { Allow: "GET, HEAD" });
    res.end();
    return;
  }
  const target = safePath(requestUrl.pathname);
  if (!target) {
    res.writeHead(403);
    res.end("Forbidden");
    return;
  }
  try {
    let file = target;
    if (statSync(file).isDirectory()) {
      file = resolve(file, "index.html");
    }
    const body = readFileSync(file);
    res.writeHead(200, {
      "Content-Type": MIME[extname(file)] ?? "application/octet-stream",
      "Content-Length": body.length,
      "X-Content-Type-Options": "nosniff",
    });
    res.end(req.method === "HEAD" ? undefined : body);
  } catch {
    res.writeHead(404, { "Content-Type": "text/plain; charset=utf-8" });
    res.end("Not found");
  }
});

server.listen(PORT, HOST, () => {
  process.stdout.write(`docs test server listening on http://${HOST}:${PORT}\n`);
});
