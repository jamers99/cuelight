import { expect, test, type Page } from '@playwright/test';
import { freshShow } from './helpers';

// Same stand-in for a phone on the Wi-Fi as remote.spec.ts.
const PHONE = 'http://127.0.0.2:7711/';

const panel = (page: Page) => page.getByRole('region', { name: 'Line check' });
const shown = (page: Page) => page.getByTestId('line-check');
const key = (page: Page, name: string) => panel(page).getByRole('button', { name, exact: true });
/** Every light that's up on the stage drawing, as "id:level". */
const lit = (page: Page) =>
  page.locator('[data-light]').evaluateAll((els) =>
    els
      .filter((e) => Number(e.getAttribute('data-intensity')) > 0)
      .map((e) => `${e.getAttribute('data-light')}:${e.getAttribute('data-intensity')}`),
  );

async function setMaster(page: Page, value: number) {
  await page.getByLabel('Master').evaluate((el, v) => {
    const input = el as HTMLInputElement;
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
    set.call(input, String(v));
    input.dispatchEvent(new Event('input', { bubbles: true }));
  }, value);
}

test.beforeEach(async ({ page }, info) => {
  await freshShow(page, `line check ${info.project.name}`);
});

test('walks the lights by itself and finishes', async ({ page }) => {
  // The stage is dark, so it starts without asking.
  await page.getByRole('button', { name: 'Line check', exact: true }).click();
  await expect(shown(page)).toContainText('1 of 6');
  await expect(shown(page)).toContainText('Fresnel L');
  await expect(shown(page)).toContainText('DMX address 1');
  await expect.poll(() => lit(page)).toEqual(['fresnel-l:1.000']);
  // The light controls are away: changes couldn't be seen.
  await expect(page.locator('#brightness')).toHaveCount(0);
  await expect(shown(page)).toContainText('2 of 6');
  await expect.poll(() => lit(page)).toEqual(['q12-ll:1.000']);
  await expect(page.locator('[data-light="q12-ll"]')).toHaveAttribute('data-color', '255,255,255');
  await expect(panel(page)).toContainText('Line check done', { timeout: 16_000 });
  await expect(panel(page)).toContainText("You didn't mark any lights.");
  await expect.poll(() => lit(page)).toEqual([]);
  await expect(page.getByTestId('saved')).toContainText('Saved');

  // Too late for the last light while it was up, but it can still be marked.
  await key(page, "The last one didn't light").click();
  await expect(panel(page)).toContainText('Fresnel R');
  await expect(panel(page)).toContainText('the output of “Right stand, right”');
  await key(page, 'Close').click();
  await expect(panel(page)).toHaveCount(0);
});

