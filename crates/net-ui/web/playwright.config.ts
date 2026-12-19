import { defineConfig, devices } from "@playwright/test";

const PORT = 4173;
export const BASE_URL = `http://127.0.0.1:${PORT}`;
export const E2E_TOKEN = "e2e-launch-token-7f3a9c2e5b1d";

export default defineConfig({
  testDir: "./tests",
  testIgnore: "**/live-e2e.spec.ts",
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  workers: process.env.CI ? 2 : undefined,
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
    trace: "retain-on-failure",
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
    reuseExistingServer: !process.env.CI,
    timeout: 20_000,
  },
});
