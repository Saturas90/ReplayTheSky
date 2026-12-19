import { defineConfig } from '@playwright/test'
export default defineConfig({
  testDir: './tests/browser',
  workers: 1,
  timeout: 30000,
  expect: { timeout: 4000 },
  reporter: 'list',
  use: {
    actionTimeout: 5000,
    baseURL: 'http://127.0.0.1:4174/',
    timezoneId: 'America/New_York',
    locale: 'de-DE',
    viewport: { width: 1672, height: 941 },
    deviceScaleFactor: 1,
    serviceWorkers: 'block',
  },
  webServer: {
    command: 'node --import tsx src/app/server.ts',
    env: { PORT: '4174' },
    url: 'http://127.0.0.1:4174/',
    timeout: 20000,
    reuseExistingServer: false,
  },
})
