import type { Page } from '@playwright/test';
import { expect, test, json, paginated, mockSession } from '../support/test';
import { listTotal } from '../support/layout';
import { applyJuneWithoutYear } from '../support/period';

const DIVIDENDS = [
  {
    id: '00000000-0000-0000-0000-000000000001',
    settlement_date: '2024-03-01',
    product: '特定口座',
    account: 'SBI証券',
    security_code: '9904',
    security_name: '架空自動車',
    unit_price: 30.0,
    shares: 100,
    dividends_before_tax: 3000,
    taxes: 609,
    net_amount_received: 2391,
    created_at: '2024-03-01T00:00:00Z',
  },
  {
    id: '00000000-0000-0000-0000-000000000002',
    settlement_date: '2023-06-01',
    product: 'NISA口座',
    account: '楽天証券',
    security_code: '9910',
    security_name: '架空電信電話',
    unit_price: 120.0,
    shares: 200,
    dividends_before_tax: 20240,
    taxes: 0,
    net_amount_received: 20240,
    created_at: '2023-06-01T00:00:00Z',
  },
];

async function mockReceipts(page: Page, dividends = DIVIDENDS) {
  await mockSession(page);
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(dividends))),
  );
  await page.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([]))),
  );
  await page.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([]))),
  );
}

async function gotoReceipts(page: Page, width: number, height: number) {
  await page.setViewportSize({ width, height });
  await mockReceipts(page);
  await page.goto('/receipts');
  if (width >= 960) {
    await expect(page.getByRole('table')).toBeVisible();
    await expect(pcSearch(page)).toContainText('2件 / 2件');
  } else {
    await expect(page.getByTestId('receipt-card-list')).toBeVisible();
    await expect(page.getByTestId('receipts-search-sheet-entry')).toBeVisible();
  }
}

function pcSearch(page: Page) {
  return page.getByRole('search', { name: '取引明細の検索' });
}

test('PC: 条件の小窓はどのボタンでもその行のすぐ下に出る', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  for (const name of [/^期間 /, /^口座 /, /^商品 /]) {
    const trigger = pcSearch(page).getByRole('button', { name });
    await trigger.click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible();

    const button = await trigger.boundingBox();
    const panel = await dialog.boundingBox();
    expect(button).not.toBeNull();
    expect(panel).not.toBeNull();
    if (!button || !panel) {
      return;
    }
    // ボタンのすぐ下に出る
    expect(panel.y).toBeGreaterThanOrEqual(button.y + button.height - 1);
    expect(panel.y - (button.y + button.height)).toBeLessThan(40);
    // 横方向はボタンと重なる
    expect(panel.x).toBeLessThan(button.x + button.width);
    expect(panel.x + panel.width).toBeGreaterThan(button.x);
    // 画面の端からはみ出さない
    expect(panel.x).toBeGreaterThanOrEqual(-1);
    expect(panel.x + panel.width).toBeLessThanOrEqual(1280 + 1);

    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
  }

  // PC は後ろを暗くしない・後ろのスクロールを止めない
  await pcSearch(page).getByRole('button', { name: /^期間 / }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  const backdrop = await page
    .locator('.condition-backdrop')
    .evaluate((element) => getComputedStyle(element).backgroundColor);
  expect(backdrop === 'rgba(0, 0, 0, 0)' || backdrop === 'transparent').toBe(
    true,
  );
  const locked = await page.evaluate(() => {
    const scroller = document.querySelector('.app-scroll');
    return (
      getComputedStyle(document.body).overflow === 'hidden' ||
      (scroller !== null && getComputedStyle(scroller).overflow === 'hidden')
    );
  });
  expect(locked).toBe(false);
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
});

