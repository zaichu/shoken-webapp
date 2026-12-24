import type { BrowserContext, Page } from '@playwright/test';
import { expect, json, loggedOutHomeIndicator, test, MOCK_USER, mockSession, paginated } from '../support/test';
import { mockCsvKindStats, openCsvDelete } from '../support/csv-page';

const ACTIVITY_KEY = 'last_activity_at';
const MINUTE = 60_000;
const OTHER_USER = { ...MOCK_USER, id: '00000000-0000-0000-0000-000000000003', name: '別の利用者' };
const ASSET_BALANCES = Array.from({ length: 30 }, (_, index) => ({
  id: `asset-${index}`,
  security_code: String(9900 + index),
  security_name: `架空商事${index}`,
  account: '特定',
  shares: 100,
  average_purchase_price: 900,
  total_purchase_amount: 90000,
  current_price: 1000,
  daily_change: 10,
  created_at: '2026-01-01T00:00:00Z',
}));

async function logoutViaUserMenu(page: Page) {
  await page.getByRole('button', { name: 'メニュー' }).click();
  await page.getByTestId('logout').click();
}

async function stubSession(context: BrowserContext, onDelete: () => void) {
  await context.route(/\/api\/v1\/session$/, async (route) => {
    if (route.request().method() === 'DELETE') {
      onDelete();
      return route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: '{"message":"ok"}',
      });
    }
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_USER),
    });
  });
}

async function openLoggedInPages(context: BrowserContext) {
  const pageA = await context.newPage();
  const pageB = await context.newPage();
  await pageA.goto('/');
  await pageB.goto('/');
  await expect(pageA.getByRole('button', { name: 'メニュー' })).toBeVisible();
  await expect(pageB.getByRole('button', { name: 'メニュー' })).toBeVisible();
  return { pageA, pageB };
}

test('片方のタブでログアウトするともう片方も未認証になり、APIは実行したタブだけが呼ぶ', async ({
  context,
}) => {
  let deleteCount = 0;
  await stubSession(context, () => {
    deleteCount += 1;
  });
  const { pageA, pageB } = await openLoggedInPages(context);

  await logoutViaUserMenu(pageA);

  await expect(loggedOutHomeIndicator(pageA)).toBeVisible();
  await expect(loggedOutHomeIndicator(pageB)).toBeVisible();
  await expect.poll(() => deleteCount).toBe(1);
  await pageA.waitForTimeout(500);
  expect(deleteCount).toBe(1);
});

test('別タブの同じ利用者なら残高の削除確認を保ち、別の利用者なら閉じて再取得する', async ({ page, context }) => {
  await mockSession(context);
  await mockCsvKindStats(page, { counts: () => ({ assetbalance: ASSET_BALANCES.length }) });
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, route =>
    route.fulfill(json(paginated(ASSET_BALANCES))));
  await page.goto('/csv');
  await openCsvDelete(page, 'assetbalance');
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('button', { name: /件を削除/ })).toBeEnabled();
  const other = await context.newPage();
  await other.goto('/settings');
  await expect(other.getByText(MOCK_USER.email)).toBeVisible();
  await expect(dialog).toBeVisible();

  await mockSession(context, OTHER_USER);
  await other.reload();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole('button', { name: /別の利用者/ })).toBeVisible();
});

test('ログイン通知前の残高削除は画面の利用者を送り、不一致なら再送せずセッションを取り直す', async ({ page }) => {
  await mockSession(page);
  await mockCsvKindStats(page, { counts: () => ({ assetbalance: ASSET_BALANCES.length }) });
  const deletes: (string | undefined)[] = [];
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, route => {
    if (route.request().method() === 'DELETE') {
      deletes.push(route.request().headers()['x-expected-user-id']);
      return route.fulfill(json({}, 412));
    }
    return route.fulfill(json(paginated(ASSET_BALANCES)));
  });
  await page.goto('/csv');
  await openCsvDelete(page, 'assetbalance');
  await page.route(/\/api\/v1\/session$/, route => {
    expect(route.request().headers()['x-expected-user-id']).toBeUndefined();
    return route.fulfill(json(OTHER_USER));
  });
  await page.getByRole('dialog').getByRole('button', { name: /件を削除/ }).click();
  await expect.poll(() => deletes.length).toBe(1);
  expect(deletes).toEqual([MOCK_USER.id]);
  await expect(page.getByRole('button', { name: /別の利用者/ })).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(deletes).toHaveLength(1);
});

