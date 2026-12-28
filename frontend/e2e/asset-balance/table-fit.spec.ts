import type { Page } from '@playwright/test';
import { expectAmountFits, expectTableFit } from '../support/layout';
import { expect, test, json, mockSession, paginated } from '../support/test';

// 長い名前と小数の値段の行。表が枠から横にはみ出さないことを確かめる
const STOCK_ROWS = [
  {
    id: 'asset-1',
    created_at: '2026-01-01T00:00:00Z',
    security_code: '9901',
    security_name: '架空ニフティ indexed-abate Cable-technology-Leading',
    account: '特定・一般',
    shares: 3500,
    average_purchase_price: 10987.65,
    total_purchase_amount: 38456775,
    current_price: 20123.45,
    daily_change: 235,
    price_as_of: '2026-10-20',
    prev_close: 19888.45,
  },
  {
    id: 'asset-2',
    created_at: '2026-01-01T00:00:00Z',
    security_code: '9902',
    security_name: '架空半導體 International-High-Dividend-Blue-Chip',
    account: 'NISA成長投資枠',
    shares: 300,
    average_purchase_price: 187.36,
    total_purchase_amount: 56208,
    current_price: 162,
    daily_change: -3,
    price_as_of: '2026-10-20',
    prev_close: 165,
  },
];

const FUND_ROWS = [
  {
    id: 'fund-1',
    created_at: '2026-01-01T00:00:00Z',
    fund_name: '架空全世界株式インデックスファンド 長期成長型',
    account: '特定・一般',
    dividends_course: '再投資型',
    shares: 1000000000,
    average_purchase_price: 9970.5,
    total_purchase_amount: 997050000,
    base_price: 10012.25,
    base_price_day_change: 5,
    base_price_month_change: 120,
    market_value: 1001225000,
    profit_loss: 4175000,
    profit_loss_rate: 0.42,
    total_return: 4175000,
    price_as_of: '2026-10-20',
    price_source: 'api',
    nav_is_latest: true,
    expected_nav_date: null,
  },
];

async function setupMocks(page: Page) {
  await mockSession(page);
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(
      json({
        data: STOCK_ROWS,
        total: STOCK_ROWS.length,
        page: 1,
        per_page: 1000,
      }),
    ),
  );
  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(
      json({
        data: FUND_ROWS,
        total: FUND_ROWS.length,
        page: 1,
        per_page: 1000,
        summary: {
          total_market_value: 1001225000,
          total_purchase_amount: 997050000,
          total_daily_change: 0,
          latest_nav_count: FUND_ROWS.length,
          has_missing_daily_change: false,
        },
      }),
    ),
  );
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })),
  );
}

for (const width of [1024, 1280, 1440, 1920]) {
  test(`資産管理の表は ${width}px で枠に収まる`, async ({ page }) => {
    await setupMocks(page);
    await page.setViewportSize({ width, height: 900 });
    await page.goto('/assetbalance');

    for (const testid of [
      'asset-kind-tab-stock',
      'asset-kind-tab-fund',
      'asset-kind-tab-all',
    ]) {
      await page.getByTestId(testid).click();
      await expect(page.getByRole('table')).toBeVisible();
      await expectTableFit(page);
    }
  });
}

