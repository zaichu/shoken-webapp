import type { Page } from '@playwright/test';
import { expect, test, json, mockSession, mockEmptyFundBalances } from '../support/test';

const THIS_YEAR = new Date().getFullYear();

const SYN_AUTO = {
  id: 'asset-balance-1',
  created_at: `${THIS_YEAR}-01-01T00:00:00Z`,
  security_code: '9904',
  security_name: '架空自動車',
  shares: 100,
  average_purchase_price: 2500,
  total_purchase_amount: 250000,
  current_price: 2600,
  daily_change: 50,
};

const SYN_ELECTRONICS = {
  id: 'asset-balance-2',
  created_at: `${THIS_YEAR}-01-01T00:00:00Z`,
  security_code: '9914',
  security_name: '架空エレクトロニクス',
  shares: 50,
  average_purchase_price: 3000,
  total_purchase_amount: 150000,
  current_price: 3200,
  daily_change: -20,
};

// 行の合計と一致しない値にし、絞り込み中に API の summary が誤用されると検出できるようにする
const API_SUMMARY = {
  total_purchase_amount: 123456789,
  total_market_value: 987654321,
  total_daily_change: 0,
  priced_purchase_amount: 123456789,
  priced_market_value: 987654321,
};

async function setupAssetBalanceMocks(page: Page) {
  await mockSession(page);
  await mockEmptyFundBalances(page);

  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) => {
    if (route.request().method() !== 'GET') {
      return route.abort();
    }
    return route.fulfill(
      json({
        data: [SYN_AUTO, SYN_ELECTRONICS],
        total: 2,
        page: 1,
        per_page: 1000,
        summary: API_SUMMARY,
      }),
    );
  });

  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })),
  );
}

test('絞り込み中はKPIが絞り込んだ行の集計になる', async ({ page }) => {
  await setupAssetBalanceMocks(page);

  await page.goto('/assetbalance?tab=stock');

  const kpi = page.getByTestId('portfolio-kpi-grid');

  // 取得済みの行から評価額合計・含み損益を計算する(API summary は使わない)
  await expect(kpi).toContainText('¥420,000');
  await expect(kpi).toContainText('+¥20,000');
  await expect(kpi).toContainText('+5.0%');
  await expect(kpi).not.toContainText('¥123,456,789');
  await expect(kpi).not.toContainText('¥987,654,321');

  await page.getByTestId('asset-search-input-pc').fill('エレクトロ');

  await expect(page.getByTestId('asset-search-count')).toContainText('1件 / 2件');
  await expect(kpi).toContainText('¥160,000');
  await expect(kpi).toContainText('+¥10,000');
  await expect(kpi).not.toContainText('¥420,000');

  await page.getByTestId('asset-search-clear').click();

  await expect(kpi).toContainText('¥420,000');
});

test('「すべて」タブの帯は株と投信の絞り込んだ行の集計になる', async ({ page }) => {
  await setupAssetBalanceMocks(page);
  const unpriced = {
    ...SYN_ELECTRONICS,
    id: 'asset-balance-3',
    security_code: '9924',
    security_name: '架空価格待ち',
    current_price: 0,
    daily_change: 0,
  };
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(
      json({
        data: [SYN_AUTO, SYN_ELECTRONICS, unpriced],
        total: 3,
        page: 1,
        per_page: 1000,
        summary: API_SUMMARY,
      }),
    ),
  );
  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(
      json({
        data: [
          {
            id: 'fund-1',
            created_at: `${THIS_YEAR}-01-01T00:00:00Z`,
            fund_name: '架空自動車ファンド',
            account: '特定',
            dividends_course: '受取型',
            shares: 10000,
            average_purchase_price: 10000,
            total_purchase_amount: 100000,
            base_price: 11000,
            base_price_day_change: 50,
            base_price_month_change: null,
            market_value: 110000,
            profit_loss: 10000,
            profit_loss_rate: 10.0,
            total_return: 10000,
            price_as_of: `${THIS_YEAR}-01-05`,
            price_source: 'api',
            nav_is_latest: true,
            expected_nav_date: null,
          },
        ],
        total: 1,
        page: 1,
        per_page: 1000,
      }),
    ),
  );

  await page.goto('/assetbalance');

  const band = page.getByTestId('asset-portfolio-summary');
  const search = page.getByTestId('asset-search-input-pc');
  await expect(band).toContainText('¥530,000');
  await expect(band).toContainText('+¥30,000');
  await expect(band).toContainText('¥650,000');
  await expect(band).toContainText('一部更新待ち');

  await search.fill('自動車');
  await expect(page.getByTestId('asset-search-count')).toContainText('2件 / 4件');
  await expect(band).toContainText('¥370,000');
  await expect(band).toContainText('+¥20,000');
  await expect(band).toContainText('¥350,000');
  await expect(band).not.toContainText('一部更新待ち');

  await search.fill('価格待ち');
  await expect(band).toContainText('¥150,000');
  await expect(band).not.toContainText('¥370,000');
  await expect(band).toContainText('一部更新待ち');

  await page.getByTestId('asset-search-clear').click();
  await expect(band).toContainText('¥530,000');
});

test('評価額のそばに取り込み日も時点も出さない', async ({
  page,
}) => {
  await mockSession(page);
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) => {
    if (route.request().method() !== 'GET') {
      return route.abort();
    }
    return route.fulfill(
      json({
        // 価格 1/10 に対して取込 1/1 でも、取り込み日は出さない
        data: [{ ...SYN_AUTO, price_as_of: `${THIS_YEAR}-01-10` }],
        total: 1,
        page: 1,
        per_page: 1000,
      }),
    );
  });
  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: [], total: 0, page: 1, per_page: 0 })),
  );
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })),
  );

  await page.goto('/assetbalance?tab=stock');
  await page.getByTestId('asset-kind-tab-stock').click();

  const band = page.getByTestId('asset-portfolio-summary');
  await expect(band).not.toContainText('時点');
  await expect(band).not.toContainText('取り込み');
  await expect(band).not.toContainText('（');
  await expect(page.locator('.page-frame-head')).not.toContainText('取り込み');
});

test('取込の状態によらず帯に取込の行を出さない', async ({ page }) => {
  await mockSession(page);
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) => {
    if (route.request().method() !== 'GET') {
      return route.abort();
    }
    return route.fulfill(
      json({
        // 価格と取込が同じ日のため、取込は古くない
        data: [
          {
            ...SYN_AUTO,
            price_as_of: `${THIS_YEAR}-01-10`,
          },
        ],
        total: 1,
        page: 1,
        per_page: 1000,
      }),
    );
  });
  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: [], total: 0, page: 1, per_page: 0 })),
  );
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })),
  );

  await page.goto('/assetbalance?tab=stock');
  await page.getByTestId('asset-kind-tab-stock').click();

  const band = page.getByTestId('asset-portfolio-summary');
  await expect(band).not.toContainText('時点');
  await expect(band).not.toContainText('取り込み');
  await expect(page.locator('.page-frame-head')).not.toContainText('取り込み');
});
