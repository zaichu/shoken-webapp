import type { Page } from '@playwright/test';
import { crossMidnight, rolloverTests } from '../support/rollover';
import { expect, json, mockSession, paginated, test } from '../support/test';

async function openDividends(page: Page) {
  await page.clock.setFixedTime(new Date('2026-10-15T03:00:00Z'));
  const rows = [
    ['2026-10-09', '9901', 'NISA', 800],
    ['2026-10-08', '9901', '特定', 500],
    ['2025-10-09', '9901', '特定', 100],
    ['2026-10-01', '9902', '特定', 600],
    ['2025-09-30', '9902', '特定', 400],
    ['2024-10-10', '9901', '特定', 50],
  ].map(([date, code, account, net], index) => ({
    id: String(index), settlement_date: date, product: '国内株式', account,
    security_code: code, security_name: code === '9901' ? '架空電機' : '架空鉄道',
    unit_price: Number(net) / 100, shares: 100, dividends_before_tax: net, taxes: 0,
    net_amount_received: net, created_at: date,
  }));
  await mockSession(page);
  await page.route(/\/api\/v1\/dividends/, route => route.fulfill(json(paginated(rows))));
  await page.route(/\/api\/v1\/(domestic-stock-transactions|mutual-fund-transactions)/,
    route => route.fulfill(json(paginated([]))));
  await page.goto('/receipts?tab=dividend');
}

test('配当の比較年を変えても明細の期間を保持し、再読み込みで振り返りを開く', async ({ page }) => {
  await page.goto('/');
  await openDividends(page);
  await page.getByRole('button', { name: '＋ 期間' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: '年', exact: true }).click();
  await dialog.getByRole('combobox', { name: '年', exact: true }).selectOption('2024');
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
  const review = page.getByRole('button', { name: '振り返り' });
  await review.click();
  await expect(page.getByRole('button', { name: /期間/ })).toHaveCount(0);
  const first = page.getByTestId('review-security').first();
  await expect(first).toContainText('1,200');
  await page.getByRole('combobox', { name: '対象年' }).selectOption('2025');
  await expect(first).toContainText('50');
  await page.getByRole('tabpanel').getByRole('searchbox').fill('架空電機');
  await page.getByRole('button', { name: '条件をクリア' }).click();
  await page.getByRole('button', { name: '明細', exact: true }).click();
  await expect(page.getByRole('button', { name: /期間 2024年/ })).toBeVisible();
  await expect(page.getByRole('table')).not.toContainText('架空鉄道');
  await review.click();
  await page.reload();
  await expect(first).toContainText('1,200');
  await page.goBack();
  await expect(page).toHaveURL('/');
});

test('月ずれと複数口座の入金を選べて、明細と同じ詳細から選択月へ戻れる', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openDividends(page);
  await page.getByRole('button', { name: '振り返り' }).click();
  await page.getByTestId('receipts-search-sheet-entry').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('button', { name: '年月' })).toHaveCount(0);
  await page.getByTestId('search-dialog-close').click();
  const october = page.getByRole('button', { name: /^10月/ });
  await expect(october).toContainText('1,800');
  await october.click();
  await expect(dialog).toContainText('1,800');
  const securities = page.getByTestId('review-security');
  await expect(securities.filter({ hasText: '架空電機' })).toContainText('1,200');
  const railway = securities.filter({ hasText: '架空鉄道' });
  await expect(railway).toContainText('前年9月');
  await railway.click();
  await dialog.getByRole('button', { name: /2025.09.30/ }).click();
  const fields = dialog.locator('dt, dd');
  await expect(fields.filter({ hasText: '400' }).first()).toBeVisible();
  await page.goBack();
  await securities.filter({ hasText: '架空電機' }).click();
  await dialog.getByRole('button', { name: /2026.10.08/ }).click();
  await expect(fields.filter({ hasText: '500' }).first()).toBeVisible();
  const review = await fields.allTextContents();
  const link = dialog.getByRole('link');
  await expect(link).toHaveAttribute('href', /9901/);
  await page.getByTestId('detail-dialog-close').click();
  await expect(securities).toHaveCount(2);
  await page.getByTestId('detail-dialog-close').click();
  await page.getByRole('button', { name: '明細', exact: true }).click();
  await page.getByTestId('receipt-row-button').filter({ hasText: '架空電機' }).filter({ hasText: '500' }).click();
  await expect(fields).toHaveText(review);
  await expect(link).toHaveAttribute('href', /9901/);
});

rolloverTests(yearEnd => {
  test('対象年と入金月の案内が再表示前から新しい年月になる', async ({ page }) => {
    await mockSession(page);
    const dates = ['2025-12-10', '2026-02-10', ...(yearEnd ? [] : ['2027-01-20'])];
    const rows = dates.map(date => ({
      id: date, settlement_date: date, product: '国内株式', account: '特定',
      security_code: '9901', security_name: '架空電機', unit_price: 1, shares: 100,
      dividends_before_tax: 100, taxes: 0, net_amount_received: 100, created_at: date,
    }));
    await page.route('**/api/v1/dividends*', route => route.fulfill(json(paginated(rows))));
    await page.goto('/receipts?tab=dividend');
    await page.getByRole('button', { name: '振り返り' }).click();
    const picker = page.getByRole('combobox', { name: '対象年' });
    await expect(picker).toHaveValue(yearEnd ? '2026' : '2027');
    const february = page.getByRole('button', { name: /^2月/ });
    const security = page.getByTestId('review-security').first();
    if (!yearEnd) {
      await february.click();
      await expect(security).not.toContainText('今年1月');
    }
    await crossMidnight(page);
    const verify = async () => {
      await expect(picker).toHaveValue('2027');
      await expect(page.locator('.review-head')).toContainText('2027');
      if (!yearEnd) {
        await february.click();
        await expect(security).toContainText('今年1月');
      }
    };
    await verify();
    await page.reload();
    await verify();
  });
});

test('過去年を選んだまま年が変わっても、新年を候補に加えて選択を保つ', async ({ page }) => {
  await openDividends(page);
  await page.getByRole('button', { name: '振り返り' }).click();
  const picker = page.getByRole('combobox', { name: '対象年' });
  await picker.selectOption('2025');
  await page.clock.setFixedTime(new Date('2027-01-01T00:00:00+09:00'));
  await expect(picker.locator('option[value="2027"]')).toHaveCount(1);
  await expect(picker).toHaveValue('2025');
  await expect(page.locator('.review-head')).toContainText('2025');
});
