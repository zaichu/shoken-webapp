import type { Locator, Page } from '@playwright/test';
import { expect, test, json, mockEmptyFundBalances, mockSession, paginated } from '../support/test';
import {
  assetBalances, dividendEstimates, domesticStockTransactions, securityPerformance, stock,
} from '../../scripts/ui-shots/data.mjs';

test.beforeEach(async ({ page }) => {
  await mockSession(page);
  await mockEmptyFundBalances(page);
  const assets = assetBalances();
  const trades = domesticStockTransactions();
  await page.route('**/asset-balances*', route =>
    route.fulfill(json(paginated(assets.rows, { summary: assets.summary }))));
  await page.route('**/dividend-per-share-estimates*', route => route.fulfill(json(dividendEstimates())));
  await page.route('**/domestic-stock-transactions*', route =>
    route.fulfill(json(paginated(trades.rows, { summary: trades.summary }))));
  await page.route('**/security-performance*', route => route.fulfill(json(securityPerformance())));
});

for (const path of ['receipts', 'assetbalance', 'performance']) {
  test(`${path} で並べ替えると先頭に戻り、同じ見出しで再度反転できる`, async ({ page }) => {
    await page.goto(`/${path}?tab=stock`);
    const main = page.getByRole('main');
    const header = page.locator('th[aria-sort]:visible');
    const button = header.getByRole('button');
    await expect(button).toBeVisible();
    const order = await header.getAttribute('aria-sort');
    await main.evaluate(el => el.scrollTop = 520);
    expect(await main.evaluate(el => el.scrollTop)).toBeGreaterThan(0);
    await button.click();
    await expect(header).toHaveAttribute('aria-sort', order === 'descending' ? 'ascending' : 'descending');
    await expect.poll(() => main.evaluate(el => el.scrollTop)).toBe(0);
    await expect(button).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(header).toHaveAttribute('aria-sort', order!);
    await expect(button).toBeFocused();
  });
}

test('取引明細で Shift+Tab で戻ったリンクが固定見出しに隠れない', async ({ page }) => {
  await page.goto('/receipts?tab=stock');
  const copy = page.getByRole('button', { name: /架空損害保険/ });
  await copy.focus();
  await copy.evaluate(el => {
    const header = document.querySelector('thead th')!;
    const main = document.querySelector('main')!;
    main.scrollTop += el.getBoundingClientRect().top - header.getBoundingClientRect().bottom - 12;
  });
  const row = page.getByRole('row').filter({ has: copy });
  await page.keyboard.press('Shift+Tab');
  await expect(row.getByRole('link')).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(row).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Shift+Tab');
  const link = page.locator('tbody a:focus-visible');
  await expect(link).toBeVisible();
  const visible = await link.evaluate(el => {
    const rect = el.getBoundingClientRect();
    return rect.top >= el.closest('table')!.querySelector('th')!.getBoundingClientRect().bottom
      && rect.bottom <= window.innerHeight;
  });
  expect(visible).toBe(true);
});

async function selectText(page: Page, amount: Locator) {
  await expect(amount).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  const text = await amount.innerText();
  const box = (await amount.boundingBox())!;
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + 1, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 1, y, { steps: 8 });
  await page.mouse.up();
  expect(await page.evaluate(() => window.getSelection()?.toString())).toBe(text);
}

for (const [path, column] of [['assetbalance', 7], ['performance', 9]] as const) {
  test(`${path} で金額を選択しても詳細は開かず、次にセルの余白を押すと開く`, async ({ page }) => {
    await page.goto(`/${path}?tab=stock`);
    const row = page.getByTestId('asset-table-row').first();
    const cell = row.locator('td').nth(column);
    const amount = cell.getByRole('button', { name: /円をコピー$/ });
    await selectText(page, amount);
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await cell.click({ position: { x: 2, y: 2 } });
    await expect(page.getByRole('dialog')).toBeVisible();
  });
}

test('銘柄検索で株価を選択しても候補にとどまり、Enter で開く', async ({ page }) => {
  const items = [stock('9901'), stock('9902')];
  await page.route('**/stocks/search*', route => route.fulfill(json({ items, total: 2, truncated: false })));
  await page.goto('/search');
  await page.getByRole('searchbox').fill('架空');
  const row = page.locator('tr[data-testid="stock-candidate-row"]').first();
  await expect(row).toContainText(items[0].code);
  await selectText(page, row.locator('td').nth(3).locator('span'));
  await expect(row).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/search?code=9901&query=' + encodeURIComponent('架空'));
});
