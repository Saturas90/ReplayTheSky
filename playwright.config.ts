import { defineConfig } from '@playwright/test'

const port = 4184

export default defineConfig({
  name: 'rust',
  testDir: './tests/browser',
  workers: 1,
  timeout: 30000,
  expect: { timeout: 4000 },
  reporter: 'list',
  use: {
    actionTimeout: 5000,
    baseURL: `http://127.0.0.1:${port}/`,
    timezoneId: 'America/New_York',
    locale: 'de-DE',
    viewport: { width: 1672, height: 941 },
    deviceScaleFactor: 1,
    serviceWorkers: 'block',
  },
  webServer: {
    command: 'node scripts/rust-ui.mjs test-server',
    port,
    timeout: 120000,
    reuseExistingServer: false,
  },
})
