import { listTotal } from '../support/layout';
import { expect, json, mockSession, paginated, test } from '../support/test';

const date = '2026-10-20';
const created_at = date + 'T00:00:00Z';
const stock = {
  id: 'stock', created_at, security_code: '9901', security_name: '架空電機', account: '特定',
  shares: 1, average_purchase_price: 1200.125, total_purchase_amount: 1200.125,
  current_price: 1400.125, daily_change: 10, prev_close: 1390.125, price_as_of: date,
};
const fund = {
  id: 'fund', created_at, fund_name: '架空投信', account: '特定', dividends_course: '受取型',
  shares: 10000, average_purchase_price: 1234.56, total_purchase_amount: 1234.56,
  base_price: 1500.125, base_price_day_change: 10, base_price_month_change: null,
  market_value: 1500.125, profit_loss: 265.565, profit_loss_rate: 21.51, total_return: null,
  price_as_of: date, price_source: 'api', nav_is_latest: true, expected_nav_date: null,
};
const payment = {
  id: 'payment', created_at, security_code: stock.security_code, security_name: stock.security_name,
  product: '国内株式', account: stock.account, shares: 1, unit_price: 120.75,
  settlement_date: '2025-12-30', dividends_before_tax: 120.75, taxes: 20.25, net_amount_received: 100.5,
};

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-10-21T03:00:00Z'));
  await mockSession(page);
  await page.route('**/api/v1/asset-balances*', route => route.fulfill(json(paginated([stock]))));
  await page.route('**/api/v1/fund-balances*', route => route.fulfill(json(paginated([fund]))));
  await page.route('**/api/v1/dividend-per-share-estimates*', route => route.fulfill(json({
    items: [{ security_code: stock.security_code, dividend_per_share: 52.485, status: 'ok' }],
  })));
  await page.route('**/api/v1/dividends*', route => {
    const params = new URL(route.request().url()).searchParams;
    const empty = params.has('product') || params.get('year') === '2026';
    return route.fulfill(json(paginated(empty ? [] : [payment])));
  });
});

test('年をまたぐ入金はホームと明細で日付・税引前・税額・税引後が一致する', async ({ page }) => {
  await page.goto('/');
  const recent = page.getByTestId('home-dividend-button');
  await expect(recent).toContainText('2025/12/30');
  await expect(recent).toContainText('+¥100.50');
  await recent.click();
  const home = page.getByTestId('home-dividend-dialog');
  const values = ['2025/12/30', '+¥120.75', '−¥20.25', '+¥100.50'];
  for (const value of values) await expect(home).toContainText(value);
  await page.goto('/receipts?tab=dividend');
  const row = page.getByTestId('asset-table-row');
  for (const value of values) await expect(row).toContainText(value);
});

test('年を示す見出しのないスマホの絞り込み結果に入金年が残る', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto('/receipts?tab=dividend');
  const row = page.getByTestId('receipt-row-button');
  await expect(row).toContainText('12/30');
  await page.getByTestId('receipts-search-sheet-entry').click();
  await page.getByTestId('receipts-search-input-inline').fill('9901');
  await page.getByTestId('search-dialog-close').click();
  await expect(row).toContainText('2025/12/30');
});

test('予想配当と構成比がホーム・資産管理・構成比で一致する', async ({ page }) => {
  const annual = '¥52.49';
  const ratio = '48.3%';
  await page.goto('/');
  await expect(page.getByTestId('home-overview')).toContainText(annual);
  await expect(page.getByTestId('home-composition-card')).toContainText(ratio);
  await page.goto('/assetbalance/composition?group=product');
  await expect(page.getByTestId('comp-row').filter({ hasText: '国内株式' })).toContainText(ratio);
  await page.goto('/assetbalance/composition?basis=dividend');
  await expect(page.getByTestId('comp-row').filter({ hasText: stock.security_name })).toContainText(annual);
  await page.goto('/assetbalance?tab=stock');
  await expect(listTotal(page)).toContainText(annual);
  const row = page.getByTestId('asset-table-row');
  const values = [annual, '¥1,400.13', '¥1,200.13'];
  for (const value of values) await expect(row).toContainText(value);
  await row.press('Enter');
  for (const value of [...values, '2026/10/20']) await expect(page.getByRole('dialog')).toContainText(value);
});

test('取得単価の桁は月をまたいで列内でそろい、売却額はそのまま残る', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const rows = [1200.125, 1200.5, 1200].map((purchase_price, index) => {
    const trade_date = ['2026-10-20', '2026-09-01', '2026-08-01'][index];
    const profit = 1500 - purchase_price;
    return {
      id: 'sale-' + index, trade_date, settlement_date: trade_date, created_at,
      security_name: stock.security_name, security_code: stock.security_code, account: stock.account,
      shares: 1, purchase_price, asked_price: 1500, proceeds: 1500, taxes: 0,
      realized_profit_and_loss: profit, realized_profit_and_loss_after_tax: profit,
    };
  });
  await page.route('**/api/v1/domestic-stock-transactions*', route => route.fulfill(json(paginated(rows))));
  await page.goto('/receipts?tab=stock');
  const sales = page.getByTestId('asset-table-row');
  await expect(sales).toContainText(['¥1,200.13', '¥1,200.50', '¥1,200.00']);
  await expect(sales.first().getByRole('cell', { name: /売却額/ })).toContainText('¥1,500');
  await sales.first().press('Enter');
  await expect(page.getByRole('dialog')).toContainText('¥1,200.13');
});

test('投信の基準価額・取得総額・日付が保有詳細・ファンド・損益で一致する', async ({ page }) => {
  await page.route('**/api/v1/security-performance*', route => route.fulfill(json({
    current_year_taxable_realized_pnl: 0, current_year_taxable_dividends: 0, available_years: [2026],
    account_rows: [{
      security_name: fund.fund_name, security_code: null, kind: 'mutual_fund', account: fund.account,
      net_dividends: 0, return_of_capital: 0, gross_sales: null, realized_pnl: 0, sale_taxes: 0,
      holdings: [{
        account: fund.account, shares: fund.shares, unit_price: fund.base_price,
        market_value: fund.market_value, purchase_amount: fund.total_purchase_amount, price_as_of: date,
      }],
    }],
  })));
  const values = ['¥1,500.13', '¥1,234.56', '2026/10/20'];
  await page.goto('/assetbalance/funds/fund');
  for (const value of values) await expect(page.getByRole('main')).toContainText(value);
  for (const path of ['/assetbalance?tab=fund', '/performance?tab=fund']) {
    await page.goto(path);
    const row = page.getByTestId('asset-table-row');
    await expect(row).toContainText(values[0]);
    await row.press('Enter');
    const dialog = page.getByRole('dialog');
    for (const value of values) await expect(dialog).toContainText(value);
    await expect(dialog).not.toContainText('時点');
  }
});
