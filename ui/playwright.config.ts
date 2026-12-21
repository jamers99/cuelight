import { defineConfig, devices } from '@playwright/test';
import { copyFileSync, mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

// End-to-end tests: the real server (simulator only) serving the built
// screens, driven in Chromium and in WebKit (what Tauri uses on Linux).
// Run `npm run build` first. CI runs these; the cloud machines used to build
// this can't download Playwright's browsers.
const port = 7711;
const simPort = 7712; // the on-screen controller (tests/controller-sim.spec.ts)
const dataDir = mkdtempSync(join(tmpdir(), 'lights-e2e-'));
// A first run has an empty stage, so start from the church rig instead.
mkdirSync(join(dataDir, 'shows'));
copyFileSync(new URL('./tests/church-rig.json', import.meta.url), join(dataDir, 'shows', 'My show.json'));

export default defineConfig({
  testDir: 'tests',
  fullyParallel: false,
  workers: 1, // one server, one show at a time
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: {
    baseURL: `http://127.0.0.1:${port}/`,
    viewport: { width: 1500, height: 950 },
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1500, height: 950 } } },
    { name: 'webkit', use: { ...devices['Desktop Safari'], viewport: { width: 1500, height: 950 } } },
  ],
  webServer: [
    {
      command: `cargo run -q -p server -- --sim --no-controller --port ${port} --data-dir "${dataDir}" --ui ui/dist --lan 127.0.0.2`,
      cwd: '..',
      url: `http://127.0.0.1:${port}/`,
      timeout: 300_000,
      reuseExistingServer: false,
      stdout: 'pipe',
    },
    {
      // The on-screen controller, without MIDI (CI machines have none).
      command: `cargo run -q -p controller-sim -- --no-midi --port ${simPort}`,
      cwd: '..',
      url: `http://127.0.0.1:${simPort}/`,
      timeout: 300_000,
      reuseExistingServer: false,
      stdout: 'pipe',
    },
  ],
});
