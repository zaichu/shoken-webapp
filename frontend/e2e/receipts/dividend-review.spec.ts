import { expectCopied } from '../support/amount-copy';
import type { Page } from '@playwright/test';
import { crossMidnight, rolloverTests } from '../support/rollover';
import { expect, json, MOCK_USER, mockSession, paginated, test } from '../support/test';

async function openDividends(page: Page, includeDecember = false) {
  await page.clock.setFixedTime(new Date('2026-10-15T03:00:00Z'));
  const rows = [
    ['2026-10-09', '9901', 'NISA', 800],
    ['2026-10-08', '9901', '特定', 500],
    ['2025-10-09', '9901', '特定', 100],
    ['2026-10-01', '9902', '特定', 600],
    ['2025-09-30', '9902', '特定', 400],
    ...(includeDecember ? [['2025-12-10', '9902', '特定', 300]] : []),
    ['2024-10-10', '9901', '特定', 50],
  ].map(([date, code, account, net], index) => ({
    id: String(index), settlement_date: date, product: '国内株式', account,
    security_code: code,
    security_name: date === '2025-10-09' ? '旧架空電機' : code === '9901' ? '架空電機' : '架空鉄道',
    unit_price: Number(net) / 100, shares: 100, dividends_before_tax: net, taxes: 0,
    net_amount_received: net, created_at: date,
  }));
  await mockSession(page);
  await page.route(/\/api\/v1\/dividends/, route => route.fulfill(json(paginated(rows))));
  await page.route(/\/api\/v1\/(domestic-stock-transactions|mutual-fund-transactions)/,
    route => route.fulfill(json(paginated([]))));
  await page.goto('/receipts?tab=dividend');
  return rows;
}

for (const width of [1280, 390]) {
  test(`年計は前年だけの月も含めた両年の配当と年別表と同じ前年比を示す (${width})`, async ({ page }) => {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 800 });
    await openDividends(page, true);
    await page.getByRole('button', { name: /年を振り返る/ }).click();
    const annual = page.getByRole('group', { name: '年計' });
    const selected = page.locator('.year-table tbody tr').filter({ has: page.locator('[aria-current]') });
    await expect(annual).toContainText(/800.*1,900.*\+137\.5%/);
    await expect(selected).toContainText('+137.5%');
    await expect(annual.getByRole('button', { name: /円をコピー/ })).toHaveCount(2);
    await expect(page.getByRole('button', { name: /^12月/ })).toContainText('−100.0%');
    await page.getByRole('button', { name: '2025年', exact: true }).click();
    await expect(annual).toContainText(/50.*800.*\+1500\.0%/);
    await expect(selected).toContainText('+1500.0%');
  });

  test(`銘柄情報から戻ると比較年と10月の金額を保ち、再読み込みでは今年に戻る (${width})`, async ({ page }) => {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 800 });
    await openDividends(page, true);
    await page.getByRole('button', { name: /年を振り返る/ }).click();
    const year = page.locator('.year-table button[aria-current]');
    await page.getByRole('button', { name: '2025年', exact: true }).click();
    const october = page.getByRole('button', { name: /^10月/ });
    if (width === 1280) await expect(october).not.toHaveAttribute('aria-current', 'true');
    await october.click();
    const security = page.getByTestId('review-security').filter({ hasText: '架空電機' });
    await expect(security).toContainText('100');
    const amounts = await october.textContent();
    await security.click();
    await page.getByRole('dialog').getByRole('link').click();
    await page.getByRole('link', { name: '取引明細に戻る' }).click();
    await expect(year).toContainText('2025');
    await expect(october).toHaveText(amounts!);
    if (width === 390) {
      await expect(page.getByRole('dialog')).toHaveCount(0);
      await october.click();
    } else {
      await expect(october).toHaveAttribute('aria-current', 'true');
    }
    await expect(security).toContainText('100');
    if (width === 390) {
      await page.goBack();
      await expect(page.getByRole('dialog')).toHaveCount(0);
    }
    await page.reload();
    await expect(year).toContainText('2026');
  });

  test(`詳細では両年の税引後が押した行と一致し、複数口座の入金をまとめる (${width})`, async ({ page }) => {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 800 });
    await openDividends(page);
    await page.getByRole('button', { name: /年を振り返る/ }).click();
    await page.getByRole('button', { name: /^10月/ }).click();
    const security = page.getByTestId('review-security').filter({ hasText: '架空電機' });
    await expect(security).toBeVisible();
    const amounts = await security.locator('.fitted-amount').allTextContents();
    await security.click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toHaveAccessibleName('架空電機');
    await expect(dialog).toContainText('NISA');
    await expect(dialog).toContainText('特定');
    const table = dialog.getByRole('table');
    await expect(table.getByRole('columnheader')).toHaveText([/2025/, /2026/]);
    const cells = (name: string) => table.getByRole('row', { name: new RegExp(name) }).getByRole('cell');
    await expect(cells('税引後')).toHaveText(amounts.slice(0, 2).map(amount => '+' + amount));
    await expect(cells('前年比')).toHaveText('+1200.0%');
    await expect(cells('入金日').last()).toContainText(/2026.10.08.*2026.10.09/);
    await expect(cells('数量')).toHaveText(['100', '200']);
    await expect(cells('1株配当').last()).toContainText(/¥5.*¥8/);

    const copies = table.getByRole('button', { name: /円をコピー$/ });
    await expect(copies).toHaveCount(9);
    await dialog.getByRole('button', { name: /架空電機/ }).focus();
    for (const amount of await copies.all()) {
      await page.keyboard.press('Tab');
      await expect(amount).toBeFocused();
    }
    await page.keyboard.press('Tab');
    await expect(dialog.getByRole('link')).toBeFocused();
    await expectCopied(cells('1株配当').last().getByRole('button').first(), '5');
    await expectCopied(cells('税引後').first().getByRole('button'), '100');
    await expectCopied(cells('税引後').last().getByRole('button'), '1300');
  });
}

