// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { defineConfig, devices } from "@playwright/test";
import { BASE_URL } from "./tests/helpers";

const ci = Boolean(process.env["CI"]);

export { BASE_URL, E2E_TOKEN } from "./tests/helpers";

export default defineConfig({
  testDir: "./tests",
  testIgnore: "**/live-e2e.spec.ts",
  fullyParallel: true,
  forbidOnly: ci,
  retries: ci ? 1 : 0,
  ...(ci ? { workers: 4 } : {}),
  reporter: [["list"], ["html", { open: "never" }]],
  timeout: 30_000,
  expect: {
    timeout: 7_500,
    toHaveScreenshot: {
      pathTemplate: "{testDir}/screenshots/{arg}{ext}",
      animations: "disabled",
      maxDiffPixelRatio: 0.02,
    },
  },
  use: {
    baseURL: BASE_URL,
    trace: "on-first-retry",
    screenshot: "only-on-failure",
    colorScheme: "light",
    locale: "en-US",
  },
  projects: [
    {
      name: "chromium",
      use: { ...devices["Desktop Chrome"] },
    },
    {
      name: "webkit",
      use: { ...devices["Desktop Safari"] },
    },
  ],
  webServer: {
    command: "node tests/server.mjs",
    url: BASE_URL,
    reuseExistingServer: !ci,
    timeout: 20_000,
  },
});
