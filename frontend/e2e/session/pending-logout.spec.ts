import type { Page } from '@playwright/test';
import { expect, loggedOutHomeIndicator, test, MOCK_USER } from '../support/test';

const PENDING_KEY = 'pending_logout';
const SESSION_LOCK = 'shoken_session';

async function waitForSessionLockRequest(page: Page) {
  await expect.poll(() => page.evaluate(async name =>
    (await navigator.locks.query()).pending?.some(lock => lock.name === name), SESSION_LOCK,
  )).toBe(true);
}

async function logoutViaUserMenu(page: Page) {
  await page.getByRole('button', { name: 'メニュー' }).click();
  await page.getByTestId('logout').click();
}

async function pendingFlag(page: Page) {
  return page.evaluate((key) => window.localStorage.getItem(key), PENDING_KEY);
}

test('ログアウト失敗を保留し、間隔を伸ばして再送し、再読み込みではセッション確認より先にログアウトを再送する', async ({
  page,
}) => {
  let getCount = 0;
  let deleteCount = 0;
  let deleteFails = true;
  await page.route(/\/api\/v1\/session$/, async (route) => {
    if (route.request().method() === 'DELETE') {
      deleteCount += 1;
      if (deleteFails) {
        return route.abort('failed');
      }
      return route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: '{"message":"ok"}',
      });
    }
    getCount += 1;
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_USER),
    });
  });

  // 偽時計はナビゲーションを跨いで持続し、アプリの再送タイマー(setTimeout系)ごと止める。
  // 起動時のセッション確認が一時的に失敗しても再送で回復できるよう、起動確認が済むまでは実時計のままにする
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'メニュー' })).toBeVisible();
  expect(getCount).toBe(1);

  await page.clock.install();

  await logoutViaUserMenu(page);
  await expect(loggedOutHomeIndicator(page)).toBeVisible();
  await expect.poll(() => pendingFlag(page)).toBe('1');
  await expect.poll(() => deleteCount).toBe(1);

  for (const [index, delay] of [10_000, 30_000, 60_000].entries()) {
    await page.clock.fastForward(delay - 2_000);
    await page.clock.runFor(100);
    expect(deleteCount).toBe(index + 1);
    await page.clock.fastForward(2_000);
    await expect.poll(() => deleteCount).toBe(index + 2);
  }

  // セッションAPIが有効を返し続けても、起動時は先にログアウトを再送して未認証のままにする
  deleteFails = false;
  const deletesBeforeReload = deleteCount;
  const getsBeforeReload = getCount;
  // 偽時計のまま再読み込みすると再送の再試行が発火せず失敗から回復できないため、実時計に戻す
  await page.clock.resume();
  await page.reload();
  await expect.poll(() => deleteCount).toBeGreaterThan(deletesBeforeReload);
  await expect(loggedOutHomeIndicator(page)).toBeVisible();
  await expect(page.getByRole('button', { name: 'メニュー' })).toBeHidden();
  await expect.poll(() => pendingFlag(page)).toBeNull();
  expect(getCount).toBe(getsBeforeReload);
});

test('再送待ちに別タブが保留を解除したら新しいセッションを削除しない', async ({ page, context }) => {
  let deleteCount = 0;
  await context.route(/\/api\/v1\/session$/, (route) => {
    if (route.request().method() === 'DELETE') {
      deleteCount += 1;
      return route.abort('failed');
    }
    return route.fulfill({ json: MOCK_USER });
  });
  const other = await context.newPage();
  await other.goto('/');
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'メニュー' })).toBeVisible();
  await page.clock.install();
  await logoutViaUserMenu(page);
  await expect(loggedOutHomeIndicator(page)).toBeVisible();
  await expect.poll(() => deleteCount).toBe(1);
  await other.evaluate(key => localStorage.removeItem(key), PENDING_KEY);
  await expect.poll(() => pendingFlag(page)).toBeNull();
  await page.clock.fastForward(12_000);
  await page.clock.runFor(200);
  expect(deleteCount).toBe(1);
});

test('別タブのログアウト応答を待ってからログインし、保留解除後は再送しない', async ({ page, context }) => {
  const { promise: gate, resolve: release } = Promise.withResolvers<void>();
  let deletes = 0;
  await context.route(/\/api\/v1\/session$/, async route => {
    if (route.request().method() !== 'DELETE') return route.fulfill({ json: MOCK_USER });
    deletes += 1;
    if (deletes === 1) await gate;
    return route.fulfill({ json: {}, headers: { 'Set-Cookie': 'session=; Max-Age=0; Path=/' } });
  });
  const other = await context.newPage();
  await other.route(/\/api\/v1\/oauth\/google\/authorize/, route =>
    route.fulfill({ body: 'ok', headers: { 'Set-Cookie': 'session=new; Path=/' } }),
  );
  await page.goto('/');
  await other.goto('/');
  await expect(other.getByRole('button', { name: 'メニュー' })).toBeVisible();
  await logoutViaUserMenu(page);
  await expect.poll(() => deletes).toBe(1);
  await other.getByRole('button', { name: 'Googleでログイン' }).first().click();
  try {
    await waitForSessionLockRequest(page);
    expect(deletes).toBe(1);
  } finally {
    release();
  }
  await other.waitForURL(/\/api\/v1\/oauth\/google\/authorize/);
  expect(deletes).toBe(1);
  expect(await pendingFlag(page)).toBeNull();
  expect(await context.cookies()).toContainEqual(expect.objectContaining({ name: 'session', value: 'new' }));
});