test('メニューからの新しい訪問と利用者の切り替えでは比較年を引き継がない', async ({ page, context }) => {
  await openDividends(page);
  const review = page.getByRole('button', { name: /年を振り返る/ });
  const year = page.locator('.year-table button[aria-current]');
  await review.click();
  await page.getByRole('button', { name: '2025年', exact: true }).click();
  const nav = page.getByRole('navigation');
  await nav.getByRole('link', { name: 'ホーム' }).first().click();
  await nav.getByRole('link', { name: '取引明細' }).first().click();
  await review.click();
  await expect(year).toContainText('2026');

  await page.getByRole('button', { name: '2025年', exact: true }).click();
  const other = await context.newPage();
  const user = { ...MOCK_USER, id: '00000000-0000-0000-0000-000000000003', name: '別の利用者' };
  await mockSession(page, user);
  await mockSession(other, user);
  await other.goto('/settings');
  await expect(page.getByRole('button', { name: /別の利用者/ })).toBeVisible();
  await expect(year).toContainText('2026');
});

test('再取得で選択年だけ欠けても年を保って前年だけの月を開ける', async ({ page }) => {
  const rows = await openDividends(page);
  await page.getByRole('button', { name: /年を振り返る/ }).click();
  const year = page.locator('.year-table button[aria-current]');
  await page.getByRole('button', { name: '2025年', exact: true }).click();
  await page.getByRole('navigation').getByRole('link', { name: 'ホーム' }).first().click();
  await page.route(/\/api\/v1\/dividends/, route =>
    route.fulfill(json(paginated(rows.filter(row => !String(row.settlement_date).startsWith('2025'))))));
  await page.goBack();
  await expect(year).toContainText('2025');
  await expect(page.locator('.stock-side li')).toHaveCount(12);
  await expect(page.getByTestId('receipts-search-count')).toHaveText('0件');
  await expect(page.getByRole('button', { name: /^10月/ })).toBeEnabled();
  await page.getByRole('button', { name: /^10月/ }).click();
  await expect(page.getByTestId('review-security')).toContainText(/50.*−100\.0%/);
  await expect(page.getByRole('group', { name: '年計' })).toContainText('−100.0%');
  await expect(page.locator('.year-table tbody tr').filter({ hasText: '2025年' })).toContainText('−100.0%');
});

