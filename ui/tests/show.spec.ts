import { expect, test, type Page } from '@playwright/test';

// Each test starts on a fresh show with the church rig, no cues, master at
// full and blackout off.
test.beforeEach(async ({ page }, info) => {
  await page.goto('/');
  await expect(page.locator('[data-light]')).toHaveCount(6);
  const name = `e2e ${info.project.name} ${Date.now()}`;
  await page.evaluate(
    (name) =>
      new Promise<void>((resolve, reject) => {
        const ws = new WebSocket(`ws://${location.host}/ws`);
        ws.onopen = () => {
          // Master and blackout are live controls, not part of the show, so
          // reset them too.
          ws.send(JSON.stringify({ type: 'new_show', name }));
          ws.send(JSON.stringify({ type: 'set_master', value: 1 }));
          ws.send(JSON.stringify({ type: 'set_blackout', on: false }));
          setTimeout(() => {
            ws.close();
            resolve();
          }, 300);
        };
        ws.onerror = () => reject(new Error('websocket failed'));
      }),
    name,
  );
  await expect(page.locator('.cues li')).toHaveCount(0);
});

const light = (page: Page, id: string) => page.locator(`[data-light="${id}"]`);
const intensity = async (page: Page, id: string) =>
  Number(await light(page, id).getAttribute('data-intensity'));
const now = (page: Page) => page.getByTestId('now');

/** The stage reads back from the DMX values, so 0.5 shows as 128/255. */
async function expectLevel(page: Page, id: string, value: number, timeout = 5000) {
  await expect
    .poll(() => intensity(page, id), { timeout, message: `${id} at ${value}` })
    .toBeCloseTo(value, 2);
}

async function setBrightness(page: Page, value: number) {
  await page.locator('#brightness').evaluate((el, v) => {
    const input = el as HTMLInputElement;
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
    set.call(input, String(v));
    input.dispatchEvent(new Event('input', { bubbles: true }));
  }, value);
}

async function recordTwoCues(page: Page) {
  // Cue 1: the color lights blue at full.
  await page.getByRole('button', { name: 'Color lights', exact: true }).click();
  await page.getByRole('button', { name: 'Blue', exact: true }).click();
  await expectLevel(page, 'q12-ll', 1.0);
  await page.locator('.cue-name').fill('Blue wash');
  await page.getByRole('button', { name: 'Record new cue' }).click();
  await expect(page.locator('.cues li')).toHaveCount(1);

  // Cue 2: color lights off, fresnels at half.
  await page.getByRole('button', { name: 'Off', exact: true }).click();
  await page.getByRole('button', { name: 'Fresnels', exact: true }).click();
  await setBrightness(page, 0.5);
  await expectLevel(page, 'fresnel-l', 0.5);
  await page.locator('.cue-name').fill('Speaker');
  await page.getByRole('button', { name: 'Record new cue' }).click();
  await expect(page.locator('.cues li')).toHaveCount(2);
}

test('record cues, GO with the space bar, and see the stage follow', async ({ page }) => {
  await recordTwoCues(page);

  // Jump back to cue 1.
  await page.locator('.cues li[data-index="0"] .num').click();
  await expect(now(page)).toContainText('Blue wash');
  await expect(light(page, 'q12-rr')).toHaveAttribute('data-color', '0,40,255');
  await expectLevel(page, 'fresnel-l', 0.0);

  // GO with the space bar: it fades over the default 3 seconds.
  await page.locator('body').click({ position: { x: 5, y: 5 } });
  await page.keyboard.press('Space');
  await expect(now(page)).toContainText('Speaker');
  await page.waitForTimeout(1000);
  const mid = await intensity(page, 'fresnel-l');
  expect(mid).toBeGreaterThan(0.02);
  expect(mid).toBeLessThan(0.49);
  await expectLevel(page, 'fresnel-l', 0.5, 6000);
  await expectLevel(page, 'q12-ll', 0.0);

  // A GO at the end of the list does nothing.
  await page.keyboard.press('Space');
  await page.waitForTimeout(300);
  await expect(now(page)).toContainText('Speaker');

  // Back returns to cue 1.
  await page.getByRole('button', { name: 'Back', exact: true }).click();
  await expect(now(page)).toContainText('Blue wash');
});

test('master and blackout', async ({ page }) => {
  await recordTwoCues(page);
  await expectLevel(page, 'fresnel-l', 0.5);

  await page.getByRole('button', { name: 'Blackout', exact: true }).click();
  await expectLevel(page, 'fresnel-l', 0.0);
  await page.getByRole('button', { name: 'Blackout is ON' }).click();
  await expectLevel(page, 'fresnel-l', 0.5);

  await page.getByLabel('Master').evaluate((el) => {
    const input = el as HTMLInputElement;
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
    set.call(input, '0.5');
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await expectLevel(page, 'fresnel-l', 0.25);
});

test('undo takes back a recorded cue', async ({ page }) => {
  await recordTwoCues(page);
  await page.keyboard.press('Control+z');
  await expect(page.locator('.cues li')).toHaveCount(1);
  await page.keyboard.press('Control+Shift+z');
  await expect(page.locator('.cues li')).toHaveCount(2);
});

test('show mode hides the editing tools', async ({ page }) => {
  await recordTwoCues(page);
  await expect(page.getByRole('button', { name: 'Record new cue' })).toBeVisible();
  await page.locator('.mode').click();
  await expect(page.getByRole('button', { name: 'Record new cue' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'GO', exact: true })).toBeVisible();
  await page.locator('.mode').click();
  await expect(page.getByRole('button', { name: 'Record new cue' })).toBeVisible();
});
