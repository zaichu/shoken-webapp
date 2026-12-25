import { expect, loggedOutHomeIndicator, test } from '../support/test';

const ALICE = {
  id: '00000000-0000-0000-0000-0000000000a1',
  email: 'alice@example.com',
  name: 'アリス',
};

function fulfillSession(user: object | null) {
  return {
    status: user ? 200 : 401,
    contentType: 'application/json',
    body: user ? JSON.stringify(user) : '{}',
  };
}

test('Wasm の受信中はログイン状態を見せず、起動すると読み込み表示を外す', async ({ page }) => {
  const wasm = Promise.withResolvers<void>();
  await page.route(/\.wasm$/, async (route) => {
    await wasm.promise;
    await route.continue();
  });
  await page.route(/\/api\/v1\/session$/, (route) => route.fulfill(fulfillSession(ALICE)));

  await page.goto('/', { waitUntil: 'commit' });
  const startup = page.locator('#startup');
  await expect(startup.getByRole('status')).toBeVisible();
  await expect(page.getByText(ALICE.name)).toHaveCount(0);
  await expect(page.getByRole('button')).toHaveCount(0);
  await expect(page.getByRole('navigation')).toHaveCount(0);
  await expect(loggedOutHomeIndicator(page)).toHaveCount(0);

  wasm.resolve();
  await expect(page.getByText(ALICE.name)).toBeVisible();
  await expect(startup).toHaveCount(0);
});

test('プローブが出したセッション確認を Wasm 側は撃ち直さない', async ({
  page,
}) => {
  const session = /\/api\/v1\/session$/;
  let sessionCount = 0;
  await page.route(session, route => {
    sessionCount += 1;
    return route.fulfill(fulfillSession(ALICE));
  });
  const started = page.waitForRequest(session);
  await page.route(/\.wasm$/, async route => {
    await started;
    await route.continue();
  });

  await page.goto('/');
  await expect(page.getByText(ALICE.name)).toBeVisible();
  expect(sessionCount).toBe(1);
});

test('プローブが通信失敗したときだけ Wasm 側が撃ち直す', async ({ page }) => {
  let sessionCount = 0;
  await page.route(/\/api\/v1\/session$/, (route) => {
    sessionCount += 1;
    if (sessionCount === 1) {
      return route.abort('failed');
    }
    return route.fulfill(fulfillSession(ALICE));
  });

  await page.goto('/');
  await expect(page.getByText(ALICE.name)).toBeVisible();
  expect(sessionCount).toBe(2);
});

test('匿名セッション(401)なら紹介ページを出し、撃ち直さない', async ({
  page,
}) => {
  let sessionCount = 0;
  await page.route(/\/api\/v1\/session$/, (route) => {
    sessionCount += 1;
    return route.fulfill(fulfillSession(null));
  });
  await page.goto('/');
  await expect(loggedOutHomeIndicator(page)).toBeVisible();
  expect(sessionCount).toBe(1);
});

test('セッション確認の1回目が 5xx でも撃ち直して表示名が出る', async ({
  page,
}) => {
  let sessionCount = 0;
  await page.route(/\/api\/v1\/session$/, (route) => {
    sessionCount += 1;
    if (sessionCount === 1) {
      return route.fulfill({
        status: 500,
        contentType: 'application/json',
        body: '{}',
      });
    }
    return route.fulfill(fulfillSession(ALICE));
  });
  await page.goto('/');
  await expect(page.getByText(ALICE.name)).toBeVisible();
  // プローブ + 撃ち直し
  expect(sessionCount).toBe(2);
});

test('プローブが3秒で時間切れになっても再確認の期限直前まで応答を待つ', async ({ page }) => {
  await page.clock.install({ time: 0 });
  await page.clock.pauseAt(60_000);
  const session = /\/api\/v1\/session$/;
  const retry = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  let sessionCount = 0;
  await page.route(session, async route => {
    sessionCount += 1;
    if (sessionCount === 1) return;
    retry.resolve();
    await release.promise;
    await route.fulfill(fulfillSession(ALICE));
  });

  const started = page.waitForRequest(session);
  await page.goto('/');
  await started;
  await page.clock.fastForward(3_000);
  await retry.promise;
  await page.clock.fastForward(6_999);
  release.resolve();
  await expect(page.getByText(ALICE.name)).toBeVisible();
  expect(sessionCount).toBe(2);
});

test('無応答でも従来の合計時間内で未ログイン表示になる', async ({ page }) => {
  let sessionCount = 0;
  let firstSessionAt = -1;
  await page.route(/\/api\/v1\/session$/, async () => {
    sessionCount += 1;
    if (firstSessionAt < 0) firstSessionAt = Date.now();
    // 応答しないままぶら下げる
    await new Promise(() => {});
  });

  await page.goto('/');
  // プローブ 3s + 撃ち直し1回 7s で従来経路(約10.5s)を超えないことを固定
  await expect(loggedOutHomeIndicator(page)).toBeVisible({
    timeout: 20_000,
  });
  expect(firstSessionAt).toBeGreaterThan(0);
  expect(Date.now() - firstSessionAt).toBeLessThan(11_500);
  // プローブ + 撃ち直し1回
  expect(sessionCount).toBe(2);
});

test('セッション確認が遅いときは読み込み表示のまま待つ', async ({ page }) => {
  await page.clock.install({ time: 0 });
  await page.clock.pauseAt(60_000);
  const { promise: gate, resolve: release } = Promise.withResolvers<void>();
  let sessionCount = 0;
  await page.route(/\/api\/v1\/session$/, async (route) => {
    sessionCount += 1;
    await gate;
    return route.fulfill(fulfillSession(ALICE));
  });

  await page.goto('/');
  await expect(
    page.locator('#main-content').getByText('読み込み中…'),
  ).toBeVisible();
  await page.clock.fastForward(2_999);
  release();
  await expect(page.getByText(ALICE.name)).toBeVisible();
  expect(sessionCount).toBe(1);
});

test('ログアウト保留中はプローブを出さず DELETE が先に出る', async ({
  page,
}) => {
  await page.addInitScript(() =>
    window.localStorage.setItem('pending_logout', '1'),
  );
  const sessionMethods: string[] = [];
  await page.route(/\/api\/v1\/session$/, (route) => {
    sessionMethods.push(route.request().method());
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: '{"message":"ok"}',
    });
  });

  await page.goto('/');
  await expect(loggedOutHomeIndicator(page)).toBeVisible();
  await expect.poll(() => sessionMethods.length).toBe(1);
  expect(sessionMethods).toEqual(['DELETE']);
});