test('配当の比較年を変えても明細の期間を保持し、再読み込みで振り返りを開く', async ({ page }) => {
  await page.goto('/');
  await openDividends(page);
  await page.getByRole('button', { name: /^期間 / }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: '年', exact: true }).click();
  await dialog.getByRole('combobox', { name: '年', exact: true }).selectOption('2024');
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
  const review = page.getByRole('button', { name: /年を振り返る/ });
  await review.click();
  await expect(page.getByRole('button', { name: /期間/ })).toHaveCount(0);
  const first = page.getByTestId('annual-security').filter({ hasText: '9901' });
  await expect(first).toContainText('50');
  await page.getByRole('button', { name: '2025年', exact: true }).click();
  await expect(first).toContainText('100');
  await expect(page.getByTestId('receipts-search-count')).toHaveText('2件');
  await page.getByRole('tabpanel').getByRole('searchbox').fill('架空電機');
  await page.getByRole('button', { name: '条件をクリア' }).click();
  await page.getByRole('button', { name: '明細に戻る' }).click();
  await expect(page.getByRole('button', { name: /期間 2024年/ })).toBeVisible();
  await expect(page.getByRole('table')).not.toContainText('架空鉄道');
  await review.click();
  await page.reload();
  await expect(first).toContainText('1,300');
  await page.goBack();
  await expect(page.getByTestId('receipt-table-card')).toBeVisible();
});

test('月ずれの入金は詳細の金額に含めず、閉じると選択月へ戻れる', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openDividends(page);
  await page.getByRole('button', { name: /年を振り返る/ }).click();
  await page.getByTestId('receipts-search-sheet-entry').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('button', { name: '年月' })).toHaveCount(0);
  await page.getByTestId('search-dialog-close').click();
  const october = page.getByRole('button', { name: /^10月/ });
  await expect(october).toContainText('+1800.0%');
  await october.click();
  await expect(dialog).toContainText('+1800.0%');
  const securities = page.getByTestId('review-security');
  await expect(securities.filter({ hasText: '架空電機' })).toContainText('+1200.0%');
  const railway = securities.filter({ hasText: '架空鉄道' });
  await expect(railway).toContainText(/—.*600.*—/);
  await railway.click();
  const rows = dialog.getByRole('table').locator('tbody tr');
  await expect(rows.locator('td:first-of-type')).toHaveText(Array(6).fill('—'));
  await expect(rows.locator('td:first-of-type').getByRole('button')).toHaveCount(0);
  await expect(rows.last().getByRole('cell').last()).toContainText('600');
  await expect(dialog.getByRole('row', { name: /前年比/ })).toContainText('—');
  await page.goBack();
  await securities.filter({ hasText: '架空電機' }).click();
  const link = dialog.getByRole('link');
  await expect(link).toHaveAttribute('href', /9901/);
  await page.getByTestId('detail-dialog-close').click();
  await expect(securities).toHaveCount(2);
  await page.getByTestId('detail-dialog-close').click();
  await page.getByRole('button', { name: '明細に戻る' }).click();
  await page.getByTestId('receipt-row-button').filter({ hasText: '架空電機' }).filter({ hasText: '500' }).click();
  await expect(dialog.locator('dd').last()).toContainText('500');
  await expect(link).toHaveAttribute('href', /9901/);
});

rolloverTests(yearEnd => {
  test('日本時間の年や月が変わると翌年への移動や新しい月の入金が有効になる', async ({ page }) => {
    await mockSession(page);
    const dates = ['2025-12-10', '2026-02-10', '2027-01-20', '2027-02-01'];
    const rows = dates.map(date => ({
      id: date, settlement_date: date, product: '国内株式', account: '特定',
      security_code: '9901', security_name: '架空電機', unit_price: 1, shares: 100,
      dividends_before_tax: 100, taxes: 0, net_amount_received: 100, created_at: date,
    }));
    await page.route('**/api/v1/dividends*', route => route.fulfill(json(paginated(rows))));
    await page.goto('/receipts?tab=dividend');
    await page.getByRole('button', { name: /年を振り返る/ }).click();
    const picker = page.locator('.year-table button[aria-current]');
    await expect(picker).toContainText(yearEnd ? '2026' : '2027');
    const expectHistory = async (net: number, total: number) => {
      await expect(page.locator('.year-chart .year-value').last()).toContainText(String(net));
      const annual = page.locator('.year-table tbody tr').first().getByRole('button', { name: /税引後/ });
      const cumulative = page.locator('.year-table tfoot').getByRole('button', { name: /税引後/ });
      await expect(annual).toContainText(String(net));
      await expect(cumulative).toContainText(String(total));
    };
    await expectHistory(100, yearEnd ? 200 : 300);
    const february = page.getByRole('button', { name: /^2月/ });
    const security = page.getByTestId('annual-security').first();
    if (!yearEnd) {
      await expect(february).toBeEnabled();
      await expect(february).toContainText(/100.*—.*−100\.0%/);
    }
    const next = page.getByRole('button', { name: '2027年', exact: true });
    if (yearEnd) await expect(next).toHaveCount(0);
    else await expect(next).toHaveAttribute('aria-current', 'true');
    await crossMidnight(page);
    if (yearEnd) {
      await expect(next).toBeEnabled();
      await next.click();
    }
    await expect(picker).toContainText('2027');
    await expectHistory(yearEnd ? 100 : 200, yearEnd ? 300 : 400);
    await expect(page.locator('.review-head')).toContainText('2027');
    await expect(security).toBeVisible();
    if (!yearEnd) await expect(february).toContainText(/100.*100.*0\.0%/);
    await page.reload();
    await expect(picker).toContainText('2027');
  });
});