test('起動時の古い応答が別タブのログイン後に届いても利用者を戻さない', async ({ page, context }) => {
  await mockSession(context, OTHER_USER);
  // 別タブの起動を待つ間にプローブが時間切れにならないようにする
  await page.clock.install({ time: new Date('2026-10-01T00:00:00Z') });
  await page.clock.pauseAt(new Date('2026-10-01T00:01:00Z'));
  const { promise: gate, resolve: release } = Promise.withResolvers<void>();
  const session = /\/api\/v1\/session$/;
  await page.route(session, async route => {
    await gate;
    await route.fulfill(json(MOCK_USER));
  }, { times: 1 });
  const started = page.waitForRequest(session);
  await page.goto('/settings');
  await started;
  await expect(page.getByRole('main')).toBeAttached();
  const other = await context.newPage();
  await other.goto('/settings');
  const current = page.getByRole('button', { name: /別の利用者/ });
  await expect(current).toBeVisible();
  const response = page.waitForResponse(session);
  release();
  await (await response).finished();
  await current.click();
  await expect(page.getByTestId('logout')).toBeVisible();
});

test('storage 経由で別タブの利用者が変わったら書き出しの次の取得に進まない', async ({ page, context }) => {
  await context.addInitScript(() => {
    Object.defineProperty(window, 'BroadcastChannel', { value: undefined });
  });
  await mockSession(context);
  const { promise: gate, resolve: release } = Promise.withResolvers<void>();
  const stocks = /\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/;
  await page.route(stocks, async route => {
    await gate;
    await route.fulfill(json(paginated([])));
  });
  let funds = 0;
  await page.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, route => {
    funds += 1;
    return route.fulfill(json(paginated([])));
  });
  await page.goto('/settings');
  const request = page.waitForRequest(stocks);
  await page.getByTestId('export-transactions').click();
  expect((await request).headers()['x-expected-user-id']).toBe(MOCK_USER.id);
  await mockSession(context, OTHER_USER);
  const other = await context.newPage();
  await other.goto('/settings');
  await expect(page.getByRole('button', { name: /別の利用者/ })).toBeVisible();
  const response = page.waitForResponse(stocks);
  const download = page.waitForEvent('download', { timeout: 1500 }).catch(() => null);
  release();
  await (await response).finished();
  expect(await download).toBeNull();
  expect(funds).toBe(0);
  await expect(page.getByTestId('export-transactions')).toBeEnabled();
});

test('別タブでログアウトしたら開いていた削除確認を閉じる', async ({ context }) => {
  await stubSession(context, () => {});
  const { pageA, pageB } = await openLoggedInPages(context);
  await pageA.goto('/settings');
  await pageA.getByRole('button', { name: 'アカウントを削除' }).click();
  await expect(pageA.getByRole('dialog')).toBeVisible();
  await logoutViaUserMenu(pageB);
  await expect(pageA).toHaveURL(/\/login/);
  await expect(pageA.getByRole('dialog')).toHaveCount(0);
});

test('確認APIの応答を待つ間にログアウトしたら削除に進まない', async ({ context }) => {
  await stubSession(context, () => {});
  const { pageA, pageB } = await openLoggedInPages(context);
  const confirmation = /\/api\/v1\/account-deletion-confirmations$/;
  let release!: () => void;
  const held = new Promise<void>(resolve => (release = resolve));
  await pageA.route(confirmation, async route => {
    await held;
    await route.fulfill({ json: { message: 'ok' } });
  });
  let deletes = 0;
  await pageA.route(/\/api\/v1\/account$/, route => {
    deletes += 1;
    return route.fulfill({ status: 204 });
  });
  await pageA.goto('/settings');
  await pageA.getByRole('button', { name: 'アカウントを削除' }).click();
  const request = pageA.waitForRequest(confirmation);
  await pageA.getByRole('dialog').getByRole('button', { name: '削除する' }).click();
  await request;
  await logoutViaUserMenu(pageB);
  await expect(pageA).toHaveURL(/\/login/);
  const response = pageA.waitForResponse(confirmation);
  release();
  await (await response).finished();
  await expect(pageA.getByRole('dialog')).toHaveCount(0);
  expect(deletes).toBe(0);
});

