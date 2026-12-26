import { expect, json, mockSession, test } from '../support/test';

const report = {
  current_year_taxable_realized_pnl: 10000,
  current_year_taxable_dividends: 0,
  first_trade_date: '2020-12-01',
  first_dividend_date: null,
  securities: [
    {
      kind: 'domestic_stock', security_name: '架空工業', security_code: '9901',
      net_dividends: 200, realized_pnl_after_tax: 1000, holdings: [],
    },
    {
      kind: 'domestic_stock', security_name: '架空商事', security_code: '9902',
      net_dividends: 500, realized_pnl_after_tax: 0,
      holdings: [
        { account: '特定', shares: 100, market_value: 20000, unrealized_pnl: -1000 },
        { account: 'NISA', shares: 100, market_value: 30000, unrealized_pnl: -2000 },
      ],
    },
    {
      kind: 'mutual_fund', security_name: '架空投信', security_code: null,
      net_dividends: 0, realized_pnl_after_tax: 0,
      holdings: [{ account: '特定', shares: 10000, market_value: null, unrealized_pnl: null }],
    },
  ],
};

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-06-10T03:00:00Z'));
  await mockSession(page);
  await page.route('**/api/v1/security-performance', (route) => route.fulfill(json(report)));
  await page.goto('/performance');
});

test('銘柄別の並べ替えと絞り込み、保有株への移動', async ({ page }) => {
  const rows = page.getByRole('table').locator('tbody tr');
  await expect(rows.first()).toContainText('架空工業');
  await page.getByRole('button', { name: /トータル/ }).click();
  await expect(rows.first()).toContainText('架空商事');
  await page.getByRole('button', { name: '売却済み' }).click();
  await expect(rows).toHaveCount(1);
  await expect(page.getByTestId('performance-summary')).toContainText('1,200');
  await page.getByRole('button', { name: '保有中' }).click();
  await page.getByPlaceholder(/銘柄名/).filter({ visible: true }).fill('9902');
  await expect(rows).toHaveCount(1);
  await expect(rows.getByRole('link')).toHaveAttribute('href', '/search?code=9902');
});

test('損失の一括選択と手動選択、解除', async ({ page }) => {
  await page.getByRole('tab', { name: 'もし売ったら' }).click();
  const summary = page.getByTestId('sale-summary').filter({ visible: true });
  const specific = page.getByRole('checkbox', { name: /架空商事 特定/ });
  const nisa = page.getByRole('checkbox', { name: /NISA/ });
  await expect(page.getByRole('checkbox', { name: /架空投信/ })).toBeDisabled();
  await page.getByRole('button', { name: /損の出ている/ }).click();
  await expect(specific).toBeChecked();
  await expect(nisa).not.toBeChecked();
  await expect(summary).toContainText('20,203');
  await nisa.check();
  await expect(summary).toContainText('50,203');
  await page.getByRole('button', { name: '選択を外す' }).click();
  await expect(specific).not.toBeChecked();
  await expect(nisa).not.toBeChecked();
  await expect(summary).not.toContainText('50,203');
});

test('売却試算の検索で隠れた保有も選択と合計に含める', async ({ page }) => {
  await page.getByRole('tab', { name: 'もし売ったら' }).click();
  const query = page.getByRole('searchbox');
  const summary = page.getByTestId('sale-summary').filter({ visible: true });
  const specific = page.getByRole('checkbox', { name: /架空商事 特定/ });
  const nisa = page.getByRole('checkbox', { name: /NISA/ });
  await nisa.check();
  await query.fill('投信');
  await expect(nisa).toBeHidden();
  await expect(summary).toContainText('30,000');
  await query.fill('9902');
  await expect(nisa).toBeChecked();

  await query.fill('投信');
  await page.getByRole('button', { name: /損の出ている/ }).click();
  await expect(summary).toContainText('20,203');
  await page.getByRole('button', { name: '選択を外す' }).click();
  await query.clear();
  await expect(specific).not.toBeChecked();
  await expect(nisa).not.toBeChecked();
  await expect(summary).not.toContainText('20,203');
});
