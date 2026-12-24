import { expect, test, type Page } from '@playwright/test';
import { freshShow } from './helpers';

// Same stand-in for a phone on the Wi-Fi as remote.spec.ts.
const PHONE = 'http://127.0.0.2:7711/';

const YES = "Yes, it's on";
const start = (page: Page) => page.getByRole('button', { name: 'Preshow check', exact: true });
const panel = (page: Page) => page.getByRole('region', { name: 'Preshow check' });
const shown = (page: Page) => page.getByTestId('line-check');
const key = (page: Page, name: string) => panel(page).getByRole('button', { name, exact: true });
/** Every light that's up on the stage drawing, as "id:level". */
const lit = (page: Page) =>
  page.locator('[data-light]').evaluateAll((els) =>
    els
      .filter((e) => Number(e.getAttribute('data-intensity')) > 0)
      .map((e) => `${e.getAttribute('data-light')}:${e.getAttribute('data-intensity')}`),
  );
const sideways = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth);

/** Answer the lights from `from` (of 6) on, once each is up. */
async function answer(page: Page, from: number, works: boolean[]) {
  for (const [i, yes] of works.entries()) {
    await expect(shown(page)).toContainText(`${from + i} of 6`);
    await key(page, yes ? YES : 'No').click();
  }
}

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

test('goes through the lights one at a time, then shows the results', async ({ page }) => {
  // The stage is dark, so it starts without asking.
  await start(page).click();
  await expect(shown(page)).toContainText('1 of 6');
  await expect(shown(page)).toContainText('Fresnel L');
  await expect(shown(page)).toContainText('DMX address 1');
  await expect.poll(() => lit(page)).toEqual(['fresnel-l:1.000']);
  // The light controls are away: changes couldn't be seen.
  await expect(page.locator('#brightness')).toHaveCount(0);
  await expect(key(page, 'Previous')).toBeDisabled();
  // It waits for an answer.
  await page.waitForTimeout(3000);
  await expect(shown(page)).toContainText('1 of 6');

  await key(page, YES).click();
  await expect(shown(page)).toContainText('2 of 6');
  await expect.poll(() => lit(page)).toEqual(['q12-ll:1.000']);
  await expect(page.locator('[data-light="q12-ll"]')).toHaveAttribute('data-color', '255,255,255');
  // A wrong answer can be taken back.
  await key(page, YES).click();
  await expect(shown(page)).toContainText('3 of 6');
  await key(page, 'Previous').click();
  await expect(shown(page)).toContainText('Left stand, left');
  await answer(page, 2, [false, true, true, false, false]);

  await expect(panel(page)).toContainText('Preshow check done');
  await expect(panel(page)).toContainText("3 of 6 didn't come on.");
  const results = panel(page).getByRole('list', { name: 'Results' }).locator('li');
  await expect(results.locator('.said')).toHaveText(['On', 'Not on', 'On', 'On', 'Not on', 'Not on']);
  // A light further along came on, so it's this one's own settings.
  await expect(results.nth(1)).toContainText('address (11), mode (9 Channel) and power');
  await expect(results.nth(4)).toContainText('the output of “Right stand, left”, the light before it');
  await expect(results.nth(5)).toContainText('than “Right stand, right”');
  await expect.poll(() => lit(page)).toEqual([]);
  await expect(page.getByTestId('saved')).toContainText('Saved');

  // Previous goes back to the last light to answer it again.
  await key(page, 'Previous').click();
  await answer(page, 6, [true]);
  await expect(panel(page)).toContainText("2 of 6 didn't come on.");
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

  await start(page).click();
  const ask = page.getByRole('dialog', { name: 'Start the preshow check?' });
  await expect(ask.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(ask).toHaveCount(0);
  await expect(panel(page)).toHaveCount(0);
  await start(page).click();
  await ask.getByRole('button', { name: 'Start' }).click();
  await expect(shown(page)).toContainText('1 of 6');
  await expect(panel(page)).toContainText('Master is at 50%. The check ignores it.');
  await expect.poll(async () => (await lit(page)).length).toBe(1);
  expect((await lit(page))[0]).toContain(':1.000');
  await key(page, 'Stop').click();
  await expect(panel(page)).toHaveCount(0);
  await expect.poll(() => lit(page)).toEqual(before);
  await expect(page.getByTestId('now')).toContainText('Everything');

  // Back ends a check too, and still goes back.
  await start(page).click();
  await ask.getByRole('button', { name: 'Start' }).click();
  await expect(shown(page)).toBeVisible();
  await page.getByRole('button', { name: 'Back', exact: true }).click();
  await expect(panel(page)).toHaveCount(0);
  await expect(page.getByTestId('now')).toContainText('Before cue 1');

  // Show mode ends one, and hides the way to start another.
  await expect.poll(() => lit(page), { timeout: 8000 }).toEqual([]);
  await start(page).click();
  await expect(shown(page)).toBeVisible();
  await page.locator('.mode').click();
  await expect(panel(page)).toHaveCount(0);
  await expect(start(page)).toHaveCount(0);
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

  await start(page).click();
  await expect(shown(page)).toContainText('Left stand, left');
  await key(page, 'Stop').click();
  await cable.getByRole('button', { name: 'Go by address' }).click();
  await expect(names.first()).toHaveText('Fresnel L');
});

test('a phone runs the check while the laptop follows along', async ({ page, browser }) => {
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
    await start(p).click();
    await expect(shown(p)).toContainText('1 of 6');
    await expect(shown(p)).toContainText('Fresnel L');
    // Only the check, so a stray tap can't press GO.
    await expect(p.getByRole('button', { name: 'GO', exact: true })).toHaveCount(0);
    // It fits a phone without scrolling sideways.
    expect(await sideways(p)).toBeLessThanOrEqual(390);
    await answer(p, 1, [true, false]);

    // The laptop sees the same thing, and can answer too.
    await expect(shown(page)).toContainText('3 of 6');
    await key(page, 'Previous').click();
    await expect(shown(p)).toContainText('Left stand, left');
    await answer(p, 2, [true, true, true, false, true]);

    await expect(panel(p)).toContainText('Preshow check done');
    await expect(panel(p)).toContainText("1 of 6 didn't come on.");
    await expect(panel(p)).toContainText('address (41), mode (9 Channel) and power');
    expect(await sideways(p)).toBeLessThanOrEqual(390);
    await expect(panel(page)).toContainText('Preshow check done');
    await key(p, 'Close').click();
    await expect(panel(page)).toHaveCount(0);
  } finally {
    await context.close();
    await page.getByTestId('connect').click();
    await page.getByRole('switch', { name: 'Phones and tablets' }).click();
    await page.getByRole('button', { name: 'Close' }).click();
  }
});