test('片方のタブでアカウント削除するともう片方も未認証になる', async ({ context }) => {
  await stubSession(context, () => {});
  await context.route(/\/api\/v1\/account-deletion-confirmations$/, (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: '{"message":"ok"}' }),
  );
  await context.route(/\/api\/v1\/account$/, (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: '{"message":"ok"}' }),
  );
  const { pageA, pageB } = await openLoggedInPages(context);

  await pageA.goto('/settings');
  await pageA.getByRole('button', { name: 'アカウントを削除' }).click();
  await pageA
    .getByRole('dialog', { name: 'アカウント削除の確認' })
    .getByRole('button', { name: '削除する' })
    .click();

  // セッションを失ったタブは /login に誘導され、もう片方はホームの案内にログインの操作が出る
  await expect(pageA.getByRole('button', { name: 'Googleでログイン' })).toBeVisible();
  await expect(loggedOutHomeIndicator(pageB)).toBeVisible();
});

test('BroadcastChannelが無い環境ではstorageイベントでログアウトを共有する', async ({ context }) => {
  await context.addInitScript(() => {
    Object.defineProperty(window, 'BroadcastChannel', { value: undefined });
  });
  let deleteCount = 0;
  await stubSession(context, () => {
    deleteCount += 1;
  });
  const { pageA, pageB } = await openLoggedInPages(context);

  await logoutViaUserMenu(pageA);

  await expect(loggedOutHomeIndicator(pageA)).toBeVisible();
  await expect(loggedOutHomeIndicator(pageB)).toBeVisible();
  await expect.poll(() => deleteCount).toBe(1);
});

test('片方のタブで操作を続けるともう片方もログアウトせず、全タブが無操作になるとログアウトする', async ({
  context,
}) => {
  // page.clock はコンテキスト全体で共有されるので、両ページで1本の時計として扱う
  const pageA = await context.newPage();
  const pageB = await context.newPage();
  await pageA.clock.install();

  let deleteCount = 0;
  await stubSession(context, () => {
    deleteCount += 1;
  });

  await pageA.goto('/');
  await pageB.goto('/');
  await expect(pageA.getByRole('button', { name: 'メニュー' })).toBeVisible();
  await expect(pageB.getByRole('button', { name: 'メニュー' })).toBeVisible();

  await pageA.clock.fastForward(29 * MINUTE);

  // B の操作が最終操作時刻として共有される
  const activityBefore = await pageA.evaluate(
    (key) => window.localStorage.getItem(key),
    ACTIVITY_KEY,
  );
  await pageB.mouse.move(200, 200);
  await expect
    .poll(() => pageA.evaluate((key) => window.localStorage.getItem(key), ACTIVITY_KEY))
    .not.toBe(activityBefore);

  // A のタイマーは共有で延びているので、30 分を過ぎても未認証にならない
  await pageA.clock.fastForward(2 * MINUTE);
  await expect(pageA.getByRole('button', { name: 'メニュー' })).toBeVisible();
  expect(deleteCount).toBe(0);

  // どのタブでも操作が止まって 30 分経つとログアウトし、両方が未認証になる
  await pageA.clock.fastForward(29 * MINUTE);
  await expect.poll(() => deleteCount).toBe(1);
  await expect(loggedOutHomeIndicator(pageB)).toBeVisible();
  await expect(loggedOutHomeIndicator(pageA)).toBeVisible();
});

test('未認証のタブの操作は最終操作時刻に記録されず、認証済みタブのログアウトを延ばさない', async ({
  context,
}) => {
  const pageA = await context.newPage();
  const pageB = await context.newPage();
  await pageA.clock.install();
  await mockSession(pageA);
  await pageB.route(/\/api\/v1\/session$/, (route) => route.fulfill({ status: 401, body: '{}' }));

  await pageA.goto('/');
  await pageB.goto('/');
  await expect(pageA.getByRole('button', { name: 'メニュー' })).toBeVisible();
  await expect(loggedOutHomeIndicator(pageB)).toBeVisible();

  await pageA.clock.fastForward(29 * MINUTE);
  const activityBefore = await pageA.evaluate(
    (key) => window.localStorage.getItem(key),
    ACTIVITY_KEY,
  );
  await pageB.mouse.move(200, 200);
  await pageA.waitForTimeout(500);
  expect(
    await pageA.evaluate((key) => window.localStorage.getItem(key), ACTIVITY_KEY),
  ).toBe(activityBefore);

  await pageA.clock.fastForward(2 * MINUTE);
  await expect(loggedOutHomeIndicator(pageA)).toBeVisible();
});
