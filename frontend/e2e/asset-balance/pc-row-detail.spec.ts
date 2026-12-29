import type { Locator, Page } from '@playwright/test';
import { expect, test, json, mockSession } from '../support/test';

const STOCKS = [
  {
    id: 'asset-balance-1',
    created_at: '2026-01-01T00:00:00Z',
    security_code: '9904',
    security_name: '架空自動車',
    account: '特定',
    shares: 100,
    average_purchase_price: 2500,
    total_purchase_amount: 250000,
    current_price: 2600,
    daily_change: 50,
    price_as_of: '2026-01-01',
  },
  {
    id: 'asset-balance-2',
    created_at: '2026-01-01T00:00:00Z',
    security_code: '9914',
    security_name: '架空エレクトロニクス',
    account: 'NISA',
    shares: 50,
    average_purchase_price: 3000,
    total_purchase_amount: 150000,
    current_price: 3200,
    daily_change: -20,
    price_as_of: '2026-01-01',
  },
];

const FUNDS = [
  {
    id: 'fund-1',
    created_at: '2026-01-01T00:00:00Z',
    fund_name: '架空バランスファンドA号',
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
    price_as_of: '2026-01-05',
    price_source: 'api',
    nav_is_latest: true,
    expected_nav_date: null,
  },
];

async function setupMocks(page: Page) {
  await mockSession(page);
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: STOCKS, total: STOCKS.length, page: 1, per_page: 1000 })),
  );
  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: FUNDS, total: FUNDS.length, page: 1, per_page: 1000 })),
  );
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(
      json({
        items: [
          {
            security_code: '9904',
            dividend_per_share: 90,
            status: 'ok',
            fetched_at: '2026-01-01T00:00:00Z',
            is_stale: false,
          },
        ],
      }),
    ),
  );
}

async function openTab(page: Page, tab: 'stock' | 'fund' | 'all', tableTestId: string) {
  await setupMocks(page);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/assetbalance');
  await page.getByTestId(`asset-kind-tab-${tab}`).click();
  await expect(page.getByTestId(tableTestId)).toBeVisible();
}

async function tabToRow(page: Page, row: Locator) {
  await page.evaluate(() => {
    if (document.activeElement instanceof HTMLElement) {
      document.activeElement.blur();
    }
  });
  for (let step = 0; step < 80; step += 1) {
    if (await row.evaluate((el) => el === document.activeElement)) {
      return;
    }
    await page.keyboard.press('Tab');
  }
  await expect(row, 'Tabだけで行に到達できる').toBeFocused();
}

for (const tab of ['all', 'fund', 'stock']) {
  test(`資産管理の詳細を開いたまま幅を往復できる（${tab}）`, async ({ page }) => {
    await setupMocks(page);
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(`/assetbalance?tab=${tab}`);
    const cards = page.getByTestId('asset-row-button');
    const rows = page.getByTestId('asset-table-row');
    await cards.first().click();
    const heading = page.getByRole('dialog').getByRole('heading');
    const name = await heading.innerText();
    await expect(rows).toHaveCount(0);
    await page.setViewportSize({ width: 1280, height: 800 });
    await expect(rows.first()).toBeVisible();
    await expect(cards).toHaveCount(0);
    await expect(heading).toHaveText(name);
    await page.setViewportSize({ width: 390, height: 844 });
    await expect(cards.first()).toBeVisible();
    await expect(heading).toHaveText(name);
    await page.keyboard.press('Escape');
    await expect(heading).toBeHidden();
    await page.emulateMedia({ media: 'print' });
    await expect(rows.first()).toBeVisible();
    await expect(cards).toHaveCount(0);
  });
}

test('PCの国内株式の表は行を押すとスマホと同じ詳細ダイアログが出る', async ({ page }) => {
  await openTab(page, 'stock', 'asset-holdings-table');
  const row = page
    .getByTestId('asset-table-row')
    .filter({ hasText: '架空自動車' });
  await row.click();
  const dialog = page.getByTestId('asset-holding-dialog');
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText('架空自動車');
  await dialog.getByTestId('detail-dialog-close').click();
  await expect(dialog).toBeHidden();
});