test('セッションのロックを取得できなくても待ち時間の上限でログインに進む', async ({ page, context }) => {
  await page.route(/\/api\/v1\/session$/, route => route.fulfill({ status: 401, json: {} }));
  await page.route(/\/api\/v1\/oauth\/google\/authorize/, route => route.fulfill({ body: 'ok' }));
  await page.goto('/login');
  const login = page.getByRole('button', { name: 'Googleでログイン' }).first();
  await expect(login).toBeVisible();
  await page.clock.install();
  const other = await context.newPage();
  await other.goto('/login');
  await other.evaluate(name => new Promise<void>(resolve => {
    void navigator.locks.request(name, () => {
      resolve();
      return new Promise(() => {});
    });
  }), SESSION_LOCK);
  await login.click();
  await waitForSessionLockRequest(other);
  await page.clock.fastForward(32_000);
  await page.waitForURL(/\/api\/v1\/oauth\/google\/authorize/);
});

test('Web Locks がない環境でも保留中のログアウトを処理してログインできる', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'locks', { value: undefined });
  });
  let deletes = 0;
  await page.route(/\/api\/v1\/session$/, route => {
    if (route.request().method() !== 'DELETE') return route.fulfill({ json: MOCK_USER });
    deletes += 1;
    return route.fulfill({ status: 500, json: {} });
  });
  await page.route(/\/api\/v1\/oauth\/google\/authorize/, route => route.fulfill({ body: 'ok' }));
  await page.goto('/');
  await logoutViaUserMenu(page);
  await expect.poll(() => deletes).toBe(1);
  await page.getByRole('button', { name: 'Googleでログイン' }).first().click();
  await page.waitForURL(/\/api\/v1\/oauth\/google\/authorize/);
  expect(deletes).toBe(2);
  expect(await pendingFlag(page)).toBeNull();
});

test('ログアウトが401を返したらセッション消失とみなして保留にしない', async ({ page }) => {
  let deleteCount = 0;
  await page.route(/\/api\/v1\/session$/, async (route) => {
    if (route.request().method() === 'DELETE') {
      deleteCount += 1;
      return route.fulfill({ status: 401, body: '{}' });
    }
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_USER),
    });
  });

  await page.goto('/');
  await expect(page.getByRole('button', { name: 'メニュー' })).toBeVisible();

  await logoutViaUserMenu(page);
  await expect(loggedOutHomeIndicator(page)).toBeVisible();
  await expect.poll(() => pendingFlag(page)).toBeNull();
  expect(deleteCount).toBe(1);
});

test('保留中にログインすると一度だけ再送して記録を消し、戻ってきたセッションは消えない', async ({ page }) => {
  let getCount = 0;
  let deleteCount = 0;
  await page.route(/\/api\/v1\/session$/, async (route) => {
    if (route.request().method() === 'DELETE') {
      deleteCount += 1;
      return route.fulfill({ status: 400, body: '{}' });
    }
    getCount += 1;
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_USER),
    });
  });
  await page.route(/\/api\/v1\/oauth\/google\/authorize/, (route) =>
    route.fulfill({ status: 200, contentType: 'text/html', body: '<html></html>' }),
  );

  // 偽時計はナビゲーションを跨いで持続し、アプリの再送タイマー(setTimeout系)ごと止める。
  // 起動時のセッション確認が一時的に失敗しても再送で回復できるよう、起動確認が済むまでは実時計のままにする
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'メニュー' })).toBeVisible();

  await page.clock.install();

  await logoutViaUserMenu(page);
  await expect(loggedOutHomeIndicator(page)).toBeVisible();
  await expect.poll(() => pendingFlag(page)).toBe('1');
  await expect.poll(() => deleteCount).toBe(1);

  await Promise.all([
    page.waitForURL(/\/api\/v1\/oauth\/google\/authorize/),
    page.getByRole('button', { name: 'Googleでログイン' }).first().click(),
  ]);
  await expect.poll(() => deleteCount).toBe(2);
  await expect.poll(() => pendingFlag(page)).toBeNull();

  const getsBeforeReload = getCount;
  // 偽時計のまま遷移するとセッション確認の再試行が発火せず失敗から回復できないため、実時計に戻す
  await page.clock.resume();
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'メニュー' })).toBeVisible();
  expect(deleteCount).toBe(2);
  expect(getCount).toBe(getsBeforeReload + 1);
});

test('localStorageが使えなくてもログインとログアウトが動く', async ({ page }) => {
  let deletes = 0;
  await page.addInitScript(() => {
    Object.defineProperty(window, 'localStorage', {
      get() {
        throw new DOMException('denied', 'SecurityError');
      },
    });
  });
  await page.route(/\/api\/v1\/session$/, async (route) => {
    if (route.request().method() === 'DELETE') {
      deletes += 1;
      return route.fulfill({ status: 500, body: '{}' });
    }
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_USER),
    });
  });

  await page.goto('/');
  await expect(page.getByRole('button', { name: 'メニュー' })).toBeVisible();

  await logoutViaUserMenu(page);
  await expect(loggedOutHomeIndicator(page)).toBeVisible();
  await expect.poll(() => deletes).toBe(1);
});
