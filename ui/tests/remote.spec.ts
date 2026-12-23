import { expect, test } from '@playwright/test';
import { freshShow } from './helpers';

// The server is started with --lan 127.0.0.2, so a second "device" can join
// at that address the way a phone on the Wi-Fi would.
const PHONE = 'http://127.0.0.2:7711/';

test('a phone joins with the code and runs the show', async ({ page, browser }, info) => {
  await freshShow(page, info.project.name);
  await page.getByTestId('connect').click();
  const toggle = page.getByRole('switch', { name: 'Phones and tablets' });
  if ((await toggle.getAttribute('aria-checked')) !== 'true') await toggle.click();
  const code = (await page.getByTestId('join-code').textContent())!.trim();
  expect(code).toMatch(/^\d{6}$/);
  await expect
    .poll(() => page.getByAltText('QR code to join').evaluate((img) => (img as HTMLImageElement).naturalWidth))
    .toBeGreaterThan(0);

  const phone = await browser.newContext({ viewport: { width: 390, height: 800 } });
  try {
    const p = await phone.newPage();
    await p.goto(PHONE);
    await expect(p.getByRole('heading', { name: 'Join the lights' })).toBeVisible();
    await p.getByLabel('Join code').fill('000000' === code ? '111111' : '000000');
    await p.getByRole('button', { name: 'Join' }).click();
    await expect(p.getByText("That code isn't right.")).toBeVisible();

    await p.getByLabel('Join code').fill(code);
    await p.getByRole('button', { name: 'Join' }).click();
    await expect(p.getByRole('button', { name: 'GO', exact: true })).toBeVisible();
    await expect(page.getByText(/\d+ devices? (has|have) joined/)).toBeVisible();

    // The phone's blackout reaches the laptop.
    await p.getByRole('button', { name: 'Blackout', exact: true }).click();
    await page.getByRole('button', { name: 'Close' }).click();
    await expect(page.getByRole('button', { name: 'Blackout is ON' })).toBeVisible();
    await page.getByRole('button', { name: 'Blackout is ON' }).click();

    // Show mode goes on from the phone in one tap, and asks before going off.
    const toShow = { name: 'Program mode, switch to show mode' };
    const toProgram = { name: 'Show mode is on, switch to program mode' };
    await p.getByRole('button', toShow).click();
    await expect(page.getByRole('button', toProgram)).toBeVisible();
    await p.getByRole('button', toProgram).click();
    const leave = p.getByRole('dialog', { name: 'Leave show mode?' });
    await expect(leave.getByText('Editing comes back on every screen.')).toBeVisible();
    // Cancel has the focus, so a stray tap or key doesn't leave show mode.
    await expect(leave.getByRole('button', { name: 'Cancel' })).toBeFocused();
    await leave.getByRole('button', { name: 'Cancel' }).click();
    await expect(leave).toHaveCount(0);
    await expect(page.getByRole('button', toProgram)).toBeVisible();
    await p.getByRole('button', toProgram).click();
    await leave.getByRole('button', { name: 'Leave show mode' }).click();
    await expect(page.getByRole('button', toShow)).toBeVisible();
    await expect(p.getByRole('button', toShow)).toBeVisible();

    // A joined phone can't turn on agents.
    const answer = await p.evaluate(
      () =>
        new Promise<string>((resolve) => {
          const ws = new WebSocket(`ws://${location.host}/ws`);
          ws.onopen = () => ws.send(JSON.stringify({ type: 'set_agents', on: true }));
          ws.onmessage = (ev) => {
            const msg = JSON.parse(ev.data);
            if (msg.type === 'error') resolve(msg.message);
          };
          setTimeout(() => resolve('no answer'), 3000);
        }),
    );
    expect(answer).toContain('only the laptop');
  } finally {
    await phone.close();
    await page.getByTestId('connect').click();
    await page.getByRole('switch', { name: 'Phones and tablets' }).click();
    await page.getByRole('button', { name: 'Close' }).click();
  }
});

test('the connect panel shows the controller', async ({ page }, info) => {
  await freshShow(page, info.project.name);
  await page.getByTestId('connect').click();
  // No controller on the test machine.
  await expect(page.getByText('Plug in an APC mini mk2')).toBeVisible();
  await page.getByRole('button', { name: 'Close' }).click();
});