test('過去年を選んだまま年が変わっても新年を候補に加えて選択を保つ', async ({ page }) => {
  await openDividends(page);
  await page.getByRole('button', { name: /年を振り返る/ }).click();
  const picker = page.locator('.year-table button[aria-current]');
  await page.getByRole('button', { name: '2025年', exact: true }).click();
  await page.clock.setFixedTime(new Date('2027-01-01T00:00:00+09:00'));
  await expect(page.getByRole('button', { name: '2027年', exact: true })).toBeEnabled();
  await expect(picker).toContainText('2025');
  await expect(page.locator('.review-head')).toContainText('2025');
  await page.getByRole('button', { name: '2026年', exact: true }).click();
  await expect(picker).toContainText('2026');
  await page.getByRole('button', { name: '2027年', exact: true }).click();
  await expect(picker).toContainText('2027');
});

test('口座と銘柄を共有し、該当なしのときは今年の空表示から明細に戻れる', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openDividends(page);
  const search = page.getByTestId('receipts-search-input-inline');
  await search.fill('架空電機');
  await page.getByTestId('receipts-search-sheet-entry').click();
  const sheet = page.getByTestId('receipts-search-sheet');
  await sheet.getByTestId('receipts-dialog-account').click();
  await page.getByRole('dialog', { name: '口座を選ぶ' }).getByRole('button', { name: 'NISA' }).click();
  await page.keyboard.press('Escape');
  await sheet.getByTestId('search-dialog-search').click();
  const entry = page.getByRole('button', { name: /2026年を振り返る/ });
  await entry.click();
  await expect(page.getByTestId('receipts-search-count-mobile')).toHaveText('1件');
  await expect(page.getByRole('button', { name: /^10月/ })).toContainText('800');
  await page.getByRole('button', { name: '2025年', exact: true }).click();
  await page.goBack();
  await expect(search).toHaveValue('架空電機');
  await expect(page.getByTestId('receipt-card')).toHaveCount(1);
  await expect(page.getByRole('button', { name: /2025年を振り返る/ })).toBeVisible();
  await search.fill('該当なし');
  await entry.click();
  await expect(page.getByTestId('receipts-search-count-mobile')).toHaveText('0件');
  await expect(page.getByTestId('empty-state')).toBeVisible();
  await expect(page.locator('.trade-review li')).toHaveCount(0);
  await expect(page.locator('.year-table button[aria-current]')).toHaveText('2026年');
  await page.getByRole('button', { name: '明細に戻る' }).click();
  await expect(search).toHaveValue('該当なし');
});

