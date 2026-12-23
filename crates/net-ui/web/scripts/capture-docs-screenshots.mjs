// Capture deterministic English control-plane screenshots for the documentation.
// Usage: pnpm run screenshots:docs (from crates/net-ui/web)
import { spawn } from "node:child_process";
import { mkdir } from "node:fs/promises";
import net from "node:net";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "@playwright/test";

const here = dirname(fileURLToPath(import.meta.url));
const webRoot = resolve(here, "..");
const repoRoot = resolve(webRoot, "../../..");
const outputDir = resolve(repoRoot, "docs/assets/screenshots");
const token = "e2e-launch-token-7f3a9c2e5b1d";

async function freePort() {
  return await new Promise((resolvePort, reject) => {
    const server = net.createServer();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      const port = typeof address === "object" && address ? address.port : 0;
      server.close(() => resolvePort(port));
    });
  });
}

async function waitForServer(url) {
  for (let attempt = 0; attempt < 100; attempt += 1) {
    try {
      const response = await fetch(url);
      if (response.ok) {
        return;
      }
    } catch {
      // Server is still starting.
    }
    await new Promise((resolveWait) => setTimeout(resolveWait, 100));
  }
  throw new Error(`mock server did not become ready at ${url}`);
}

const port = await freePort();
const server = spawn(process.execPath, ["tests/server.mjs"], {
  cwd: webRoot,
  env: { ...process.env, PORT: String(port) },
  stdio: ["ignore", "pipe", "pipe"],
});

let serverError = "";
server.stderr.on("data", (chunk) => {
  serverError += chunk.toString();
});

let browser;
try {
  await waitForServer(`http://127.0.0.1:${port}/`);
  await mkdir(outputDir, { recursive: true });
  browser = await chromium.launch();
  const shots = [
    { route: "overview", name: "overview.png" },
    { route: "connect", name: "connect.png" },
  ];
  for (const shot of shots) {
    const page = await browser.newPage({
      viewport: { width: 1440, height: 900 },
      deviceScaleFactor: 1,
      colorScheme: "light",
      locale: "en-US",
    });
    await page.goto(
      `http://127.0.0.1:${port}/?locale=en#token=${token}&route=${shot.route}`,
      { waitUntil: "networkidle" },
    );
    await page.locator("#main-content .surface").waitFor({ state: "visible" });
    await page.evaluate(() => document.fonts.ready);
    await page.evaluate(() => window.scrollTo(0, 0));
    await page.screenshot({ path: resolve(outputDir, shot.name), fullPage: false });
    console.log(`wrote docs/assets/screenshots/${shot.name}`);
    await page.close();
  }
} catch (error) {
  if (serverError.trim()) {
    console.error(serverError);
  }
  throw error;
} finally {
  if (browser) {
    await browser.close();
  }
  server.kill();
}