test('asks first when a cue is live, and puts the stage back', async ({ page }) => {
  await page.getByRole('button', { name: 'All', exact: true }).click();
  await page.getByRole('button', { name: 'Full', exact: true }).click();
  await page.locator('.cue-name').fill('Everything');
  await page.getByRole('button', { name: 'Record new cue' }).click();
  await expect(page.getByTestId('now')).toContainText('Everything');
  await setMaster(page, 0.5);
  await expect.poll(async () => (await lit(page)).length).toBe(6);
  await expect.poll(async () => (await lit(page))[0]).toBe('fresnel-l:0.502');
  const before = await lit(page);

  const start = page.getByRole('button', { name: 'Line check', exact: true });
  await start.click();
  const ask = page.getByRole('dialog', { name: 'Start a line check?' });
  await expect(ask.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(ask).toHaveCount(0);
  await expect(panel(page)).toHaveCount(0);
  await start.click();
  await ask.getByRole('button', { name: 'Start' }).click();
  await key(page, 'Pause').click();
  await expect(shown(page)).toContainText('paused');
  await expect(panel(page)).toContainText('Master is at 50%. The check ignores it.');
  await expect.poll(async () => (await lit(page)).length).toBe(1);
  expect((await lit(page))[0]).toContain(':1.000');
  await key(page, 'Stop').click();
  await expect(panel(page)).toHaveCount(0);
  await expect.poll(() => lit(page)).toEqual(before);
  await expect(page.getByTestId('now')).toContainText('Everything');

  // Back ends a check too, and still goes back.
  await start.click();
  await ask.getByRole('button', { name: 'Start' }).click();
  await expect(shown(page)).toBeVisible();
  await page.getByRole('button', { name: 'Back', exact: true }).click();
  await expect(panel(page)).toHaveCount(0);
  await expect(page.getByTestId('now')).toContainText('Before cue 1');

  // Show mode ends one, and hides the way to start another.
  await expect.poll(() => lit(page), { timeout: 8000 }).toEqual([]);
  await start.click();
  await expect(shown(page)).toBeVisible();
  await page.locator('.mode').click();
  await expect(panel(page)).toHaveCount(0);
  await expect(start).toHaveCount(0);
  await page.locator('.mode').click();
});

test('cable order can be changed, and the check follows it', async ({ page }) => {
  await page.getByRole('button', { name: 'Fixtures', exact: true }).click();
  const cable = page.getByRole('region', { name: 'Cable order' });
  const names = cable.locator('.cable-name');
  await expect(names).toHaveText([
    'Fresnel L',
    'Left stand, left',
    'Left stand, right',
    'Right stand, left',
    'Right stand, right',
    'Fresnel R',
  ]);
  await cable.getByRole('button', { name: 'Move Left stand, left up' }).click();
  await expect(names.first()).toHaveText('Left stand, left');
  await expect(names.nth(1)).toHaveText('Fresnel L');
  // It's an ordinary edit: undo takes it back.
  await page.keyboard.press('Control+z');
  await expect(names.first()).toHaveText('Fresnel L');
  await page.keyboard.press('Control+Shift+z');
  await expect(names.first()).toHaveText('Left stand, left');

  await page.getByRole('button', { name: 'Line check', exact: true }).click();
  await expect(shown(page)).toContainText('Left stand, left');
  await key(page, 'Stop').click();
  await cable.getByRole('button', { name: 'Go by address' }).click();
  await expect(names.first()).toHaveText('Fresnel L');
});

test('a phone runs the check and marks lights', async ({ page, browser }) => {
  await page.getByTestId('connect').click();
  const toggle = page.getByRole('switch', { name: 'Phones and tablets' });
  if ((await toggle.getAttribute('aria-checked')) !== 'true') await toggle.click();
  const code = (await page.getByTestId('join-code').textContent())!.trim();
  await page.getByRole('button', { name: 'Close' }).click();
  const context = await browser.newContext({ viewport: { width: 390, height: 800 } });
  try {
    const p = await context.newPage();
    await p.goto(`${PHONE}#join=${code}`);
    await p.getByRole('button', { name: 'Stage', exact: true }).click();
    await p.getByRole('button', { name: 'Line check', exact: true }).click();
    await expect(shown(p)).toContainText('1 of 6');
    await expect(shown(p)).toContainText('Fresnel L');
    // Only the check, so a stray tap can't press GO.
    await expect(p.getByRole('button', { name: 'GO', exact: true })).toHaveCount(0);
    await key(p, 'Next').click();
    await expect(shown(p)).toContainText('Left stand, left');
    await key(p, "This one didn't light").click();
    await expect(shown(p)).toContainText('paused');
    await expect(panel(p)).toContainText('the output of “Fresnel L”, the light before it');
    // It fits a phone without scrolling sideways.
    expect(await p.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);

    // The laptop sees the same thing, and one coming on later changes the hint.
    await expect(shown(page)).toContainText('Left stand, left');
    await key(page, 'Next').click();
    await expect(shown(p)).toContainText('3 of 6');
    await key(p, 'Next').click();
    await expect(shown(p)).toContainText('4 of 6');
    await expect(panel(p)).toContainText('address (11), mode (9 Channel) and power');
    await key(p, 'Previous').click();
    await key(p, 'Previous').click();
    await key(p, "It's on now").click();
    await expect(panel(p)).not.toContainText('address (11)');
    await key(p, "This one didn't light").click();

    // The phone goes away while it's paused: the laptop can still stop it.
    await context.close();
    await expect(shown(page)).toContainText('paused');
    await key(page, 'Stop').click();
    await expect(panel(page)).toContainText('Line check stopped');
    await expect(panel(page)).toContainText('Left stand, left');
    await key(page, 'Close').click();
    await expect(panel(page)).toHaveCount(0);
  } finally {
    await context.close();
    await page.getByTestId('connect').click();
    await page.getByRole('switch', { name: 'Phones and tablets' }).click();
    await page.getByRole('button', { name: 'Close' }).click();
  }
});
