import { expect, test } from '@playwright/test';
import { freshShow } from './helpers';

test.beforeEach(async ({ page }, info) => {
  await freshShow(page, info.project.name);
});

const rows = (page: import('@playwright/test').Page) => page.locator('tr[data-patch]');

test('add lights from the library, readdress one, then remove them', async ({ page }) => {
  await page.getByRole('button', { name: 'Fixtures', exact: true }).click();
  await expect(rows(page)).toHaveCount(6);

  await page.getByLabel('Search fixtures').fill('slimpar 38');
  await page.locator('.results button').filter({ hasText: 'SlimPAR 38' }).first().click();
  await page.getByLabel('How many').fill('2');
  await page.getByLabel('Group').fill('Back truss');
  await page.getByRole('button', { name: 'Add 2 lights' }).click();

  // They take the first free channels: 4-6 and 7-9.
  await expect(rows(page)).toHaveCount(8);
  const first = rows(page).filter({ hasText: 'SlimPAR 38 1' });
  await expect(first).toContainText('4-6');
  await expect(rows(page).filter({ hasText: 'SlimPAR 38 2' })).toContainText('7-9');
  await expect(page.locator('[data-light]')).toHaveCount(8);

  // Move one to channel 100.
  await first.click();
  const edit = page.getByRole('region', { name: 'Edit light' });
  await edit.getByLabel('Start channel').fill('100');
  await edit.getByLabel('Start channel').press('Enter');
  await expect(rows(page).filter({ hasText: 'SlimPAR 38 1' })).toContainText('100-102');

  // Overlapping another light is refused.
  await edit.getByLabel('Start channel').fill('1');
  await edit.getByLabel('Start channel').press('Enter');
  await expect(page.getByRole('alert')).toContainText('overlap');
  await expect(rows(page).filter({ hasText: 'SlimPAR 38 1' })).toContainText('100-102');

  // Remove both.
  for (const name of ['SlimPAR 38 1', 'SlimPAR 38 2']) {
    await rows(page).filter({ hasText: name }).click();
    await page.getByRole('region', { name: 'Edit light' }).getByRole('button', { name: 'Remove' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Remove' }).click();
  }
  await expect(rows(page)).toHaveCount(6);
});

test('aim a beam by dragging its handle, then put it back', async ({ page }) => {
  await page.getByRole('button', { name: 'Fixtures', exact: true }).click();
  const handle = page.locator('[data-beam=q12-ll]');
  const before = await handle.getAttribute('transform');
  const box = (await handle.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + 160, box.y + 40, { steps: 5 });
  await page.mouse.up();

  // The handle stays where it was dropped, and the light is picked for editing.
  await expect(handle).not.toHaveAttribute('transform', before!);
  const edit = page.getByRole('region', { name: 'Edit light' });
  await expect(edit).toContainText('Left stand, left');
  await expect(edit).toContainText('The beam is aimed by hand');

  await edit.getByRole('button', { name: 'Put it back' }).click();
  await expect(handle).toHaveAttribute('transform', before!);
  await expect(edit).not.toContainText('aimed by hand');
});
