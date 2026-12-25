import { expect, test, type Page } from '@playwright/test';
import { freshShow } from './helpers';

// Same stand-in for a phone on the Wi-Fi as remote.spec.ts.
const PHONE = 'http://127.0.0.2:7711/';

const YES = "Yes, it's on";
const start = (page: Page) => page.getByRole('button', { name: 'Preshow check', exact: true });
const panel = (page: Page) => page.getByRole('region', { name: 'Preshow check' });
const shown = (page: Page) => page.getByTestId('line-check');
const key = (page: Page, name: string) => panel(page).getByRole('button', { name, exact: true });
const results = (page: Page) => panel(page).getByRole('list', { name: 'Results' }).locator('li');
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

test.beforeEach(async ({ page }, info) => {
  await freshShow(page, `line check ${info.project.name}`);
});

test('goes through the lights one at a time, then shows the results', async ({ page }) => {
  await start(page).click();
  await expect(shown(page)).toContainText('1 of 6');
  await expect(shown(page)).toContainText('Fresnel L');
  await expect(shown(page)).toContainText('DMX address 1');
  await expect(panel(page)).toContainText('The output is on Simulator');
  await expect.poll(() => lit(page)).toEqual(['fresnel-l:1.000']);
  await expect(key(page, 'Previous')).toBeDisabled();

  await key(page, YES).click();
  await expect.poll(() => lit(page)).toEqual(['q12-ll:1.000']);
  await expect(page.locator('[data-light="q12-ll"]')).toHaveAttribute('data-color', '255,255,255');
  // A wrong answer can be taken back.
  await key(page, YES).click();
  await expect(shown(page)).toContainText('3 of 6');
  await key(page, 'Previous').click();
  await expect(shown(page)).toContainText('Left stand, left');
  await answer(page, 2, [false, true, true, false, false]);

  await expect(panel(page)).toContainText('Preshow check done');
  await expect(results(page).locator('.said')).toHaveText(['On', 'Not on', 'On', 'On', 'Not on', 'Not on']);
  // A light further along came on, so it's this one's own settings.
  await expect(results(page).nth(1)).toContainText('address (11), mode (9 Channel) and power');
  await expect(results(page).nth(4)).toContainText('the output of “Right stand, left”, the light before it');
  await expect(results(page).nth(5)).toContainText('than “Right stand, right”');
  await expect.poll(() => lit(page)).toEqual([]);
  await key(page, 'Close').click();
  await expect(panel(page)).toHaveCount(0);

  // Show mode ends one, and hides the way to start another.
  await start(page).click();
  await expect(shown(page)).toBeVisible();
  await page.locator('.mode').click();
  await expect(panel(page)).toHaveCount(0);
  await expect(start(page)).toHaveCount(0);
  await page.locator('.mode').click();
});

test('the check and its hints follow the cable order from Fixtures', async ({ page }) => {
  await page.getByRole('button', { name: 'Fixtures', exact: true }).click();
  const names = page.locator('tr[data-patch] td:nth-child(2)');
  const byAddress = ['Fresnel L', 'Left stand, left', 'Left stand, right', 'Right stand, left', 'Right stand, right', 'Fresnel R'];
  await expect(names).toHaveText(byAddress);
  await page.getByRole('button', { name: 'Reverse cable order' }).click();
  const reversed = [...byAddress].reverse();
  await expect(names).toHaveText(reversed);
  await page.getByRole('button', { name: 'Move Fresnel R down' }).click();
  await expect(names.first()).toHaveText('Right stand, right');
  // Moving a light doesn't open it for editing.
  await expect(page.getByRole('region', { name: 'Edit light' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Move Fresnel R up' }).click();
  await expect(names).toHaveText(reversed);

  // The cable between the stands is out, so the whole left side is dark.
  await start(page).click();
  await expect(shown(page)).toContainText('Fresnel R');
  await answer(page, 1, [true, true, true, false, false, false]);
  await expect(results(page).nth(3)).toContainText('the output of “Right stand, left”, the light before it');
  await expect(results(page).nth(4)).toContainText('than “Left stand, right”');
  await key(page, 'Close').click();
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
    await expect(shown(p)).toContainText('Fresnel L');
    // Only the check, so a stray tap can't press GO.
    await expect(p.getByRole('button', { name: 'GO', exact: true })).toHaveCount(0);
    expect(await sideways(p)).toBeLessThanOrEqual(390);
    await answer(p, 1, [true, false]);

    // The laptop sees the same thing, and can answer too.
    await expect(shown(page)).toContainText('3 of 6');
    await key(page, 'Previous').click();
    await expect(shown(p)).toContainText('Left stand, left');
    await answer(p, 2, [true, true, true, false, true]);

    await expect(panel(p)).toContainText('Preshow check done');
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
