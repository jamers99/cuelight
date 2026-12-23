import { expect, test, type Page } from '@playwright/test';
import { freshShow } from './helpers';

test.beforeEach(async ({ page }, info) => {
  await freshShow(page, info.project.name);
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
  await page.getByRole('button', { name: 'White lights', exact: true }).click();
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

test('update and delete ask first, starting on Cancel; copy puts a copy below', async ({ page }) => {
  await recordTwoCues(page);
  const row = (i: number) => page.locator(`.cues li[data-index="${i}"]`);
  await row(0).locator('.num').click();
  await expect(now(page)).toContainText('Blue wash');

  // Update on cue 2's row names it and says cue 1 is live.
  await row(1).hover();
  await row(1).getByRole('button', { name: 'Update' }).click();
  const ask = page.getByRole('dialog', { name: "Replace cue 2, Speaker, with what's on stage?" });
  await expect(ask).toContainText('Cue 1 is live now.');
  // Space out of habit presses Cancel, and isn't a GO either.
  await page.keyboard.press('Space');
  await expect(ask).toHaveCount(0);
  await page.waitForTimeout(300);
  await expect(now(page)).toContainText('Blue wash');

  // Replace really does save it.
  await row(1).hover();
  await row(1).getByRole('button', { name: 'Update' }).click();
  await ask.getByRole('button', { name: 'Replace' }).click();
  await expect(ask).toHaveCount(0);
  await row(1).locator('.num').click();
  await expect(now(page)).toContainText('Speaker');
  await expectLevel(page, 'q12-ll', 1.0);
  await expectLevel(page, 'fresnel-l', 0.0);

  // Copy cue 1: the copy goes right below it.
  await row(0).hover();
  await row(0).getByRole('button', { name: 'Copy' }).click();
  await expect(page.locator('.cues li')).toHaveCount(3);
  await expect(row(1).locator('.name')).toContainText('Blue wash copy');
  await expect(row(2).locator('.name')).toContainText('Speaker');
  await expect(now(page)).toContainText('Speaker');

  // Delete starts on Cancel too: Enter keeps the cue.
  await row(1).hover();
  await row(1).getByRole('button', { name: 'Delete' }).click();
  const del = page.getByRole('dialog', { name: 'Delete cue 2?' });
  await expect(del).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(del).toHaveCount(0);
  await expect(page.locator('.cues li')).toHaveCount(3);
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

test('fade override', async ({ page }) => {
  await recordTwoCues(page);
  await page.locator('.cues li[data-index="0"] .num').click();
  await expect(now(page)).toContainText('Blue wash');
  const next = page.getByTestId('next');
  const blackout = page.locator('.live .blackout');
  const group = page.getByRole('group', { name: 'Fade override' });
  await expect(next).not.toContainText('→');
  await expect(page.getByRole('button', { name: "Fade: each cue's own time" })).toHaveAttribute('aria-pressed', 'true');

  // Picking a time lights it up and shows it on Next and the Blackout key.
  await page.getByRole('button', { name: 'Fade override 5s' }).click();
  await expect(group).toHaveClass(/(^|\s)on(\s|$)/);
  await expect(next).toContainText('3s → 5s');
  await expect(blackout).toContainText('5s');

  // Snap: GO (saved 3 s) is instant.
  await page.getByRole('button', { name: 'Fade override Snap' }).click();
  await expect(next).toContainText('3s → Snap');
  await page.getByRole('button', { name: 'GO', exact: true }).click();
  await expect(now(page)).toContainText('Speaker');
  await expectLevel(page, 'fresnel-l', 0.5, 1000);

  // Off: back to normal, and the saved time is unchanged.
  await page.getByRole('button', { name: "Fade: each cue's own time" }).click();
  await expect(group).not.toHaveClass(/(^|\s)on(\s|$)/);
  await expect(page.getByRole('button', { name: 'Blackout', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Back', exact: true }).click();
  await expect(now(page)).toContainText('Blue wash');
  await expect(next).toContainText('Speaker');
  await expect(next).toContainText('3s');
  await expect(next).not.toContainText('→');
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
  // Running the show, tapping anywhere on a cue's row goes to it.
  await page.getByRole('button', { name: 'Go to cue 1, Blue wash' }).click();
  await expect(now(page)).toContainText('Blue wash');
  await page.locator('.mode').click();
  await expect(page.getByRole('button', { name: 'Record new cue' })).toBeVisible();
});

test('a new show can start with an empty stage', async ({ page }, info) => {
  await page.getByRole('button', { name: 'File' }).click();
  await page.getByRole('button', { name: 'New show…' }).click();
  const dialog = page.getByRole('dialog', { name: 'New show' });
  const keep = dialog.getByRole('checkbox', { name: /Use the 6 lights from/ });
  await expect(keep).toBeChecked();
  await keep.uncheck();
  await dialog.getByRole('textbox').fill(`e2e empty ${info.project.name} ${Date.now()}`);
  await dialog.getByRole('button', { name: 'Make it' }).click();

  await expect(page.locator('[data-light]')).toHaveCount(0);
  const empty = page.getByTestId('empty-stage');
  await expect(empty).toContainText('No lights yet');
  await empty.getByRole('button', { name: 'Set up lights' }).click();
  await expect(page.getByText('No lights yet. Find yours in the library')).toBeVisible();
});

test('deleting a show takes it off the Open list', async ({ page }) => {
  const name = await page.locator('.show-name').innerText();
  await page.getByRole('button', { name: 'File' }).click();
  await expect(page.locator('.menu').getByRole('button', { name, exact: true })).toBeVisible();
  await page.getByRole('button', { name: `Delete “${name}”` }).click();
  const dialog = page.getByRole('dialog', { name: `Delete “${name}”?` });
  await expect(dialog).toContainText('.bak');
  await expect(dialog).toContainText('Another show opens next');
  await dialog.getByRole('button', { name: 'Delete' }).click();

  await expect(page.locator('.show-name')).not.toHaveText(name);
  await page.getByRole('button', { name: 'File' }).click();
  await expect(page.locator('.menu').getByRole('button', { name, exact: true })).toHaveCount(0);
});
