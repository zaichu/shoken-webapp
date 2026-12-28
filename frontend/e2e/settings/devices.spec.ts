import type { Page } from '@playwright/test';
import { expect, test, json, mockSession } from '../support/test';

const devices = [
  { id: 'device-current', browser: 'chrome', last_used_at: '2026-10-31T00:12:00Z', is_current: true },
  { id: 'device-other', browser: 'firefox', last_used_at: '2026-10-24T13:20:00Z', is_current: false },
].map((device) => ({
  ...device,
  region: 'Tokyo',
  country: 'JP',
  os: 'windows',
}));

async function openDevices(page: Page) {
  const warnings: string[] = [];
  page.on('console', (message) => {
    if (/disposed|panicked/.test(message.text())) warnings.push(message.text());
  });
  let remaining = devices;
  await mockSession(page);
  await page.route(/\/api\/v1\/(?:login-history|operation-logs)(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: [] })),
  );
  await page.route(/\/api\/v1\/notification-settings$/, (route) =>
    route.fulfill(json({ login_notify_enabled: false })),
  );
  await page.route(/\/api\/v1\/devices$/, (route) => route.fulfill(json({ data: remaining })));
  await page.goto('/settings#devices');
  await expect(page.getByTestId('device-revoke')).toHaveCount(devices.length);
  return { warnings, removeDevice: (id: string) => (remaining = devices.filter((device) => device.id !== id)) };
}

async function openOtherTab(page: Page) {
  const other = await page.context().newPage();
  await mockSession(other);
  await other.goto('/settings');
  await other.getByRole('button', { name: 'アカウントを削除' }).click();
  await expect(other.getByRole('dialog')).toBeVisible();
  return other;
}

/** DELETE を止めておき、指定した応答で返す */
async function holdDelete(page: Page, path: RegExp) {
  let respond!: (status: number) => void;
  const status = new Promise<number>((resolve) => (respond = resolve));
  await page.route(path, async (route) => {
    const code = await status;
    return route.fulfill(code === 204 ? { status: code } : json({ error: { code: 'BAD_REQUEST', message: '失敗' } }, code));
  });
  return respond;
}

async function expectCannotClose(page: Page) {
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('button', { name: 'キャンセル' })).toBeDisabled();
  await expect(dialog.getByRole('button', { name: '閉じる' })).toBeDisabled();
  await dialog.dispatchEvent('keydown', { key: 'Escape', bubbles: true });
  await dialog.click({ position: { x: 5, y: 5 } });
  await expect(dialog).toBeVisible();
}

test('同じ地域の端末は最終利用とブラウザで識別でき、使用中の端末だけログアウトを知らせる', async ({ page }) => {
  await openDevices(page);
  const dialog = page.getByRole('dialog');
  for (const [i, time, browser] of [[0, '10/31 09:12', 'Chrome'], [1, '10/24 22:20', 'Firefox']] as const) {
    await page.getByTestId('device-revoke').nth(i).click();
    const text = await dialog.innerText();
    expect.soft(text).toContain(time);
    expect.soft(text).toContain(browser);
    expect.soft(text).toContain('Windows');
    expect.soft(text.includes('ログアウト')).toBe(i === 0);
    expect.soft(text).not.toMatch(/削除|復元/);
    await dialog.getByRole('button', { name: 'キャンセル' }).click();
  }
  await page.getByTestId('device-logout-all').click();
  await expect(dialog).not.toContainText(/削除|復元/);
});

test('端末の解除は実行中に閉じられず、成功すると閉じて一覧を取り直す', async ({ page }) => {
  const { warnings, removeDevice } = await openDevices(page);
  const other = await openOtherTab(page);
  const respond = await holdDelete(page, /\/api\/v1\/devices\/device-other$/);
  await page.getByTestId('device-revoke').nth(1).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: /解除/ }).click();
  await expectCannotClose(page);

  removeDevice('device-other');
  respond(204);
  await expect(dialog).toHaveCount(0);
  await expect(page.getByTestId('device-revoke')).toHaveCount(1);
  await expect(other.getByRole('dialog')).toBeVisible();
  expect(warnings).toEqual([]);
});

test('端末の解除に失敗したら理由を出して閉じられ、開き直すと消えている', async ({ page }) => {
  const { warnings } = await openDevices(page);
  const respond = await holdDelete(page, /\/api\/v1\/devices\/device-other$/);
  await page.getByTestId('device-revoke').nth(1).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: /解除/ }).click();
  respond(400);
  await expect(dialog.getByRole('alert')).toBeVisible();
  await dialog.getByRole('button', { name: 'キャンセル' }).click();
  await expect(dialog).toHaveCount(0);

  await page.getByTestId('device-revoke').nth(1).click();
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole('alert')).toHaveCount(0);
  expect(warnings).toEqual([]);
});

test('使用中の端末を解除すると未ログインになる', async ({ page }) => {
  const { warnings } = await openDevices(page);
  const other = await openOtherTab(page);
  const respond = await holdDelete(page, /\/api\/v1\/devices\/device-current$/);
  await page.getByTestId('device-revoke').first().click();
  await page.getByRole('dialog').getByRole('button', { name: /解除/ }).click();
  respond(204);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.locator('#devices')).toHaveCount(0);
  await expect(other).toHaveURL(/\/login/);
  await expect(other.getByRole('dialog')).toHaveCount(0);
  expect(warnings).toEqual([]);
});

test('すべてログアウトは実行中に閉じられず、失敗のあとやり直すと未ログインになる', async ({ page }) => {
  const { warnings } = await openDevices(page);
  const other = await openOtherTab(page);
  const fail = await holdDelete(page, /\/api\/v1\/sessions$/);
  await page.getByTestId('device-logout-all').click();
  const dialog = page.getByRole('dialog');
  const confirm = dialog.getByRole('button', { name: /ログアウト/ });
  await confirm.click();
  await expectCannotClose(page);
  fail(400);
  await expect(dialog.getByRole('alert')).toBeVisible();
  await expect(other.getByRole('dialog')).toBeVisible();

  const succeed = await holdDelete(page, /\/api\/v1\/sessions$/);
  await confirm.click();
  await expect(dialog.getByRole('alert')).toHaveCount(0);
  succeed(204);
  await expect(dialog).toHaveCount(0);
  await expect(page.locator('#devices')).toHaveCount(0);
  await expect(other).toHaveURL(/\/login/);
  await expect(other.getByRole('dialog')).toHaveCount(0);
  expect(warnings).toEqual([]);
});