test('PCの国内株式の表はキーボードでも詳細が開く', async ({ page }) => {
  await openTab(page, 'stock', 'asset-holdings-table');
  const row = page
    .getByTestId('asset-table-row')
    .filter({ hasText: '架空自動車' });
  await tabToRow(page, row);
  await page.keyboard.press('Enter');
  const dialog = page.getByTestId('asset-holding-dialog');
  await expect(dialog).toBeVisible();
  await dialog.getByTestId('detail-dialog-close').click();
  await expect(dialog).toBeHidden();
  await expect(row, '閉じたら行にフォーカスが戻る').toBeFocused();
  await page.keyboard.press('Space');
  await expect(dialog).toBeVisible();
  await dialog.getByTestId('detail-dialog-close').click();
  await expect(dialog).toBeHidden();
});

test('PCの国内株式の表は銘柄名のリンクを押しても詳細は開かない', async ({ page }) => {
  await openTab(page, 'stock', 'asset-holdings-table');
  await expect(page.getByTestId('asset-holding-dialog')).toHaveCount(0);
  const row = page
    .getByTestId('asset-table-row')
    .filter({ hasText: '架空自動車' });
  await row.getByRole('link', { name: '架空自動車' }).click();
  await expect(page).toHaveURL(/\/search\?code=9904/);
  await expect(page.getByTestId('asset-holding-dialog')).toHaveCount(0);
  await expect(page.getByTestId('search-dialog-backdrop')).toHaveCount(0);
});

test('PCの国内株式の表は詳細の中の銘柄リンクで検索へ進んでもダイアログが残らない', async ({
  page,
}) => {
  await openTab(page, 'stock', 'asset-holdings-table');
  const row = page
    .getByTestId('asset-table-row')
    .filter({ hasText: '架空自動車' });
  await row.click();
  const dialog = page.getByTestId('asset-holding-dialog');
  await expect(dialog).toBeVisible();
  await dialog.getByRole('link', { name: /銘柄情報を見る/ }).click();
  await expect(page).toHaveURL(/\/search\?code=9904/);
  await expect(page.getByTestId('asset-holding-dialog')).toHaveCount(0);
  await expect(page.getByTestId('search-dialog-backdrop')).toHaveCount(0);
});

test('PCの投信の表は行を押すと詳細ダイアログが出る', async ({ page }) => {
  await openTab(page, 'fund', 'asset-fund-table');
  const row = page
    .getByTestId('asset-table-row')
    .filter({ hasText: '架空バランスファンドA号' });
  await row.click();
  const dialog = page.getByTestId('asset-fund-dialog');
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText('架空バランスファンドA号');
  await dialog.getByTestId('detail-dialog-close').click();
  await expect(dialog).toBeHidden();
});

test('PCの投信の表はキーボードでも詳細が開く', async ({ page }) => {
  await openTab(page, 'fund', 'asset-fund-table');
  const row = page
    .getByTestId('asset-table-row')
    .filter({ hasText: '架空バランスファンドA号' });
  await tabToRow(page, row);
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('asset-fund-dialog')).toBeVisible();
});

test('PCのすべての表は行を押すと詳細ダイアログが出る', async ({ page }) => {
  await openTab(page, 'all', 'asset-merged-table');
  const stockRow = page
    .getByTestId('asset-table-row')
    .filter({ hasText: '架空自動車' });
  await stockRow.click();
  const stockDialog = page.getByTestId('asset-merged-dialog');
  await expect(stockDialog).toBeVisible();
  await expect(stockDialog).toContainText('架空自動車');
  await stockDialog.getByTestId('detail-dialog-close').click();
  await expect(stockDialog).toBeHidden();

  const fundRow = page
    .getByTestId('asset-table-row')
    .filter({ hasText: '架空バランスファンドA号' });
  await tabToRow(page, fundRow);
  await page.keyboard.press('Enter');
  const fundDialog = page.getByTestId('asset-merged-dialog');
  await expect(fundDialog).toBeVisible();
  await expect(fundDialog).toContainText('架空バランスファンドA号');
});
