import { expect, type Page } from '@playwright/test';

/**
 * A fresh show with the church rig, no cues, master at full, blackout and
 * the fade override off.
 * The rig comes from "My show" (`church-rig.json`, copied in by
 * playwright.config.ts; a real first run has an empty stage). Tests work in
 * their own new show, so "My show" stays as it was.
 */
export async function freshShow(page: Page, label: string) {
  await page.goto('/');
  await expect(page.locator('.stage')).toBeVisible();
  const name = `e2e ${label} ${Date.now()}`;
  await page.evaluate(
    ({ name }) =>
      new Promise<void>((resolve, reject) => {
        const ws = new WebSocket(`ws://${location.host}/ws`);
        let done = false;
        ws.onmessage = (ev) => {
          const msg = JSON.parse(ev.data);
          if (done || msg.type !== 'state') return;
          done = true;
          // Show mode, master, blackout and the fade override are live
          // controls, not part of the show, so reset them too.
          ws.send(JSON.stringify({ type: 'set_show_mode', on: false }));
          ws.send(JSON.stringify({ type: 'open', name: 'My show' }));
          ws.send(JSON.stringify({ type: 'new_show', name }));
          ws.send(JSON.stringify({ type: 'set_master', value: 1 }));
          ws.send(JSON.stringify({ type: 'set_blackout', on: false }));
          ws.send(JSON.stringify({ type: 'set_fade_override', seconds: null }));
          setTimeout(() => {
            ws.close();
            resolve();
          }, 300);
        };
        ws.onerror = () => reject(new Error('websocket failed'));
      }),
    { name },
  );
  // Check it really is the new show, so a test never changes "My show".
  await expect(page.locator('.show-name')).toHaveText(name);
  await expect(page.locator('[data-light]')).toHaveCount(6);
  await expect(page.locator('.cues li')).toHaveCount(0);
}
