// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { defineConfig, devices } from "@playwright/test";

const docsPort = Number(process.env["DOCS_E2E_PORT"] ?? 4174);
export const DOCS_BASE_URL = `http://127.0.0.1:${docsPort}`;

const ci = Boolean(process.env["CI"]);

export default defineConfig({
  testDir: "./tests-docs",
  testMatch: "**/*.spec.ts",
  fullyParallel: true,
  forbidOnly: ci,
  retries: ci ? 1 : 0,
  ...(ci ? { workers: 4 } : {}),
  reporter: [["list"], ["html", { open: "never" }]],
  timeout: 30_000,
  expect: { timeout: 7_500 },
  use: {
    baseURL: DOCS_BASE_URL,
    trace: "on-first-retry",
    screenshot: "only-on-failure",
    colorScheme: "dark",
    locale: "en-US",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
  webServer: {
    command: "node tests-docs/server.mjs",
    url: `${DOCS_BASE_URL}/en/index.html`,
    reuseExistingServer: !ci,
    timeout: 20_000,
  },
});
