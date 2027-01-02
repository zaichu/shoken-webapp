import type { Page } from '@playwright/test';
import { expect, json, mockSession, paginated, test } from '../support/test';

async function openReceipts(page: Page, enter = true) {
  await page.clock.setFixedTime(new Date('2026-12-15T03:00:00Z'));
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
  await page.route(/\/api\/v1\/mutual-fund-transactions/, route => route.fulfill(json(paginated([]))));
  await page.route(/\/api\/v1\/dividends/, route => route.fulfill(json(paginated(
    [2022, 2025, 2026].map(year => ({
      id: String(year), settlement_date: `${year}-01-02`, product: '国内株式', account: '特定',
      security_code: '9902', security_name: '架空電機', shares: 100, unit_price: 3,
      dividends_before_tax: 300, taxes: 0, net_amount_received: 300, created_at: `${year}-01-02`,
    })),
  ))));
  await page.route(/\/api\/v1\/domestic-stock-transactions/, (route) =>
    route.fulfill(json(paginated(rows))),
  );
  await page.goto('/receipts?tab=stock');
  await expect(page.getByTestId('receipt-table-card')).toBeVisible();
  if (enter) await page.getByRole('button', { name: /年を振り返る/ }).click();
}

test('年計は同日の同一銘柄・口座をまとめた勝敗と実現損益を示し、月の選択では変わらない', async ({ page }) => {
  await openReceipts(page, false);
  const top = await page.locator('.page-skeleton-search:visible').evaluate(el => el.getBoundingClientRect().top);
  await page.getByRole('button', { name: /年を振り返る/ }).click();
  const annual = page.getByRole('group', { name: '年計' });
  await expect(annual).toContainText(/12件.*120,000.*1件.*−¥5,000.*115,000/);
  await expect(annual.getByRole('button', { name: /円をコピー/ })).toHaveCount(3);
  expect((await page.locator('.review-years').boundingBox())!.y).toBe(top);
  const side = (await page.locator('.stock-side').boundingBox())!;
  expect((await page.locator('.review-sales').boundingBox())!.y).toBe(side.y);
  expect((await page.locator('.year-chart').boundingBox())!.width).toBeCloseTo(side.width, 0);
  const values = await annual.textContent();
  await page.getByRole('button', { name: /^1月/ }).click();
  await expect(annual).toHaveText(values!);
  await page.getByRole('button', { name: '2025年', exact: true }).click();
  await expect(annual).toContainText(/12件.*120,000.*—.*120,000/);
});

test('明細と絞り込みを共有し、投信を経由しても一度で明細へ戻る', async ({ page }) => {
  await page.goto('/');
  await openReceipts(page);
  await page.getByRole('button', { name: /^12月/ }).click();
  const sales = page.getByTestId('review-sale');
  await expect(sales).toHaveCount(2);
  await expect(sales.first()).toContainText('9902');
  await expect(sales.last()).toContainText('5,000');
  const search = page.getByRole('tabpanel').getByRole('searchbox');
  await search.fill('架空電機');
  await expect(sales).toHaveCount(1);
  await page.getByRole('button', { name: '明細に戻る' }).click();
  await expect(search).toHaveValue('架空電機');
  await expect(page.getByTestId('receipt-table-card')).toBeVisible();
  await page.getByRole('button', { name: /年を振り返る/ }).click();
  await page.locator('#tab-mutualfund').click();
  await expect(page.getByRole('button', { name: /年を振り返る/ })).toHaveCount(0);
  await page.locator('#tab-domesticstock').click();
  await expect(sales).toHaveCount(1);
  await page.goBack();
  await expect(page.getByTestId('receipt-table-card')).toBeVisible();
  await expect(search).toHaveValue('架空電機');
  await page.goForward();
  await expect(sales.first()).toBeVisible();
});

test('売却の詳細は明細と同じで、閉じると選んだ月の売却一覧に戻る', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openReceipts(page);
  await page.getByRole('button', { name: /^12月/ }).click();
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
  await page.getByRole('button', { name: '明細に戻る' }).click();
  await page.getByTestId('receipt-row-button').filter({ hasText: '9902' }).click();
  await expect(fields).toHaveText(review);
  await expect(link).toHaveAttribute('href', href!);
});

