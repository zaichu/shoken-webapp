import { expect, json, mockSession, test } from '../support/test';

const report = {
  current_year_taxable_realized_pnl: 10000,
  current_year_taxable_dividends: 0,
  first_trade_date: '2020-12-01',
  first_dividend_date: null,
  securities: [
    {
      kind: 'domestic_stock', security_name: '架空工業', security_code: '9901',
      net_dividends: 200, gross_sales: 21000, realized_pnl: 1200, sale_taxes: 200, holdings: [],
    },
    {
      kind: 'domestic_stock', security_name: '架空商事', security_code: '9902',
      net_dividends: 500, gross_sales: null, realized_pnl: 0, sale_taxes: 0,
      holdings: [
        { account: '特定', shares: 100, market_value: 20000, purchase_amount: 21000, price_as_of: '2026-06-09' },
        { account: 'NISA', shares: 100, market_value: 30000, purchase_amount: 32000, price_as_of: '2026-06-08' },
      ],
    },
    {
      kind: 'mutual_fund', security_name: '架空投信', security_code: null,
      net_dividends: 0, gross_sales: null, realized_pnl: 0, sale_taxes: 0,
      holdings: [{ account: '特定', shares: 10000, market_value: null, purchase_amount: 1_234_567_890, price_as_of: null }],
    },
  ],
};

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-06-10T03:00:00Z'));
  await mockSession(page);
  await page.route('**/api/v1/security-performance', (route) => route.fulfill(json(report)));
  await page.goto('/performance');
});

for (const width of [1024, 1280, 390]) {
  test(`検索・並べ替え・売却の選択で集計項目や列が動かない（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    const query = page.getByRole('searchbox');
    const geometry = async (id: string) => {
      const items = page.getByTestId(id).locator('.summary-item:visible');
      await items.first().waitFor();
      return items.evaluateAll((nodes) => nodes.map((node) => {
        const { x, y, width, height } = node.getBoundingClientRect();
        const { fontSize } = getComputedStyle(node.querySelector('dd')!);
        return { x, y, width, height, fontSize };
      }));
    };

    await page.getByTestId('performance-rows').waitFor();
    await page.evaluate(() => document.fonts.ready);
    const headers = page.getByTestId('performance-rows').getByRole('columnheader');
    const columns = () => headers.evaluateAll((nodes) => nodes.map((node) => {
      const { x, width } = node.getBoundingClientRect();
      return { x, width };
    }));
    const beforeSearch = await geometry('performance-summary');
    const beforeColumns = await columns();
    if (width >= 1024) {
      await headers.getByRole('button', { name: '株価の日付' }).click();
      expect(await columns()).toEqual(beforeColumns);
      const [purchase, sales, dividends, market, total] = beforeSearch;
      for (const amount of [purchase, sales, market, total]) {
        expect(amount.width).toBeGreaterThan(dividends.width);
      }
    }
    await query.fill('9901');
    await expect(page.getByTestId('performance-summary')).toContainText('1,200');
    expect(await geometry('performance-summary')).toEqual(beforeSearch);
    expect(await columns()).toEqual(beforeColumns);
    await query.clear();

    await page.getByRole('tab', { name: /もし売ったら/ }).click();
    const beforeSale = await geometry('sale-summary');
    if (width >= 1024) {
      const [sales, pnl, tax, proceeds] = beforeSale;
      expect(sales.width).toBeGreaterThan(pnl.width);
      expect(proceeds.width).toBeGreaterThan(tax.width);
    }
    await page.getByRole('checkbox', { name: /NISA/ }).check();
    await expect(page.getByTestId('sale-summary')).toContainText('30,000');
    expect(await geometry('sale-summary')).toEqual(beforeSale);
    await page.getByRole('button', { name: /損の出ている/ }).click();
    await expect(page.getByTestId('sale-summary')).toContainText('20,203');
    expect(await geometry('sale-summary')).toEqual(beforeSale);
  });
}

test('銘柄別の並べ替えと絞り込み、保有株への移動', async ({ page }) => {
  const rows = page.getByRole('table').locator('tbody tr');
  await expect(rows.first()).toContainText('架空工業');
  await expect(page.getByTestId('performance-summary')).toContainText('6/8');
  await expect(rows.first()).toContainText('19,800');
  await expect(rows.first()).toContainText('20,800');
  await page.getByRole('button', { name: /トータル損益/ }).click();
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
  await expect(summary).toContainText('6/9');
  await expect(nisa).not.toBeChecked();
  await expect(summary).toContainText('20,203');
  await page.getByRole('columnheader', { name: /評価額/ }).getByRole('button').click();
  await expect(specific).toBeChecked();
  await expect(nisa).not.toBeChecked();
  await expect(summary).toContainText('20,203');
  await nisa.check();
  await expect(summary).toContainText('50,203');
  await expect(summary).toContainText('6/8');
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