for (const [kind, width, query] of [['stock', 1280, '9902'], ['fund', 1024, 'B号']] as const) {
  test(`${width}pxで${kind}を1件に絞っても列が動かず、0件なら表と合計が消える`, async ({ page }) => {
    await setupMocks(page);
    const rows = [...FUND_ROWS, {
      ...FUND_ROWS[0], id: 'fund-2', fund_name: '架空インデックスファンドB号',
      account: '一般', shares: 22000, base_price: 9610, market_value: 21142,
      total_purchase_amount: 20020, profit_loss: 1122, profit_loss_rate: 5.6,
    }];
    await page.route('**/api/v1/fund-balances*', route => route.fulfill(json(paginated(rows))));
    await page.setViewportSize({ width, height: 768 });
    await page.goto('/assetbalance?tab=' + kind);
    const table = page.getByRole('table');
    const positions = () => table.getByRole('columnheader').evaluateAll(
      headers => headers.map(header => header.getBoundingClientRect().left),
    );
    await expect(table.locator('tbody tr')).toHaveCount(2);
    await page.evaluate(() => document.fonts.ready);
    const before = await positions();
    await page.getByRole('searchbox').fill(query);
    await expect(table.locator('tbody tr')).toHaveCount(1);
    const after = await positions();
    expect(Math.max(...before.map((left, i) => Math.abs(left - after[i])))).toBeLessThan(1);
    await page.getByRole('searchbox').fill('該当なし');
    await expect(page.getByRole('columnheader')).toHaveCount(0);
    await expect(page.getByTestId('list-total')).toHaveCount(0);
  });
}

test('A4縦で国内株式の年間予想配当と取得額利回りが印字幅に収まる', async ({ page }) => {
  await setupMocks(page);
  await page.route('**/api/v1/dividend-per-share-estimates*', route => route.fulfill(json({
    items: [{ security_code: STOCK_ROWS[0].security_code, dividend_per_share: 40, status: 'ok' }],
  })));
  await page.goto('/assetbalance?tab=stock');
  const row = page.getByTestId('asset-holdings-table').locator('tbody tr').first();
  await expect(row.locator('td').last()).toContainText('%');
  await page.emulateMedia({ media: 'print' });
  await page.setViewportSize({ width: Math.floor((210 - 20) * 96 / 25.4), height: 1047 });
  await page.evaluate(() => document.fonts.ready);
  await expectAmountFits(row.locator('td:nth-last-child(2) .numerals'));
  await expectAmountFits(row.locator('td:last-child .numerals'));
  await expectTableFit(page);
});

test('1280px で取得額利回りの見出しと値が切れずに読める', async ({ page }) => {
  await setupMocks(page);
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(
      json({
        items: [
          {
            security_code: STOCK_ROWS[0].security_code,
            dividend_per_share: 22000,
            status: 'ok',
          },
        ],
      }),
    ),
  );
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/assetbalance');
  await page.getByTestId('asset-kind-tab-stock').click();

  const table = page.getByTestId('asset-holdings-table');
  await expect(table).toBeVisible();
  await expect(page.getByRole('columnheader', { name: /取得額利回り/ })).toBeVisible();
  await expectTableFit(page);
  // 配当の取得中に測ると読み込み表示の幅を測ってしまう
  await expect(table.locator('tbody tr').first().locator('td').last()).toContainText('%');

  const geometry = await page.evaluate(() => {
    const element = document.querySelector('[data-testid="asset-holdings-table"] table')!;
    const wrapper = element.parentElement!;
    const header = element.querySelector('thead th:last-child')!;
    const value = element.querySelector('tbody tr:first-child td:last-child')!;
    return {
      boundary: wrapper.getBoundingClientRect().right,
      headerRight: header.getBoundingClientRect().right,
      valueRight: value.getBoundingClientRect().right,
      headerClipped: header.scrollWidth > header.clientWidth + 1,
      valueClipped: value.scrollWidth > value.clientWidth + 1,
    };
  });
  expect(geometry.headerRight).toBeLessThanOrEqual(geometry.boundary + 1);
  expect(geometry.valueRight).toBeLessThanOrEqual(geometry.boundary + 1);
  expect(geometry.headerClipped).toBe(false);
  expect(geometry.valueClipped).toBe(false);
});

test('取得単価と1株配当の列は広い画面で現れる', async ({ page }) => {
  await setupMocks(page);
  await page.setViewportSize({ width: 1680, height: 900 });
  await page.goto('/assetbalance');
  await page.getByTestId('asset-kind-tab-stock').click();

  await expect(page.getByRole('columnheader', { name: '取得単価' })).toBeVisible();
  await expect(page.getByRole('columnheader', { name: '1株配当' })).toBeVisible();
  await expectTableFit(page);
});
