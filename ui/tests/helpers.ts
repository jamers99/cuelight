import { expect, type Page } from '@playwright/test';

// The church rig every test starts from.
const CHURCH = ['fresnel-l', 'q12-ll', 'q12-lr', 'q12-rl', 'q12-rr', 'fresnel-r'];

/** A fresh show with the church rig, no cues, master at full and blackout off. */
export async function freshShow(page: Page, label: string) {
  await page.goto('/');
  await expect(page.locator('[data-light]').first()).toBeVisible();
  const name = `e2e ${label} ${Date.now()}`;
  await page.evaluate(
    ({ name, CHURCH }) =>
      new Promise<void>((resolve, reject) => {
        const ws = new WebSocket(`ws://${location.host}/ws`);
        let done = false;
        ws.onmessage = (ev) => {
          const msg = JSON.parse(ev.data);
          if (done || msg.type !== 'state') return;
          done = true;
          // Master and blackout are live controls, not part of the show, so
          // reset them too. Lights another test added come out.
          ws.send(JSON.stringify({ type: 'new_show', name }));
          for (const l of msg.state.show.lights) {
            if (!CHURCH.includes(l.id)) ws.send(JSON.stringify({ type: 'remove_light', id: l.id }));
            else if (l.beam) ws.send(JSON.stringify({ type: 'update_light', id: l.id, reset_beam: true }));
          }
          ws.send(JSON.stringify({ type: 'set_master', value: 1 }));
          ws.send(JSON.stringify({ type: 'set_blackout', on: false }));
          setTimeout(() => {
            ws.close();
            resolve();
          }, 300);
        };
        ws.onerror = () => reject(new Error('websocket failed'));
      }),
    { name, CHURCH },
  );
  await expect(page.locator('[data-light]')).toHaveCount(6);
  await expect(page.locator('.cues li')).toHaveCount(0);
}
