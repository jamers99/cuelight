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
  // Each control says what it does in the lighting app, and the profile's help shows below.
  await expect(page.getByRole('button', { name: 'Pad 6-1' })).toHaveText('GO');
  await expect(page.getByRole('button', { name: 'Pad 1-8' })).toHaveText('1');
  await expect(page.getByRole('button', { name: 'Volume button' })).toHaveText('Pick 1');
  await expect(page.getByRole('heading', { name: 'How it works in the lighting app' })).toBeVisible();
  await expect(page.getByText('Bottom row:')).toBeVisible();
  // Pressing works without errors, even with no app listening.
  await page.getByRole('button', { name: 'Pad 6-1' }).click();
  await page.getByRole('slider', { name: 'Fader 1' }).fill('64');
  await expect(page.getByText('Running')).toBeVisible();
});

test('two fingers can hold Shift and a light button at once', async ({ page }) => {
  await page.goto(`http://127.0.0.1:${simPort}/`);
  await expect(page.getByText('Running')).toBeVisible();
  const shift = page.getByRole('button', { name: 'Shift' });
  const light = page.getByRole('button', { name: 'Volume button' });
  const touch = (pointerId: number) => ({ pointerId, pointerType: 'touch', bubbles: true });
  await shift.dispatchEvent('pointerdown', touch(2));
  await light.dispatchEvent('pointerdown', touch(3));
  await expect(shift).toHaveClass(/down/);
  await expect(light).toHaveClass(/down/);
  // Lifting one finger lets go of only its own button.
  await light.dispatchEvent('pointerup', touch(3));
  await expect(light).not.toHaveClass(/down/);
  await expect(shift).toHaveClass(/down/);
  // Another pointer passing over Shift doesn't let go of it.
  await shift.dispatchEvent('pointerleave', touch(4));
  await expect(shift).toHaveClass(/down/);
  await shift.dispatchEvent('pointerup', touch(2));
  await expect(shift).not.toHaveClass(/down/);
});
