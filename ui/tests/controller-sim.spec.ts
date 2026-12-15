import { expect, test } from '@playwright/test';

// Matches simPort in playwright.config.ts.
const simPort = 7712;

// The on-screen controller is its own little program (crates/controller-sim),
// drawn from the APC mini mk2 profile file.
test('the on-screen APC mini mk2 draws every pad, button and fader', async ({ page }) => {
  await page.goto(`http://127.0.0.1:${simPort}/`);
  await expect(page.getByRole('heading', { name: 'APC mini mk2 (on screen)' })).toBeVisible();
  await expect(page.getByText('Running')).toBeVisible();
  await expect(page.locator('button.pad')).toHaveCount(64);
  await expect(page.locator('button.button')).toHaveCount(17);
  await expect(page.locator('input[type=range]')).toHaveCount(9);
  await expect(page.getByRole('slider', { name: 'Master fader' })).toBeVisible();
  // Pressing works without errors, even with no app listening.
  await page.getByRole('button', { name: 'Pad 6-1' }).click();
  await page.getByRole('slider', { name: 'Fader 1' }).fill('64');
  await expect(page.getByText('Running')).toBeVisible();
});
