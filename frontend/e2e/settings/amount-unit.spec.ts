import { expectCopied } from '../support/amount-copy';
import { listTotal } from '../support/layout';
import { expect, json, mockEmptyFundBalances, mockSession, paginated, test } from '../support/test';

const yen = 12345;
const security = { security_code: '9901', security_name: '架空電機', account: '特定' };
const payment = {
  ...security, id: 'payment', product: '国内株式', shares: 1, unit_price: yen,
  settlement_date: '2026-03-10', created_at: '2026-03-10T00:00:00Z',
  dividends_before_tax: yen, taxes: 0, net_amount_received: yen,
};

for (const [unit, amount] of [['yen', '¥12,345'], ['sen', '12.3千円'], ['man', '1.2万円']]) {
  test(`集計は全画面で同じ単位、銘柄別とコピーは円 (${unit})`, async ({ page }) => {
    await page.clock.setFixedTime(new Date('2026-06-10T03:00:00Z'));
    await page.addInitScript(value => localStorage.setItem('setting_amount_unit', value), unit);
    await mockSession(page);
    await mockEmptyFundBalances(page);
    await page.route('**/api/v1/asset-balances*', route => route.fulfill(json(paginated([{
      ...security, id: 'stock', shares: 1, average_purchase_price: yen, total_purchase_amount: yen,
      current_price: 2 * yen, daily_change: yen, prev_close: yen, price_as_of: '2026-06-10',
      created_at: payment.created_at,
    }]))));
    await page.route('**/api/v1/dividend-per-share-estimates*', route => route.fulfill(json({ items: [] })));
    await page.route('**/api/v1/dividends*', route => {
      const params = new URL(route.request().url()).searchParams;
      const prior = { ...payment, id: 'previous', settlement_date: '2025-03-10' };
      const rows = params.has('year')
        ? [params.get('year') === '2025' ? prior : payment]
        : [payment, { ...prior, dividends_before_tax: 0, net_amount_received: 0 }];
      return route.fulfill(json(paginated(rows)));
    });
    await page.route('**/api/v1/domestic-stock-transactions*', route => route.fulfill(json(paginated([{
      ...security, id: 'sale', trade_date: payment.settlement_date, settlement_date: payment.settlement_date,
      created_at: payment.created_at, shares: 1, asked_price: 2 * yen, purchase_price: yen,
      proceeds: 2 * yen, realized_profit_and_loss: yen, taxes: 0, realized_profit_and_loss_after_tax: yen,
    }]))));
    await page.route('**/api/v1/mutual-fund-transactions*', route => route.fulfill(json(paginated([]))));
    await page.route('**/api/v1/security-performance*', route => route.fulfill(json({
      current_year_taxable_realized_pnl: 0, current_year_taxable_dividends: 0, available_years: [2026],
      account_rows: [{
        ...security, kind: 'domestic_stock', net_dividends: yen, return_of_capital: 0,
        gross_sales: null, realized_pnl: 0, sale_taxes: 0, holdings: [],
        period: { realized_pnl_after_tax: null, net_dividends: yen, return_of_capital: 0 },
      }],
    })));

    const signed = '+' + amount;
    await page.goto('/assetbalance?tab=stock');
    await expect(listTotal(page)).toContainText(signed);
    for (const tab of ['dividend', 'stock']) {
      await page.goto('/receipts?tab=' + tab);
      await expect(listTotal(page)).toContainText(signed);
      await page.getByRole('button', { name: /年を振り返る/ }).click();
      const annual = page.getByRole('group', { name: '年計' });
      const march = page.getByRole('button', { name: /^3月/ });
      const reviewAmount = tab === 'dividend' ? amount : signed;
      await expect(annual).toContainText(reviewAmount);
      await expect(march).toContainText(reviewAmount);
      if (tab === 'dividend') {
        await expect(annual).toContainText(/—$/);
        await expect(march).toContainText(/—$/);
      }
      await expect(page.locator('.year-table tbody tr').first()).toContainText(signed);
      await expect(page.getByTestId('annual-security')).toContainText('¥12,345');
      await march.click();
      await expect(page.getByTestId(tab === 'stock' ? 'review-sale' : 'review-security')).toContainText('¥12,345');
      await expectCopied(annual.getByRole('button', { name: /12,345円をコピー/ }).first(), String(yen));
    }

    await page.goto('/performance');
    const total = listTotal(page).getByRole('button', { name: /12,345円をコピー/ }).first();
    await expect(total).toContainText(signed);
    await expectCopied(total, String(yen));
    await page.getByRole('button', { name: /^期間 / }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('button', { name: 'すべて' }).click();
    await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
    await expect(listTotal(page)).toContainText('通算損益');
    await expect(total).toContainText(signed);
    await expectCopied(total, String(yen));

    await page.goto('/');
    const daily = page.getByTestId('home-overview').getByRole('button', { name: /^前日比 / });
    await expect(daily).toContainText(signed);
    await expectCopied(daily, String(yen));
    const chart = page.getByTestId('home-dividend-card');
    await expect(chart.locator('.home-cum-summary-current')).toContainText(amount);
    await expect(chart.locator('.home-cum-summary-previous')).toContainText(amount);
    const slider = chart.getByRole('slider');
    await expect(slider).toHaveAttribute('aria-valuetext', /累計/);
    const reading = await slider.getAttribute('aria-valuetext');
    expect(reading).toContain('/ 累計 ' + amount);
    expect(reading).toContain('前年累計 ' + amount);
    const march = chart.locator('tbody tr').nth(2);
    await expect(march.getByRole('cell')).toHaveText(['¥12,345', '¥12,345', amount, amount]);
    await slider.press('Home');
    await slider.press('ArrowRight');
    await slider.press('ArrowRight');
    await expect(chart.locator('.home-cum-tip')).toContainText('¥12,345');
  });
}
