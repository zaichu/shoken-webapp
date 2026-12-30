import { checkAmountCell, expectCopied } from '../support/amount-copy';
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

async function setupMocks(page: Page, stocks = STOCKS) {
  await mockSession(page);
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: stocks, total: stocks.length, page: 1, per_page: 1000 })),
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

for (const unit of ['sen', 'man']) {
  test(`表示単位が ${unit} でも評価額合計は円単位でコピーする`, async ({ page }) => {
    await page.addInitScript(value => localStorage.setItem('setting_amount_unit', value), unit);
    await setupMocks(page, STOCKS.map(stock => ({
      ...stock, shares: 1, current_price: stock.current_price + 0.49,
    })));
    await page.goto('/assetbalance?tab=stock');
    const total = page.getByTestId('list-total').getByRole('button', { name: /^評価額 / });
    await expect(total).toContainText(unit === 'sen' ? '千円' : '万円');
    await expectCopied(total, '5800');
  });
}

test('金額のダブルクリックで書き込むのは一度だけで、行の金額はTabで飛ばせる', async ({ page }) => {
  await openTab(page, 'stock', 'asset-holdings-table');
  const clipboard = await page.evaluateHandle(() => {
    const writes: string[] = [];
    navigator.clipboard.writeText = async value => { writes.push(value); };
    return writes;
  });
  const row = page.getByTestId('asset-table-row').filter({ hasText: '架空自動車' });
  const button = row.getByRole('button', { name: /^評価額 / });
  expect(await button.evaluate(el => el.tabIndex)).toBe(-1);
  await button.dblclick();
  expect(await clipboard.jsonValue()).toEqual(['260000']);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await row.press('Enter');
  const detail = page.getByRole('dialog').getByRole('button', { name: /^評価額 / });
  expect(await detail.evaluate(el => el.tabIndex)).toBe(0);
  await detail.press('Space');
  expect(await clipboard.jsonValue()).toEqual(['260000', '260000']);
});

test('PCの国内株式は評価額のコピー・文字選択・余白からの詳細を区別する', async ({ page }) => {
  await openTab(page, 'stock', 'asset-holdings-table');
  const row = page
    .getByTestId('asset-table-row')
    .filter({ hasText: '架空自動車' });
  await checkAmountCell(row.getByRole('cell').filter({ hasText: '260,000' }), '260000');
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
  await row.getByRole('cell').last().click({ position: { x: 2, y: 2 } });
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
  await row.getByRole('cell').last().click({ position: { x: 2, y: 2 } });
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

test('すべての詳細を開いた後に配当が届くと、その銘柄の詳細に反映する', async ({ page }) => {
  await setupMocks(page);
  const estimates = Promise.withResolvers<void>();
  await page.route('**/dividend-per-share-estimates*', async route => {
    await estimates.promise;
    await route.fallback();
  });
  await page.goto('/assetbalance');
  const row = page.getByTestId('asset-table-row').filter({ hasText: '架空自動車' });
  await row.getByRole('cell').last().click({ position: { x: 2, y: 2 } });
  const dialog = page.getByTestId('asset-merged-dialog');
  await expect(dialog).toBeVisible();
  estimates.resolve();
  await expect(dialog).toContainText('9,000');
  await expect(dialog.getByRole('heading')).toContainText('架空自動車');
});

for (const tab of ['all', 'fund']) {
  test(`投信の詳細から表のファンド名と同じページを開く（${tab}）`, async ({ page }) => {
    await setupMocks(page);
    await page.goto(`/assetbalance?tab=${tab}`);
    const name = '架空バランスファンドA号';
    const href = await page.getByRole('link', { name }).getAttribute('href');
    await page.setViewportSize({ width: 390, height: 844 });
    await page.getByTestId('asset-compact-row').filter({ hasText: name }).getByTestId('asset-row-button').click();
    await page.getByRole('dialog').getByRole('link').click();
    await expect(page).toHaveURL(href!);
    await page.goBack();
    await expect(page.getByTestId('asset-row-button').first()).toBeVisible();
  });
}

test('PCのすべての表は行を押すと詳細ダイアログが出る', async ({ page }) => {
  await openTab(page, 'all', 'asset-merged-table');
  const stockRow = page
    .getByTestId('asset-table-row')
    .filter({ hasText: '架空自動車' });
  await stockRow.getByRole('cell').last().click({ position: { x: 2, y: 2 } });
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
