import type { Page } from '@playwright/test';
import { expect, test, json, mockSession } from '../support/test';

const TOTAL = 25;

const entries = Array.from({ length: TOTAL }, (_, index) => ({
  occurred_at: new Date(Date.UTC(2026, 9, 31, 0, 12) - index * 3_600_000).toISOString(),
  result: index % 3 === 0 ? 'failure' : 'success',
  country: 'JP',
  region: index % 2 === 0 ? 'Tokyo' : 'Osaka',
  browser: 'chrome',
  os: 'windows',
}));

const operationLogs = Array.from({ length: 25 }, (_, index) => ({
  occurred_at: new Date(Date.UTC(2026, 9, 31, 0, 12) - index * 86_400_000).toISOString(),
  operation: ['csv_delete', 'logout_all', 'device_revoke'][index % 3],
  target:
    index % 4 === 0
      ? ['dividends', 'domestic_stocks', 'mutualfunds', 'asset_balances', 'fund_balances'][
          Math.floor(index / 4) % 5
        ]
      : ['sessions', 'device'][index % 2],
  count: index * 127,
}));

async function mockHistory(page: Page) {
  await mockSession(page);
  await page.route(/\/api\/v1\/login-history(?:\?.*)?$/, (route) => {
    const params = new URL(route.request().url()).searchParams;
    const limit = Number(params.get('limit') ?? 10);
    const offset = Number(params.get('offset') ?? 0);
    return route.fulfill(json({ data: entries.slice(offset, offset + limit) }));
  });
  await page.route(/\/api\/v1\/devices$/, (route) => route.fulfill(json({ data: [] })));
  await page.route(/\/api\/v1\/operation-logs(?:\?.*)?$/, (route) => {
    const params = new URL(route.request().url()).searchParams;
    const limit = Number(params.get('limit') ?? 10);
    const offset = Number(params.get('offset') ?? 0);
    return route.fulfill(json({ data: operationLogs.slice(offset, offset + limit) }));
  });
  await page.route(/\/api\/v1\/notification-settings$/, (route) =>
    route.fulfill(json({ login_notify_enabled: false })),
  );
}

test('履歴は10件ずつ増え、残りが無くなると「もっと見る」が出ない', async ({ page }) => {
  await mockHistory(page);
  await page.goto('/settings#login-history');

  const table = page.locator('#login-history table');
  await expect(table.locator('tbody tr')).toHaveCount(10);
  const more = page.getByTestId('login-history-more');
  await expect(more).toBeVisible();

  await more.click();
  await expect(table.locator('tbody tr')).toHaveCount(20);
  await expect(more).toBeVisible();

  await more.click();
  await expect(table.locator('tbody tr')).toHaveCount(TOTAL);
  await expect(more).toHaveCount(0);
});

test('履歴の追加取得中に移動しても破棄した一覧を参照しない', async ({ page }) => {
  await mockHistory(page);
  await page.goto('/settings#login-history');
  const more = page.getByTestId('login-history-more');
  await expect(more).toBeVisible();
  const next = Promise.withResolvers<void>();
  const history = /\/api\/v1\/login-history\?/;
  await page.route(history, async (route) => {
    await next.promise;
    await route.fallback();
  });
  const sent = page.waitForRequest(history);
  await more.click();
  const request = await sent;
  await page.locator('a[href="/search"]:visible').first().click();
  await expect(page).toHaveURL('/search');
  next.resolve();
  await (await request.response())!.finished();
  await page.waitForLoadState('networkidle');
  expect(await page.pageErrors()).toEqual([]);
});

test('登録した端末はログイン履歴より上に並ぶ', async ({ page }) => {
  await mockHistory(page);
  await page.goto('/settings');
  await expect(page.locator('#devices')).toContainText('登録した端末はありません');
  await expect(page.locator('#login-history tbody tr')).toHaveCount(10);
  await expect(page.locator('#operation-log li')).toHaveCount(10);

  const order = await page.evaluate(() => {
    const sections = Array.from(document.querySelectorAll('#devices, #login-history, #operation-log')).map(
      (el) => el.id,
    );
    return sections;
  });
  expect(order).toEqual(['devices', 'login-history', 'operation-log']);
});

test('スマホで操作名が長くても記録の日時と削除の見出しが縦に折れない', async ({ page }) => {
  await mockHistory(page);
  const logout = { ...operationLogs[0], operation: 'logout_all', target: 'account', count: 3 };
  await page.route(/\/api\/v1\/operation-logs\?/, (route) =>
    route.fulfill(json({ data: [logout] })),
  );
  await page.setViewportSize({ width: 360, height: 844 });
  await page.goto('/settings');

  const datetime = page.locator('#operation-log li').getByText(/\d+:\d+/);
  const titles = page.locator('#danger').getByText(/を削除$/);
  await expect(datetime).toBeVisible();
  await expect(titles.first()).toBeVisible();
  for (const width of [360, 390]) {
    await page.setViewportSize({ width, height: 844 });
    for (const fields of [datetime, titles]) {
      const fits = await fields.evaluateAll((elements) =>
        elements.every((el) => {
          const range = document.createRange();
          range.selectNodeContents(el);
          const lines = new Set(Array.from(range.getClientRects(), (rect) => rect.top));
          return lines.size === 1 && el.scrollWidth <= el.clientWidth;
        }),
      );
      expect.soft(fits, `${width}px ${fields}`).toBe(true);
    }
  }
});

test('操作の記録は10件ずつ増え、残りが無くなると「もっと見る」が消える', async ({ page }) => {
  await mockHistory(page);
  await page.goto('/settings#operation-log');

  const section = page.locator('#operation-log');
  await expect(section.getByText('削除・ログアウトの記録')).toBeVisible();
  await expect(section.locator('li')).toHaveCount(10);
  const more = page.getByTestId('operation-log-more');
  await more.click();
  await expect(section.locator('li')).toHaveCount(20);
  await more.click();
  await expect(section.locator('li')).toHaveCount(25);
  await expect(more).toHaveCount(0);
});

test('操作記録の追加読み込みに成功したら直前のエラーを消す', async ({ page }) => {
  await mockSession(page);
  await page.route(/\/api\/v1\/login-history(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: entries.slice(0, 10) })),
  );
  await page.route(/\/api\/v1\/devices$/, (route) => route.fulfill(json({ data: [] })));
  await page.route(/\/api\/v1\/notification-settings$/, (route) =>
    route.fulfill(json({ login_notify_enabled: false })),
  );
  let failNextPage = true;
  await page.route(/\/api\/v1\/operation-logs(?:\?.*)?$/, async (route) => {
    const params = new URL(route.request().url()).searchParams;
    const offset = Number(params.get('offset') ?? 0);
    if (offset > 0 && failNextPage) {
      failNextPage = false;
      return route.fulfill({ status: 400, body: '{}' });
    }
    const limit = Number(params.get('limit') ?? 10);
    return route.fulfill(json({ data: operationLogs.slice(offset, offset + limit) }));
  });
  await page.goto('/settings#operation-log');

  const section = page.locator('#operation-log');
  await expect(section.locator('li')).toHaveCount(10);
  await page.getByTestId('operation-log-more').click();
  await expect(section.getByTestId('list-load-error')).toBeVisible();
  await section.getByTestId('list-load-error').getByRole('button').click();
  await expect(section.locator('li')).toHaveCount(20);
  await expect(section.getByTestId('list-load-error')).toHaveCount(0);
});