test('改名前の年を選んでも投信の年別一覧・比較詳細・月別一覧に現名称が出る', async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-10-15T03:00:00Z'));
  await mockSession(page);
  const previous = '楽天・高配当株式・米国ファンド(四半期決算型)';
  const current = '楽天・シュワブ・高配当株式・米国ファンド(四半期決算型)(楽天・SCHD)';
  const rows = [current, previous].map((security_name, i) => ({
    id: String(i), settlement_date: `${2026 - i}-03-10`, product: '投資信託', account: '特定',
    security_code: '', security_name, unit_price: 100, shares: 10000, dividends_before_tax: 100,
    taxes: 20, net_amount_received: 80, created_at: `${2026 - i}-03-10T00:00:00Z`,
  }));
  await page.route(/\/api\/v1\/dividends/, route => route.fulfill(json(paginated(rows))));
  await page.route(/\/api\/v1\/(domestic-stock-transactions|mutual-fund-transactions)/,
    route => route.fulfill(json(paginated([]))));
  await page.goto('/receipts?tab=dividend');
  await page.getByRole('button', { name: /年を振り返る/ }).click();
  await page.getByRole('button', { name: '2025年', exact: true }).click();
  const annual = page.getByTestId('annual-security');
  await expect(annual).toContainText(current);
  await annual.click();
  await expect(page.getByRole('dialog')).toHaveAccessibleName(current);
  await page.getByTestId('detail-dialog-close').click();
  await page.getByRole('button', { name: /^3月/ }).click();
  await expect(page.getByTestId('review-security')).toContainText(current);
});

test('棒と年の行で切り替え、検索中も上段の金額を保ち、月から銘柄別に戻る', async ({ page }) => {
  await openDividends(page);
  await page.getByRole('button', { name: /年を振り返る/ }).click();
  const chart = page.locator('.year-chart');
  const selected = page.locator('.year-table button[aria-current]');
  const securities = page.getByTestId('annual-security');
  await expect(chart.locator('.year-column')).toHaveCount(5);
  await expect(page.locator('.review-month[aria-current]')).toHaveCount(0);
  await expect(securities.first()).toContainText(/9901.*100.*1,300.*1200\.0%.*68.4%/);
  await chart.locator('.year-column').filter({ hasText: '2025年' }).locator('.year-bar').click();
  await expect(selected).toHaveText('2025年');
  await expect(chart.locator('.year-column').last()).toContainText('2025年');
  await expect(securities.first()).toContainText(/9902.*400/);
  const row = page.getByRole('row').filter({ hasText: '2026年' });
  const top = (await row.boundingBox())!.y;
  await expectCopied(row.getByRole('button', { name: /2026年.*税引後.*1,900円をコピー/ }), '1900');
  await expectCopied(page.getByRole('button', { name: /累計.*税引後.*2,450円をコピー/ }), '2450');
  await expect(selected).toHaveText('2025年');
  const count = (await row.getByRole('cell').first().boundingBox())!;
  await page.mouse.click(count.x + count.width / 2, count.y + count.height / 2);
  await expect(selected).toHaveText('2026年');
  expect((await row.boundingBox())!.y).toBe(top);
  const band = page.locator('.review-years');
  const before = await band.textContent();
  await page.getByRole('tabpanel').getByRole('searchbox').fill('架空電機');
  await expect(securities).toHaveCount(1);
  await expect(securities).toContainText('100.0%');
  await expect(band).toHaveText(before!);
  const month = page.getByRole('button', { name: /^10月/ });
  await month.click();
  await expect(securities).toHaveCount(0);
  await expect(page.getByTestId('review-security')).toHaveCount(1);
  await month.click();
  await expect(securities).toHaveCount(1);
  await month.click();
  await selected.click();
  await securities.click();
  await expect(page.getByRole('dialog').getByRole('row', { name: /税引後/ })).toContainText(/100.*1,300/);
});
test('スマホは12月の後に銘柄別が続き、年の明細は月をまたいで両年を集計する', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 844 });
  await openDividends(page, true);
  await page.getByRole('button', { name: /年を振り返る/ }).click();
  const rows = page.getByTestId('annual-security');
  const december = (await page.getByRole('button', { name: /^12月/ }).boundingBox())!;
  expect((await rows.first().boundingBox())!.y).toBeGreaterThanOrEqual(december.y + december.height);
  await rows.filter({ hasText: '9902' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('row', { name: /税引後/ })).toContainText(/700.*600/);
  await expect(dialog.getByRole('row', { name: /前年比/ })).toContainText('−14.3%');
  await expect(dialog.getByRole('row', { name: /入金日/ })).toContainText(/09.30.*12.10.*10.01/);
  await page.goBack();
  await expect(dialog).toHaveCount(0);
  await expect(rows).toHaveCount(2);
});