test('PC: 口座を選ぶと一覧・件数・集計が同じ対象に絞られる', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  await pcSearch(page).getByRole('button', { name: /^口座 / }).click();
  const dialog = page.getByRole('dialog', { name: '口座を選ぶ' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'SBI証券', exact: true }).click();

  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: '閉じる' }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole('button', { name: '口座 SBI証券' })).toBeVisible();
  await expect(pcSearch(page)).toContainText('1件 / 2件');

  const table = page.getByRole('table');
  await expect(table).toContainText('架空自動車');
  await expect(table).not.toContainText('架空電信電話');

  // 開き直すと選択中の選択肢が分かる(もう一度押すと外れる操作の対象)
  await pcSearch(page).getByRole('button', { name: /^口座 / }).click();
  const reopened = page.getByRole('dialog', { name: '口座を選ぶ' });
  await expect(
    reopened.getByRole('button', { name: 'SBI証券', exact: true }),
  ).toHaveAttribute('aria-pressed', 'true');
  await expect(
    reopened.getByRole('button', { name: '楽天証券', exact: true }),
  ).toHaveAttribute('aria-pressed', 'false');
  await page.keyboard.press('Escape');
});

test('PC: 口座を選びブラウザーの戻るで閉じても再読み込み後に明細の絞り込みと合計を保つ', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);
  await pcSearch(page).getByRole('button', { name: /^口座 / }).click();
  const dialog = page.getByRole('dialog', { name: '口座を選ぶ' });
  await dialog.getByRole('button', { name: 'SBI証券', exact: true }).click();
  await expect(listTotal(page)).toContainText('2,391');
  await page.goBack();
  await expect(dialog).toBeHidden();
  await page.reload();
  await expect(pcSearch(page)).toContainText('1件 / 2件');
  await expect(page.getByRole('table')).toContainText('架空自動車');
  await expect(listTotal(page)).toContainText('2,391');
});

test('PC: すべてで口座の条件を外す', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  await pcSearch(page).getByRole('button', { name: /^口座 / }).click();
  await page
    .getByRole('dialog', { name: '口座を選ぶ' })
    .getByRole('button', { name: 'SBI証券', exact: true })
    .click();
  await expect(pcSearch(page)).toContainText('1件 / 2件');

  await page.getByRole('dialog').getByRole('button', { name: 'すべて' }).click();
  await expect(pcSearch(page)).toContainText('2件 / 2件');
  await expect(page.getByRole('button', { name: '口座 SBI証券' })).toHaveCount(0);
});

test('再読み込みで検索・期間・口座・商品・日付順を保つ', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);
  const search = pcSearch(page);
  await page.locator('#receipts-sort-dividend').click();
  await search.getByRole('searchbox').fill('9904');
  const dialog = page.getByRole('dialog');
  await search.getByRole('button', { name: /^期間 / }).click();
  await dialog.getByRole('button', { name: '年', exact: true }).click();
  await dialog.getByRole('combobox', { name: '年', exact: true }).selectOption('2024');
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
  for (const [key, value] of [['口座', 'SBI証券'], ['商品', '特定口座']]) {
    await search.getByRole('button', { name: new RegExp('^' + key + ' ') }).click();
    await dialog.getByRole('button', { name: value, exact: true }).click();
    await page.keyboard.press('Escape');
  }
  await page.reload();
  await expect(search.getByRole('searchbox')).toHaveValue('9904');
  for (const value of ['2024', 'SBI証券', '特定口座']) await expect(search).toContainText(value);
  await expect(page.getByRole('columnheader').filter({ has: page.locator('#receipts-sort-dividend') }))
    .toHaveAttribute('aria-sort', 'ascending');
  await search.getByRole('button', { name: '条件をクリア' }).click();
  await page.reload();
  await expect(page.getByRole('table')).toContainText('架空電信電話');
  await expect(page.getByRole('table')).toContainText('架空自動車');
});

test('PC: 条件をクリアで全条件を外す', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  await pcSearch(page).getByRole('button', { name: /^口座 / }).click();
  await page
    .getByRole('dialog', { name: '口座を選ぶ' })
    .getByRole('button', { name: 'SBI証券', exact: true })
    .click();
  await page.keyboard.press('Escape');
  await pcSearch(page).getByRole('button', { name: /^商品 / }).click();
  await page
    .getByRole('dialog', { name: '商品を選ぶ' })
    .getByRole('button', { name: '特定口座', exact: true })
    .click();
  await expect(pcSearch(page)).toContainText('1件 / 2件');

  await pcSearch(page).getByRole('button', { name: '条件をクリア' }).click();
  await expect(pcSearch(page)).toContainText('2件 / 2件');
});