test('月を選んでも一覧の位置を保ち、スマホでは戻ると月の一覧に戻る', async ({ page }) => {
  await openReceipts(page);
  const month = page.getByRole('button', { name: /^1月/ });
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

test('明細に戻ると期間・並べ替え・スクロール位置が戻り、選んだ年を配当と共有する', async ({ page }) => {
  await openReceipts(page, false);
  await page.getByRole('button', { name: /^期間 / }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: '年', exact: true }).click();
  await dialog.getByRole('combobox', { name: '年', exact: true }).selectOption('2025');
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
  await page.locator('#receipts-sort-domesticstock').click();
  const main = page.locator('#main-content');
  await main.evaluate(el => el.scrollTop = 90);
  const top = () => main.evaluate(el => el.scrollTop);
  await expect.poll(top).toBe(90);
  await page.getByRole('button', { name: /2025年を振り返る/ }).click();
  await expect(page.locator('.year-table tbody tr')).toHaveCount(2);
  const next = page.getByRole('button', { name: '2026年', exact: true });
  await next.press('Enter');
  await expect(next).toHaveAttribute('aria-current', 'true');
  await expect(page.getByTestId('annual-security')).toHaveCount(2);
  await page.getByRole('button', { name: '明細に戻る' }).click();
  await expect(page.getByRole('button', { name: /期間 2025年/ })).toBeVisible();
  await expect(page.locator('th[aria-sort]')).toHaveAttribute('aria-sort', 'ascending');
  await expect.poll(top).toBe(90);
  await page.getByRole('button', { name: /2026年を振り返る/ }).click();
  await page.getByRole('button', { name: '2025年', exact: true }).click();
  await page.goBack();
  await expect.poll(top).toBe(90);
  await page.getByRole('tab', { name: /配当/ }).click();
  await page.getByRole('button', { name: /2025年を振り返る/ }).click();
  await expect(page.locator('.review-head')).toContainText('2025年');
  await page.getByRole('button', { name: '2024年', exact: true }).click();
  await expect(page.getByTestId('empty-state').getByRole('link')).toHaveAttribute('href', '/csv');
  await expect(page.locator('.trade-review li')).toHaveCount(0);
  await page.getByRole('button', { name: '2025年', exact: true }).click();
  await expect(page.getByTestId('annual-security')).toBeVisible();
  await page.getByRole('button', { name: '明細に戻る' }).click();
  await page.getByRole('tab', { name: /国内株式/ }).click();
  await expect(page.getByRole('button', { name: /2025年を振り返る/ })).toBeVisible();
});

test('スマホでも期間の有無にかかわらず振り返りのグラフと表が検索の上に並び、条件を保つ', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await openReceipts(page, false);
  const sheet = page.getByTestId('receipts-search-sheet');
  const entry = page.getByTestId('receipts-search-sheet-entry');
  const top = () => page.getByTestId('list-total').evaluate(el => el.getBoundingClientRect().top);
  for (const filter of [false, true]) {
    if (filter) {
      await entry.click();
      const period = sheet.getByTestId('receipts-dialog-period');
      await period.getByRole('button', { name: '年', exact: true }).click();
      await period.getByRole('combobox', { name: '年', exact: true }).selectOption('2025');
      await sheet.getByTestId('receipts-dialog-sort-order').selectOption('oldest');
      await sheet.getByTestId('search-dialog-search').click();
      await expect(page.getByRole('button', { name: /期間 2025年/ })).toBeVisible();
    }
    const before = await top();
    await page.getByRole('button', { name: /年を振り返る/ }).click();
    const table = page.locator('.stock-side');
    await expect(table).toBeVisible();
    const band = (await page.locator('.review-years').boundingBox())!;
    const search = (await page.locator('.page-skeleton-search:visible').boundingBox())!;
    expect(band.y + band.height).toBeLessThanOrEqual(search.y);
    expect(search.y + search.height).toBeLessThanOrEqual((await table.boundingBox())!.y);
    await entry.click();
    await expect(sheet.getByTestId('receipts-dialog-period')).toHaveCount(0);
    await sheet.getByTestId('search-dialog-search').click();
    await page.getByRole('button', { name: '明細に戻る' }).click();
    await expect(page.getByTestId('receipt-table-card')).toBeVisible();
    await expect.poll(top).toBe(before);
  }
  await expect(page.getByRole('button', { name: /期間 2025年/ })).toBeVisible();
  await expect(page.getByTestId('receipt-card-group').first()).toContainText('2025年1月');
});

test('年をキーボードで選べ、税引前の大きい順に銘柄から年内の分割約定へ進める', async ({ page }) => {
  await openReceipts(page);
  const current = page.getByRole('button', { name: '2026年', exact: true });
  const previous = page.getByRole('button', { name: '2025年', exact: true });
  await expect(page.locator('.year-table tbody tr').first()).toContainText(/13件.*115,000.*28,000.*87,000/);
  await expect(page.locator('.year-chart .year-column').last()).toContainText('87,000');
  await page.getByRole('tab', { name: /国内株式/ }).focus();
  await page.keyboard.press('Tab');
  await expect(current).toBeFocused();
  for (let i = 0; i < 4; i++) await page.keyboard.press('Tab');
  await expect(previous).toBeFocused();
  await page.keyboard.press('Space');
  await expect(previous).toHaveAttribute('aria-current', 'true');
  const securities = page.getByTestId('annual-security');
  await expect(securities).toHaveCount(1);
  await current.press('Enter');
  await expect(current).toBeFocused();
  await expect(securities.first()).toContainText(/9901.*12件.*105,000/);
  await expect(securities.last()).toContainText(/9902.*1件.*10,000/);
  await securities.first().click();
  const sales = page.getByTestId('review-sale');
  await expect(sales).toHaveCount(12);
  await sales.filter({ hasText: '2約定' }).click();
  await expect(page.getByTestId('receipt-detail-dialog')).toContainText('5,000');
  await page.getByTestId('detail-dialog-close').click();
  await expect(sales).toHaveCount(12);
});
