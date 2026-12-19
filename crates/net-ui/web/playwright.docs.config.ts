import { defineConfig, devices } from "@playwright/test";

export const DOCS_BASE_URL = "http://127.0.0.1:4174";

export default defineConfig({
  testDir: "./tests-docs",
  testMatch: "**/*.spec.ts",
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  workers: process.env.CI ? 2 : undefined,
  reporter: [["list"], ["html", { open: "never" }]],
  timeout: 30_000,
  expect: { timeout: 7_500 },
  use: {
    baseURL: DOCS_BASE_URL,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    colorScheme: "dark",
    locale: "en-US",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
  webServer: {
    command: "node tests-docs/server.mjs",
    url: `${DOCS_BASE_URL}/en/index.html`,
    reuseExistingServer: !process.env.CI,
    timeout: 20_000,
  },
});