test('PC: 年の選択では別の年の金額に一致しない', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  await pcSearch(page).getByRole('button', { name: /^期間 / }).click();
  const dialog = page.getByRole('dialog', { name: '期間を選ぶ' });
  await dialog.getByRole('button', { name: '年', exact: true }).click();
  await dialog.getByRole('combobox', { name: '年', exact: true }).selectOption('2024');
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();

  await expect(dialog).toBeHidden();
  await expect(page.getByRole('button', { name: '期間 2024年' })).toBeVisible();
  await expect(pcSearch(page)).toContainText('1件 / 2件');
  await expect(page.getByRole('table')).toContainText('架空自動車');
  await expect(page.getByRole('table')).not.toContainText('架空電信電話');

  await pcSearch(page).getByPlaceholder('銘柄名・コード').fill('20240');
  await expect(pcSearch(page)).toContainText('0件 / 2件');
  await page.getByRole('button', { name: '期間 2024年' }).click();
  await dialog.getByRole('button', { name: 'すべて' }).click();
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
  await expect(page.getByRole('table')).toContainText('架空電信電話');
});

test('配当の対象とまとめ方が同じなら行を保ち、完全一致で月別と銘柄別を切り替える', async ({ page }) => {
  await mockReceipts(page, DIVIDENDS.map(row => ({
    ...row, security_code: '9904', security_name: '架空自動車',
  })));
  await page.goto('/receipts');
  const input = page.getByRole('searchbox');
  const groups = page.getByTestId('receipt-card-group');
  const subtotals = groups.locator('.list-group-summary');
  const table = page.getByRole('table');
  const details = table.getByTestId('list-total-details').filter({ visible: true });
  const headers = table.getByRole('row').filter({ has: page.locator('td.receipts-table-group') });
  await input.fill('架');
  await expect(headers).toContainText([/2024年3月.*2,391/, /2023年6月.*20,240/]);
  const row = await table.getByRole('row').filter({ hasText: '9904' }).first().elementHandle();
  const card = await page.getByTestId('receipt-card').first().elementHandle();
  await input.fill('架空');
  expect.soft(await row.evaluate(el => el.isConnected)).toBe(true);
  expect.soft(await card.evaluate(el => el.isConnected)).toBe(true);

  await input.fill('架空自動車');
  await expect(headers).toHaveCount(1);
  await expect(headers).toContainText(/架空自動車.*22,631/);
  await expect(details).toBeVisible();
  await expect(subtotals).toContainText('22,631');
  await expect(listTotal(page)).toContainText('22,631');
  await input.fill('架空');
  await expect(details).toHaveCount(0);
  await expect(headers).toContainText([/2024年3月.*2,391/, /2023年6月.*20,240/]);
  await expect(subtotals).toContainText(['2,391', '20,240']);
  await expect(listTotal(page)).toContainText('22,631');
});

test('PC: 同じ銘柄の配当利回りは表示対象の口座の取得額で計算する', async ({ page }) => {
  await mockReceipts(page);
  const dividends = ['特定', 'NISA'].map((account, i) => ({
    ...DIVIDENDS[0],
    id: DIVIDENDS[i].id,
    account,
    product: '国内株式',
    taxes: 0,
    net_amount_received: 3000,
  }));
  const balances = ['特定口座', 'NISA口座'].map((account, i) => ({
    id: `balance-${i}`,
    account,
    security_code: '9904',
    security_name: '架空自動車',
    shares: 100,
    average_purchase_price: i ? 1500 : 500,
    total_purchase_amount: i ? 150000 : 50000,
    current_price: 1500,
    daily_change: 0,
    created_at: '2024-03-01T00:00:00Z',
  }));
  let dividendSummary: string | null = null;
  let lookupSummary: boolean | undefined;
  await page.route(/\/api\/v1\/dividends\?/, (route) => {
    dividendSummary = new URL(route.request().url()).searchParams.get('include_summary');
    return route.fulfill(json(paginated(dividends)));
  });
  await page.route(/\/api\/v1\/asset-balances\?/, (route) => {
    const params = new URL(route.request().url()).searchParams;
    lookupSummary = params.has('include_summary');
    const limit = Number(params.get('per_page'));
    return route.fulfill(json(paginated(balances.slice(0, limit), { total: balances.length })));
  });
  await page.route(/\/api\/v1\/dividend-per-share-estimates/, (route) =>
    route.fulfill(json({ data: [] })),
  );
  await page.goto('/receipts');
  await pcSearch(page).getByPlaceholder('銘柄名・コード').fill('9904');
  const summary = page.getByTestId('list-total-details').filter({ visible: true });
  await expect(summary.getByText(/^3(?:\.0+)?%$/).first()).toBeAttached();
  expect(dividendSummary).toBe('true');
  expect(lookupSummary).toBe(false);
  await pcSearch(page).getByRole('button', { name: /^口座 / }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'NISA', exact: true }).click();
  await expect(summary.getByText(/^2(?:\.0+)?%$/).first()).toBeAttached();
  await expect(listTotal(page)).toContainText('3,000');
  const group = page.getByTestId('receipt-card-group');
  await expect(group.locator('.list-group-header')).toContainText(/架空自動車.*3,000/);
});

