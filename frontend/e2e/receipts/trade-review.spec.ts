import type { Page } from '@playwright/test';
import { expect, json, mockSession, paginated, test } from '../support/test';

async function openReceipts(page: Page) {
  const rows = Array.from({ length: 24 }, (_, i) => {
    const date = new Date(Date.UTC(2026, 11 - i, 1)).toISOString().slice(0, 10);
    return {
      id: String(i), trade_date: date, settlement_date: date, security_code: '9901',
      security_name: '架空次世代エネルギーソリューションズホールディングス',
      account: '特定', shares: 100, asked_price: 2000, purchase_price: 1900,
      proceeds: 200000, realized_profit_and_loss: 10000, taxes: 2000,
      realized_profit_and_loss_after_tax: 8000, created_at: date,
    };
  });
  rows.push({ ...rows[0], id: 'split', realized_profit_and_loss: -15000 });
  rows.push({ ...rows[0], id: 'other', security_code: '9902', security_name: '架空電機' });
  await mockSession(page);
  await page.route(/\/api\/v1\/(dividends|mutual-fund-transactions)/, (route) =>
    route.fulfill(json(paginated([]))),
  );
  await page.route(/\/api\/v1\/domestic-stock-transactions/, (route) =>
    route.fulfill(json(paginated(rows))),
  );
  await page.goto('/receipts?tab=stock');
  await expect(page.getByTestId('receipt-table-card')).toBeVisible();
  await page.getByRole('button', { name: '振り返り' }).click();
}

test('明細と絞り込みを共有し、タブを往復しても振り返りの履歴を増やさない', async ({ page }) => {
  await page.goto('/');
  await openReceipts(page);
  const sales = page.getByTestId('review-sale');
  await expect(sales).toHaveCount(2);
  await expect(sales.first()).toContainText('9902');
  await expect(sales.last()).toContainText('5,000');
  const search = page.getByRole('tabpanel').getByRole('searchbox');
  await search.fill('架空電機');
  await expect(sales).toHaveCount(1);
  await page.getByRole('button', { name: '明細', exact: true }).click();
  await expect(search).toHaveValue('架空電機');
  await expect(page.getByTestId('receipt-table-card')).toBeVisible();
  await page.getByRole('button', { name: '振り返り' }).click();
  await page.locator('#tab-mutualfund').click();
  await expect(page.getByRole('button', { name: '振り返り' })).toHaveCount(0);
  await page.locator('#tab-domesticstock').click();
  await expect(sales).toHaveCount(1);
  await page.goBack();
  await expect(page).toHaveURL('/');
  await page.goForward();
  await expect(sales.first()).toBeVisible();
});

test('売却の詳細は明細と同じで、閉じると選んだ月の売却一覧に戻る', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openReceipts(page);
  await page.getByRole('button', { name: /2026年\s*12月/ }).click();
  const sale = page.getByTestId('review-sale').filter({ hasText: '9902' });
  await sale.click();
  const dialog = page.getByRole('dialog');
  const link = dialog.getByRole('link');
  await expect(link).toHaveAttribute('href', /9902/);
  const href = await link.getAttribute('href');
  const fields = dialog.locator('dt, dd');
  const review = await fields.allTextContents();
  await dialog.getByTestId('detail-dialog-close').click();
  await expect(sale).toBeVisible();
  await dialog.getByTestId('detail-dialog-close').click();
  await page.getByRole('button', { name: '明細', exact: true }).click();
  await page.getByTestId('receipt-row-button').filter({ hasText: '9902' }).click();
  await expect(fields).toHaveText(review);
  await expect(link).toHaveAttribute('href', href!);
});

test('月を選んでも一覧の位置を保ち、スマホでは戻ると月の一覧に戻る', async ({ page }) => {
  await openReceipts(page);
  const month = page.getByRole('button', { name: /2025年\s*1月/ });
  await month.scrollIntoViewIfNeeded();
  const top = () => month.evaluate(el => el.getBoundingClientRect().top);
  const pc = await top();
  await month.click();
  await expect(page.getByTestId('review-sale')).toHaveCount(1);
  expect(await top()).toBeCloseTo(pc, 0);

  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByTestId('receipts-search-sheet-entry').click();
  await expect(page.getByTestId('receipts-search-sheet')).toBeVisible();
  await expect(page.getByTestId('receipts-dialog-sort-order')).toHaveCount(0);
  await page.getByTestId('search-dialog-close').click();
  await month.scrollIntoViewIfNeeded();
  const mobile = await top();
  await month.click();
  await expect(page.getByRole('dialog').getByTestId('review-sale')).toHaveCount(1);
  await page.goBack();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect.poll(top).toBeCloseTo(mobile, 0);
});