test('月だけ選ぶと最新の年が入り、その年月の明細に絞れる', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);
  await pcSearch(page).getByRole('button', { name: /^期間 / }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: '年月' }).click();
  await dialog.getByRole('combobox', { name: '月' }).selectOption('03');
  await expect(dialog.getByRole('combobox', { name: '年' })).toHaveValue('2024');
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
  await expect(page.getByRole('button', { name: /期間 2024年3月/ })).toBeVisible();
  await expect(page.getByRole('table')).toContainText(DIVIDENDS[0].security_name);
  await expect(page.getByRole('table')).not.toContainText(DIVIDENDS[1].security_name);
});

for (const width of [390, 1280]) {
  test(`年だけ外して適用すると最新年の同じ月で明細と集計を絞る（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await mockReceipts(page, [
      { ...DIVIDENDS[0], settlement_date: '2026-06-01' },
      { ...DIVIDENDS[1], settlement_date: '2025-06-01' },
    ]);
    await page.goto('/receipts');
    await applyJuneWithoutYear(page);
    const list = width === 390 ? page.getByTestId('receipt-card-list') : page.getByRole('table');
    await expect(list).toContainText(DIVIDENDS[0].security_name);
    await expect(list).not.toContainText(DIVIDENDS[1].security_name);
    await expect(listTotal(page)).toContainText('2,391');
  });
}

test('PC: 期間の小窓で「年月」を選んで絞り込める', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  await pcSearch(page).getByRole('button', { name: /^期間 / }).click();
  const dialog = page.getByRole('dialog', { name: '期間を選ぶ' });
  await dialog.getByRole('button', { name: '年月', exact: true }).click();
  await dialog.getByRole('combobox', { name: '年' }).selectOption('2023');
  await dialog.getByRole('combobox', { name: '月' }).selectOption('06');
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();

  await expect(page.getByRole('button', { name: '期間 2023年6月' })).toBeVisible();
  await expect(pcSearch(page)).toContainText('1件 / 2件');
  await expect(page.getByRole('table')).toContainText('架空電信電話');
  const group = page.getByTestId('receipt-card-group');
  await expect(group.locator('.list-group-header')).toContainText(/2023年6月.*20,240/);
  await expect(listTotal(page)).toContainText('20,240');
  const card = await page.getByTestId('receipt-card').elementHandle();
  await pcSearch(page).getByRole('button', { name: /^期間 / }).click();
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
  expect(await card.evaluate(el => el.isConnected)).toBe(true);
});

test('PC: 期間の小窓で「日」を選んで絞り込める', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  await pcSearch(page).getByRole('button', { name: /^期間 / }).click();
  const dialog = page.getByRole('dialog', { name: '期間を選ぶ' });
  await dialog.getByRole('button', { name: '日', exact: true }).click();
  await dialog.getByLabel('日付').fill('2024-03-01');
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();

  await expect(page.getByRole('button', { name: '期間 2024年3月1日' })).toBeVisible();
  await expect(pcSearch(page)).toContainText('1件 / 2件');
});

test('PC: 期間の小窓で「範囲」を選んで絞り込める', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  await pcSearch(page).getByRole('button', { name: /^期間 / }).click();
  const dialog = page.getByRole('dialog', { name: '期間を選ぶ' });
  await dialog.getByRole('button', { name: '範囲', exact: true }).click();
  await dialog.getByLabel('開始日').fill('2023-01-01');
  await dialog.getByLabel('終了日').fill('2023-12-31');
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();

  await expect(
    page.getByRole('button', { name: '期間 2023年1月1日〜2023年12月31日' }),
  ).toBeVisible();
  await expect(pcSearch(page)).toContainText('1件 / 2件');
});

test('PC: 2桁の月日と年をまたぐ範囲が期間欄に収まる', async ({ page }) => {
  await gotoReceipts(page, 1024, 800);
  const period = pcSearch(page).getByRole('button', { name: /^期間 / });
  const dialog = page.getByRole('dialog', { name: '期間を選ぶ' });
  for (const mode of ['日', '範囲']) {
    await period.click();
    await dialog.getByRole('button', { name: mode, exact: true }).click();
    if (mode === '日') {
      await dialog.getByLabel('日付').fill('2024-12-31');
    } else {
      await dialog.getByLabel('開始日').fill('2023-12-31');
      await dialog.getByLabel('終了日').fill('2024-12-31');
    }
    await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
    await expect(dialog).toBeHidden();
    await expect(period).toHaveAccessibleName(mode === '日' ? /2024年12月31日/ : /2023年12月31日〜2024年12月31日/);
    const value = period.locator('strong');
    await expect(value).toBeVisible();
    await page.evaluate(() => document.fonts.ready);
    expect(await value.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  }
});

test('PC: 期間の小窓で「すべて」に戻すと期間の条件が外れる', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  await pcSearch(page).getByRole('button', { name: /^期間 / }).click();
  const dialog = page.getByRole('dialog', { name: '期間を選ぶ' });
  await dialog.getByRole('button', { name: '年', exact: true }).click();
  await dialog.getByRole('combobox', { name: '年', exact: true }).selectOption('2024');
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
  await expect(pcSearch(page)).toContainText('1件 / 2件');

  await pcSearch(page).getByRole('button', { name: /^期間 / }).click();
  const reopened = page.getByRole('dialog', { name: '期間を選ぶ' });
  await reopened.getByRole('button', { name: 'すべて', exact: true }).click();
  await reopened.getByRole('button', { name: 'この期間で絞る' }).click();

  await expect(pcSearch(page)).toContainText('2件 / 2件');
  await expect(page.getByRole('button', { name: '期間 すべて' })).toBeVisible();
});

test('PC: Esc で小窓が閉じ、条件は反映されない', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  await pcSearch(page).getByRole('button', { name: /^期間 / }).click();
  const dialog = page.getByRole('dialog', { name: '期間を選ぶ' });
  await expect(dialog).toBeVisible();
  await page.keyboard.press('Escape');

  await expect(dialog).toBeHidden();
  await expect(pcSearch(page)).toContainText('2件 / 2件');
  await expect(page.getByRole('button', { name: '期間 すべて' })).toBeVisible();
});

test('PC: 外側のクリックで小窓が閉じる', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  await pcSearch(page).getByRole('button', { name: /^期間 / }).click();
  await expect(page.getByRole('dialog', { name: '期間を選ぶ' })).toBeVisible();

  // 背景の面(小窓の外)をクリックすると閉じる
  await page.locator('.condition-backdrop').click({ position: { x: 320, y: 10 } });
  await expect(page.getByRole('dialog', { name: '期間を選ぶ' })).toBeHidden();
});

test('PC: 小窓の中で Tab が周回し外の要素にフォーカスが出ない', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  await pcSearch(page).getByRole('button', { name: /^口座 / }).click();
  const dialog = page.getByRole('dialog', { name: '口座を選ぶ' });
  await expect(dialog).toBeFocused();

  for (let step = 0; step < 4; step += 1) {
    await page.keyboard.press('Tab');
    const outside = await page.evaluate(
      () => document.activeElement?.closest('[role="dialog"]') === null,
    );
    expect(outside, 'フォーカスが小窓の外に出ない').toBe(false);
  }

  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(pcSearch(page).getByRole('button', { name: /^口座 / })).toBeFocused();
});

test('PC: 銘柄名の入力で絞り込める', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  await pcSearch(page).getByPlaceholder('銘柄名・コード').fill('架空電信電話');
  await expect(pcSearch(page)).toContainText('1件 / 2件');
  await expect(page.getByRole('table')).toContainText('架空電信電話');
});

test('PC: キーボードだけで条件を足して外せる', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);

  const trigger = pcSearch(page).getByRole('button', { name: /^口座 / });
  await trigger.focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: '口座を選ぶ' });
  await expect(dialog).toBeFocused();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  await expect(dialog).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(trigger).toBeFocused();
  await expect(pcSearch(page)).toContainText('1件 / 2件');

  await page.keyboard.press('Enter');
  await expect(dialog).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(dialog.getByRole('button', { name: 'すべて' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(pcSearch(page)).toContainText('2件 / 2件');
});

for (const standard of [16, 32]) {
  test(`期間の各選択肢を中央で押せる（標準フォント${standard}px）`, async ({ page }) => {
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Page.setFontSizes', { fontSizes: { standard } });
    await gotoReceipts(page, 320, 844);
    await page.getByTestId('receipts-search-sheet-entry').click();
    const options = page.getByRole('group', { name: '期間の種類' }).getByRole('button');
    await expect(options).toHaveCount(5);
    for (const width of [320, 360, 390, 768]) {
      await page.setViewportSize({ width, height: 844 });
      for (const option of await options.all()) {
        const position = await option.evaluate((el) => ({
          x: el.clientWidth / 2,
          y: el.clientHeight / 2,
        }));
        await option.click({ position });
        await expect(option).toHaveAttribute('aria-pressed', 'true');
      }
    }
  });
}

test('拡大時も閏日と年をまたぐ期間で明細と集計を絞り、確定した条件を開き直せる', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 844 });
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
  await mockReceipts(page, [
    ...DIVIDENDS,
    ...[
      { date: '2023-12-31', name: '架空年末', amount: 1000 },
      { date: '2024-01-01', name: '架空元日', amount: 2000 },
      { date: '2024-02-29', name: '架空閏日', amount: 4000 },
    ].map(({ date, name, amount }) => ({
      ...DIVIDENDS[0],
      id: date,
      settlement_date: date,
      security_name: name,
      dividends_before_tax: amount,
      taxes: 0,
      net_amount_received: amount,
    })),
  ]);
  await page.goto('/receipts');
  const entry = page.getByTestId('receipts-search-sheet-entry');
  const sheet = page.getByTestId('receipts-search-sheet');
  const search = sheet.getByTestId('search-dialog-search');
  const cards = page.getByTestId('receipt-card');
  const total = listTotal(page).getByRole('definition').last();
  const day = sheet.getByRole('button', { name: '日', exact: true });
  const range = sheet.getByRole('button', { name: '範囲', exact: true });
  await entry.click();
  await sheet.getByRole('button', { name: '年月', exact: true }).click();
  await page.keyboard.press('Tab');
  await expect(day).toBeFocused();
  await expect(day).toBeInViewport({ ratio: 1 });
  await page.keyboard.press('Space');
  await sheet.getByLabel('日付').fill('2024-02-29');
  await expect(cards).toHaveCount(5);
  await search.click();
  await expect(cards).toHaveCount(1);
  await expect(cards).toContainText('架空閏日');
  await expect(total).toHaveText('+¥4,000');

  await entry.click();
  await expect(day).toHaveAttribute('aria-pressed', 'true');
  await expect(sheet.getByLabel('日付')).toHaveValue('2024-02-29');
  await day.click();
  await page.keyboard.press('Tab');
  await expect(range).toBeFocused();
  await expect(range).toBeInViewport({ ratio: 1 });
  await page.keyboard.press('Space');
  await sheet.getByLabel('開始日').fill('2023-12-31');
  await page.keyboard.press('Escape');
  await expect(sheet).toBeHidden();
  await entry.click();
  await expect(day).toHaveAttribute('aria-pressed', 'true');
  await expect(sheet.getByLabel('日付')).toHaveValue('2024-02-29');
  await range.click();
  await sheet.getByLabel('開始日').fill('2023-12-31');
  await sheet.getByLabel('終了日').fill('2024-01-01');
  for (const input of [sheet.getByLabel('開始日'), sheet.getByLabel('終了日')]) {
    await input.scrollIntoViewIfNeeded();
    await expect(input).toBeInViewport({ ratio: 1 });
  }
  await expect(cards).toHaveCount(1);
  await expect(total).toHaveText('+¥4,000');
  await search.click();
  await expect(cards).toHaveCount(2);
  await expect(cards).toContainText(['架空元日', '架空年末']);
  await expect(total).toHaveText('+¥3,000');
  await entry.click();
  await expect(range).toHaveAttribute('aria-pressed', 'true');
  await expect(sheet.getByLabel('開始日')).toHaveValue('2023-12-31');
  await expect(sheet.getByLabel('終了日')).toHaveValue('2024-01-01');
});

test('期間の種類を切り替えても窓の上下端が動かない', async ({ page }) => {
  await gotoReceipts(page, 360, 800);
  await page.getByTestId('receipts-search-sheet-entry').click();
  const dialog = page.getByRole('dialog');
  const edges = () => dialog.evaluate(el => {
    const { top, bottom } = el.getBoundingClientRect();
    return { top, bottom };
  });
  const options = dialog.getByRole('group', { name: '期間の種類' }).getByRole('button');
  await expect(options.first()).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  const initial = await edges();
  for (const option of await options.all()) {
    await option.click();
    await expect(option).toHaveAttribute('aria-pressed', 'true');
    expect(await edges()).toEqual(initial);
  }
});

test('スマホで逆順の範囲は絞ったときにだけ入れ替わる', async ({ page }) => {
  await gotoReceipts(page, 390, 844);
  const entry = page.getByTestId('receipts-search-sheet-entry');
  await entry.click();
  const sheet = page.getByTestId('receipts-search-sheet');
  await sheet.getByRole('button', { name: '範囲' }).click();
  const start = sheet.getByLabel('開始日');
  const end = sheet.getByLabel('終了日');
  await start.fill('2023-12-31');
  await end.fill('2023-01-01');
  await expect(start).toHaveValue('2023-12-31');
  await expect(end).toHaveValue('2023-01-01');
  await sheet.getByTestId('search-dialog-search').click();
  await expect(page.getByTestId('receipt-card')).toHaveCount(1);
  await expect(page.getByTestId('receipt-card')).toContainText(DIVIDENDS[1].security_name);
  await expect(page.getByRole('button', { name: /期間 2023年1月1日〜2023年12月31日/ })).toBeVisible();
  await entry.click();
  await expect(start).toHaveValue('2023-01-01');
  await expect(end).toHaveValue('2023-12-31');
});

test('スマホ: ダイアログで期間を選べる', async ({ page }) => {
  await gotoReceipts(page, 390, 844);

  await page.getByTestId('receipts-search-sheet-entry').click();
  const sheet = page.getByTestId('receipts-search-sheet');
  await expect(sheet).toBeVisible();
  const period = sheet.getByTestId('receipts-dialog-period');
  await period.getByRole('button', { name: '年', exact: true }).click();
  await period.getByRole('combobox', { name: '年', exact: true }).selectOption('2024');
  await sheet.getByTestId('search-dialog-search').click();

  await expect(sheet).toBeHidden();
  await expect(page.getByTestId('receipts-search-sheet-entry')).toBeFocused();
  await expect(page.getByRole('button', { name: '期間 2024年 を解除' })).toBeVisible();
  await expect(page.getByRole('search', { name: '検索', exact: true })).toContainText(
    '1件 / 2件',
  );
});

test('スマホ: 口座のダイアログで選んで絞り込める', async ({ page }) => {
  await gotoReceipts(page, 390, 844);

  await page.getByTestId('receipts-search-sheet-entry').click();
  const sheet = page.getByTestId('receipts-search-sheet');
  await sheet.getByTestId('receipts-dialog-account').click();
  const choices = page.getByRole('dialog', { name: '口座を選ぶ' });
  await choices.getByRole('button', { name: '楽天証券' }).click();
  await choices.getByRole('button', { name: '閉じる' }).click();
  await sheet.getByTestId('search-dialog-search').click();

  await expect(sheet).toBeHidden();
  await expect(page.getByRole('button', { name: '口座 楽天証券 を解除' })).toBeVisible();
  await expect(page.getByTestId('receipt-card')).toHaveCount(1);
});

test('スマホ: クリアして閉じると検索語が残り、確定すると一覧に反映する', async ({ page }) => {
  await gotoReceipts(page, 390, 844);
  const input = page.getByTestId('receipts-search-input-inline');
  const entry = page.getByTestId('receipts-search-sheet-entry');
  const sheet = page.getByTestId('receipts-search-sheet');
  const cards = page.getByTestId('receipt-card');

  await input.fill('9910');
  await expect(cards).toHaveCount(1);
  await entry.click();
  await sheet.getByTestId('search-dialog-clear').click();
  await sheet.getByTestId('search-dialog-close').click();
  await expect(input).toHaveValue('9910');
  await expect(cards).toHaveCount(1);

  await entry.click();
  await sheet.getByTestId('search-dialog-clear').click();
  await expect(cards).toHaveCount(1);
  await sheet.getByTestId('search-dialog-search').click();
  await expect(input).toHaveValue('');
  await expect(cards).toHaveCount(2);
});

test('PC で範囲を選んだ期間はスマホのダイアログでも同じ範囲で開き、選び直せる', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);
  await pcSearch(page).getByRole('button', { name: /^期間 / }).click();
  const popover = page.getByRole('dialog', { name: '期間を選ぶ' });
  await popover.getByRole('button', { name: '範囲', exact: true }).click();
  await popover.getByLabel('開始日').fill('2023-01-01');
  await popover.getByLabel('終了日').fill('2023-12-31');
  await popover.getByRole('button', { name: 'この期間で絞る' }).click();
  await expect(pcSearch(page)).toContainText('1件 / 2件');

  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByTestId('receipts-search-sheet-entry').click();
  const sheet = page.getByTestId('receipts-search-sheet');
  await expect(sheet.getByLabel('開始日')).toHaveValue('2023-01-01');
  await sheet.getByRole('button', { name: '年月', exact: true }).click();
  await sheet.getByRole('combobox', { name: '年' }).selectOption('2024');
  await sheet.getByRole('combobox', { name: '月' }).selectOption('03');
  await sheet.getByTestId('search-dialog-search').click();
  await expect(page.getByRole('button', { name: '期間 2024年3月 を解除' })).toBeVisible();
  await expect(page.getByTestId('receipt-card')).toHaveCount(1);
});

test('PC: 日付の見出しで古い順と新しい順を切り替えられる', async ({ page }) => {
  await gotoReceipts(page, 1280, 800);
  const header = page.getByRole('columnheader', { name: '入金日' });
  const rows = page.getByRole('row').filter({ hasText: /架空/ });
  await expect(header).toHaveAttribute('aria-sort', 'descending');
  await expect(rows.first()).toContainText('架空自動車');
  await header.getByRole('button').click();
  await expect(header).toHaveAttribute('aria-sort', 'ascending');
  await expect(rows.first()).toContainText('架空電信電話');
  const firstGroup = page.getByTestId('receipt-card-group').first();
  await expect(firstGroup.locator('.list-group-header')).toContainText(/2023年6月.*20,240/);
  await expect(listTotal(page)).toContainText('22,631');
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByTestId('receipt-row-button').first().click();
  await expect(page.getByTestId('receipt-detail-dialog')).toContainText(/9910.*20,240/);
});

test('スマホ: 並べ替えの順序で古い順にできる', async ({ page }) => {
  await gotoReceipts(page, 390, 844);

  await page.getByTestId('receipts-search-sheet-entry').click();
  const sheet = page.getByTestId('receipts-search-sheet');
  await sheet.getByTestId('receipts-dialog-sort-order').selectOption('oldest');
  await sheet.getByTestId('search-dialog-search').click();
  await expect(sheet).toBeHidden();
  // 古い順なら先頭が 2023 年 6 月の見出しと 6/1 の行になる
  const firstGroup = page.getByTestId('receipt-card-group').first();
  await expect(firstGroup).toContainText('2023年6月');
  const first = page.getByTestId('receipt-card').first();
  await expect(first.locator('.list-row-meta')).toContainText('6/1');
  await expect(first.locator('.list-row-name')).toContainText('架空電信電話');
});
