import type { Page } from '@playwright/test';
import { expect, test, json, mockSession, paginated } from '../support/test';
import { listTotal } from '../support/layout';

const THIS_YEAR = new Date().getFullYear();

const FUND_ROWS = [
  {
    id: 'fund-1',
    created_at: `${THIS_YEAR}-01-01T00:00:00Z`,
    fund_name: '架空バランスファンドA号',
    account: '特定',
    dividends_course: '受取型',
    shares: 10000,
    average_purchase_price: 10000,
    total_purchase_amount: 100000,
    base_price: 11000,
    base_price_day_change: 50,
    base_price_month_change: null,
    market_value: 110000,
    profit_loss: 10000,
    profit_loss_rate: 10.0,
    total_return: 10000,
    price_as_of: `${THIS_YEAR}-01-05`,
    price_source: 'api',
    nav_is_latest: true,
    expected_nav_date: null,
  },
  {
    id: 'fund-2',
    created_at: `${THIS_YEAR}-01-01T00:00:00Z`,
    fund_name: '架空インデックスファンドB号',
    account: 'NISA',
    dividends_course: '再投資型',
    shares: 20000,
    average_purchase_price: 9500,
    total_purchase_amount: 190000,
    base_price: 9800,
    base_price_day_change: -30,
    base_price_month_change: 120,
    market_value: 196000,
    profit_loss: 6000,
    profit_loss_rate: 3.16,
    total_return: 6000,
    price_as_of: `${THIS_YEAR}-01-01`,
    price_source: 'csv',
    nav_is_latest: false,
    expected_nav_date: `${THIS_YEAR}-01-05`,
  },
];

const ROUTES = {
  assetBalances: /\/api\/v1\/asset-balances(?:\?.*)?$/,
  fundBalances: /\/api\/v1\/fund-balances(?:\?.*)?$/,
  fundPreview: /\/api\/v1\/fund-balance-import-validations$/,
  fundUpload: /\/api\/v1\/fund-balance-imports$/,
  dividendPerShareBatch: /\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/,
};

async function setupMocks(page: Page) {
  let funds = FUND_ROWS.map((row) => ({ ...row }));
  await mockSession(page);
  await page.route(ROUTES.dividendPerShareBatch, (route) =>
    route.fulfill(json({ items: [] })),
  );
  await page.route(ROUTES.assetBalances, (route) =>
    route.fulfill(json({ data: [], total: 0, page: 1, per_page: 0 })),
  );
  await page.route(ROUTES.fundPreview, (route) =>
    route.fulfill(
      json({
        total_rows: funds.length,
        valid_rows: funds.length,
        errors: [],
        rows: funds,
      }),
    ),
  );
  await page.route(ROUTES.fundUpload, (route) =>
    route.fulfill(json({ inserted: funds.length, skipped: 0, errors: [] })),
  );
  await page.route(ROUTES.fundBalances, (route) => {
    if (route.request().method() === 'DELETE') {
      funds = [];
      return route.fulfill({ status: 204 });
    }
    const data = funds.map((row) => ({ ...row }));
    return route.fulfill(
      json({ data, total: data.length, page: 1, per_page: data.length }),
    );
  });
}

test('投信の初回取得失敗時は一覧の代わりに再試行を出し、成功後に一覧を表示する', async ({ page }) => {
  await setupMocks(page);
  let failed = true;
  await page.route(ROUTES.fundBalances, (route) =>
    failed ? route.abort() : route.fulfill(json(paginated(FUND_ROWS))),
  );
  await page.goto('/assetbalance');
  const error = page.getByTestId('list-load-error');
  await expect(error.getByRole('alert')).toBeVisible();
  await expect(listTotal(page)).toBeHidden();
  failed = false;
  await error.getByRole('button').click();
  await expect(page.getByTestId('asset-merged-table').getByRole('link')).toHaveCount(2);
  await expect(error).toBeHidden();
});

test('同名投信の分配金を口座別に表示し、絞り込み後の合計に反映する', async ({ page }) => {
  await setupMocks(page);
  const funds = FUND_ROWS.map((row) => ({ ...row, fund_name: FUND_ROWS[0].fund_name }));
  await page.route(ROUTES.fundBalances, (route) => route.fulfill(json(paginated(funds))));
  await page.route(/\/api\/v1\/dividends\?/, (route) => {
    const date = new URL(route.request().url()).searchParams.get('date_to');
    const rows = funds.map((fund, index) => ({
      id: fund.id,
      settlement_date: date,
      product: '投資信託',
      account: fund.account === '特定' ? '特定・一般' : fund.account,
      security_name: fund.fund_name,
      security_code: '',
      shares: 1,
      unit_price: 1,
      dividends_before_tax: index === 0 ? 5000 : 2000,
      taxes: 0,
      net_amount_received: index === 0 ? 5000 : 2000,
      created_at: fund.created_at,
    }));
    return route.fulfill(json(paginated(rows)));
  });
  await page.goto('/assetbalance?tab=fund');
  const table = page.getByTestId('asset-fund-table');
  await expect(table.getByRole('row', { name: /特定/ })).toContainText('5,000');
  await expect(table.getByRole('row', { name: /NISA/ })).toContainText('2,000');
  const summary = listTotal(page);
  await expect(summary).toContainText('7,000');
  await page.getByTestId('asset-condition-account').click();
  await page.getByRole('button', { name: 'NISA' }).click();
  await expect(summary).toContainText('2,000');
});

test('同じ口座の複数コースにまたがる分配金は全コースの合計だけに出す', async ({ page }) => {
  await setupMocks(page);
  const funds = FUND_ROWS.map(({ id, dividends_course }, index) => ({
    ...FUND_ROWS[0], id, dividends_course, total_purchase_amount: index === 0 ? 10001 : 10003,
  }));
  await page.route(ROUTES.fundBalances, route => route.fulfill(json(paginated(funds))));
  await page.route(/\/api\/v1\/dividends\?/, route => {
    const date = new URL(route.request().url()).searchParams.get('date_to');
    return route.fulfill(json(paginated([1000, 600].map(amount => ({
      id: String(amount), settlement_date: date, product: '投資信託', account: '特定・一般',
      security_name: funds[0].fund_name, security_code: '', shares: 10000, unit_price: amount,
      dividends_before_tax: amount, taxes: 0, net_amount_received: amount, created_at: funds[0].created_at,
    })))));
  });
  const rows = page.getByTestId('asset-fund-table').locator('tbody tr');
  const total = listTotal(page);
  await page.goto('/assetbalance?tab=fund');
  await expect(total).toContainText('1,600');
  await expect(total).toContainText('8.00%');
  await expect(rows).toHaveCount(2);
  await expect(rows.locator('td:last-child')).toHaveText([/—/, /—/]);
  await page.getByTestId('asset-condition-course').click();
  const dialog = page.getByRole('dialog');
  for (const fund of funds) {
    await dialog.getByRole('button', { name: fund.dividends_course }).click();
    await expect(rows).toHaveCount(1);
    await expect(rows.locator('td:last-child')).toContainText('—');
    await expect(total).toContainText('—');
    await expect(total).not.toContainText('1,600');
    await dialog.getByRole('button', { name: 'すべて' }).click();
    await expect(rows).toHaveCount(2);
    await expect(total).toContainText('1,600');
  }
});

test('口座を選びブラウザーの戻るで閉じても再読み込み後に投信の絞り込みと合計を保つ', async ({ page }) => {
  await setupMocks(page);
  await page.goto('/assetbalance?tab=fund');
  const rows = page.getByTestId('asset-fund-table').locator('tbody tr');
  await expect(rows).toHaveCount(2);
  await page.getByTestId('asset-condition-account').click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: 'NISA' }).click();
  await expect(listTotal(page)).toContainText('196,000');
  await page.goBack();
  await expect(dialog).toBeHidden();
  await page.reload();
  await expect(rows).toHaveCount(1);
  await expect(rows).toContainText(FUND_ROWS[1].fund_name);
  await expect(listTotal(page)).toContainText('196,000');
});

test('再読み込みで投信の検索と手動の並べ替えを保ち、解除した検索は戻さない', async ({ page }) => {
  await setupMocks(page);
  await page.goto('/assetbalance?tab=fund');
  const shares = page.getByRole('columnheader', { name: /保有口数/ });
  await shares.getByRole('button').click();
  const search = page.getByRole('searchbox');
  await search.fill(FUND_ROWS[1].fund_name);
  const rows = page.getByTestId('asset-fund-table').locator('tbody tr');
  await expect(rows).toHaveCount(1);
  await page.reload();
  await expect(search).toHaveValue(FUND_ROWS[1].fund_name);
  await expect(rows).toHaveCount(1);
  await expect(shares).toHaveAttribute('aria-sort', 'descending');
  await search.clear();
  await page.reload();
  await expect(rows).toHaveCount(FUND_ROWS.length);
});

test('評価損益の設定を両タブに反映し、手動の並べ替えをタブごとに保持する', async ({ page }) => {
  await setupMocks(page);
  await page.route(ROUTES.fundBalances, (route) =>
    route.fulfill(json(paginated([{ ...FUND_ROWS[0], profit_loss: -1000 }, FUND_ROWS[1]]))),
  );
  await page.addInitScript(() => localStorage.setItem('setting_asset_sort', 'profit_loss:asc'));
  await page.goto('/assetbalance');
  const all = page.getByTestId('asset-merged-table');
  const funds = page.getByTestId('asset-fund-table');
  for (const table of [all, funds]) {
    if (table === funds) await page.getByTestId('asset-kind-tab-fund').click();
    const column = table.getByRole('columnheader', { name: /評価損益/ });
    await expect(column).toHaveAttribute('aria-sort', 'ascending');
    await expect(table.locator('tbody tr').first()).toContainText(FUND_ROWS[0].fund_name);
  }
  const shares = funds.getByRole('columnheader', { name: /保有口数/ });
  await shares.getByRole('button').click();
  await expect(funds.locator('tbody tr').first()).toContainText(FUND_ROWS[1].fund_name);
  await page.getByTestId('asset-kind-tab-all').click();
  await expect(all.getByRole('columnheader', { name: /評価損益/ })).toHaveAttribute('aria-sort', 'ascending');
  await page.getByTestId('asset-kind-tab-fund').click();
  await expect(shares).toHaveAttribute('aria-sort', 'descending');
});

test('PC: 「条件を足す」の小窓はどのボタンでもその行のすぐ下に出る', async ({
  page,
}) => {
  await setupMocks(page);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/assetbalance');
  await page.getByTestId('asset-kind-tab-fund').click();
  await expect(page.getByTestId('asset-fund-table')).toBeVisible();

  for (const testid of ['asset-condition-account', 'asset-condition-course']) {
    const trigger = page.getByTestId(testid);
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
});

test('320pxでも投信の基準価額と並べ替えの見出しが重ならない', async ({ page }) => {
  await setupMocks(page);
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto('/assetbalance');
  await page.getByTestId('asset-kind-tab-fund-mobile').click();
  await page.getByTestId('asset-search-sheet-entry').click();
  const target = page.getByTestId('asset-dialog-sort-target');
  await target.selectOption('base_price');
  await page.evaluate(() => document.fonts.ready);
  const { available, required } = await target.evaluate(el => {
    const label = el.closest('[role="group"]')!.querySelector('span')!.getBoundingClientRect();
    const field = el.getBoundingClientRect();
    const left = label.bottom <= field.top ? field.left : Math.max(label.right, field.left);
    el.style.flex = 'none';
    el.style.fieldSizing = 'content';
    const required = el.getBoundingClientRect().width;
    el.removeAttribute('style');
    return { available: field.right - left, required };
  });
  expect(available).toBeGreaterThanOrEqual(required);
});

test('スマホ: 条件・並べ替えダイアログは中央に小さく出る', async ({ page }) => {
  await setupMocks(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/assetbalance');
  await page.getByTestId('asset-kind-tab-fund-mobile').click();
  await expect(page.getByTestId('asset-fund-list')).toBeVisible();

  await page.getByTestId('asset-search-sheet-entry').click();
  const sheet = page.getByRole('dialog', { name: '条件・並べ替え' });
  await expect(sheet).toBeVisible();
  const panel = await sheet.boundingBox();
  expect(panel).not.toBeNull();
  if (!panel) {
    return;
  }
  // 中央の小さなダイアログ(下端に接しないし画面いっぱいでもない)
  expect(panel.y).toBeGreaterThan(10);
  expect(panel.y + panel.height).toBeLessThan(844 - 10);
  expect(panel.width).toBeLessThanOrEqual(480);
  // 下のボタンが見切れない
  await expect(sheet.getByTestId('search-dialog-search')).toBeVisible();
  await expect(sheet.getByTestId('search-dialog-close')).toBeVisible();
  await expect(sheet.getByTestId('search-dialog-clear')).toBeVisible();
  // 閉じるで閉じて入口にフォーカスが戻る
  await sheet.getByTestId('search-dialog-close').click();
  await expect(sheet).toBeHidden();
  await expect(page.getByTestId('asset-search-sheet-entry')).toBeFocused();
});

test('投資信託タブでファンド一覧が表示され、検索と並べ替えが効く', async ({
  page,
}) => {
  await setupMocks(page);
  await page.route(ROUTES.fundBalances, route =>
    route.fulfill(json(paginated([{ ...FUND_ROWS[0], price_source: 'csv' }, FUND_ROWS[1]]))),
  );
  await page.goto('/assetbalance');

  await page.getByTestId('asset-kind-tab-fund').click();
  const table = page.getByTestId('asset-fund-table');
  await expect(table).toBeVisible();
  await expect(table).toContainText('架空バランスファンドA号');
  await expect(table).toContainText('架空インデックスファンドB号');

  // ファンド名の部分一致で絞り込む
  await page.getByTestId('asset-search-input-pc').fill('B号');
  await expect(table).not.toContainText('架空バランスファンドA号');
  await expect(table).toContainText('架空インデックスファンドB号');
  await page.getByTestId('asset-search-clear').click();

  // 口座で絞り込む
  await page.getByTestId('asset-condition-account').click();
  await page.getByRole('button', { name: 'NISA' }).click();
  await page.getByRole('button', { name: '閉じる' }).click();
  await expect(table).not.toContainText('架空バランスファンドA号');
  await expect(table).toContainText('架空インデックスファンドB号');
  await page.getByRole('button', { name: '口座 NISA' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'すべて' }).click();
  await page.keyboard.press('Escape');
  await expect(table).toContainText('架空バランスファンドA号');

  // 列見出しクリックで評価額順が切り替わる
  await table.getByRole('columnheader').getByRole('button', { name: /^評価額/ }).click();
  await expect(table).toContainText('架空バランスファンドA号');

  // ファンド詳細ページに遷移する
  await table.getByRole('link', { name: '架空バランスファンドA号' }).click();
  await expect(page).toHaveURL('/assetbalance/funds/fund-1');
  await expect(
    page.getByRole('heading', { name: '架空バランスファンドA号' }),
  ).toBeVisible();
  await expect(page.getByText('トータルリターン')).toBeVisible();
});

test('文字拡大時もファンド詳細の金額が隣の枠にはみ出さない', async ({ page }) => {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
  await setupMocks(page);
  await page.route(ROUTES.fundBalances, route => route.fulfill(json(paginated([{
    ...FUND_ROWS[0],
    shares: 10_000_000,
    total_purchase_amount: 10_000_000,
    market_value: 11_000_000,
    profit_loss: 1_000_000,
  }]))));
  await page.goto('/assetbalance/funds/fund-1');
  await expect(page.getByRole('heading', { name: FUND_ROWS[0].fund_name })).toBeVisible();
  for (const width of [360, 390]) {
    await page.setViewportSize({ width, height: 844 });
    const clipped = await page.locator('dd').evaluateAll(values =>
      values.filter(el => el.scrollWidth > el.clientWidth).map(el => el.textContent),
    );
    expect(clipped).toEqual([]);
  }
});

test('ファンド詳細は空の前月比とトータルリターンだけを詰め、0円と更新待ちを残す', async ({ page }) => {
  await setupMocks(page);
  await page.route(ROUTES.fundBalances, route => route.fulfill(json(paginated([
    { ...FUND_ROWS[0], total_return: null },
    { ...FUND_ROWS[1], base_price_month_change: 0, total_return: 0 },
  ]))));
  await page.goto('/assetbalance/funds/fund-1');
  await expect(page.getByRole('heading', { name: FUND_ROWS[0].fund_name })).toBeVisible();
  const fields = page.locator('dt').filter({ hasText: /前月比|トータルリターン/ });
  expect.soft(await fields.count()).toBe(0);
  await page.goto('/assetbalance/funds/fund-2');
  await expect(page.locator('dd').filter({ hasText: '更新待ち' })).toHaveCount(2);
  await expect(fields).toHaveCount(2);
  await expect(page.locator('dd').filter({ hasText: /¥0/ })).toHaveCount(1);
});

test('帯の更新待ちは絞り込んだファンドに合わせて変わる', async ({ page }) => {
  await setupMocks(page);
  await page.goto('/assetbalance?tab=fund');
  const band = listTotal(page);
  await expect(band).toContainText('一部更新待ち');

  await page.getByTestId('asset-search-input-pc').fill('架空バランスファンドA号');
  await expect(page.getByTestId('asset-search-count')).toContainText('1件 / 2件');
  await expect(band).not.toContainText('一部更新待ち');

  await page.getByTestId('asset-search-clear').click();
  await expect(band).toContainText('一部更新待ち');
});

test('前日比は最新の基準価額の変動だけを出し、件数行には件数だけを出す', async ({
  page,
}) => {
  await setupMocks(page);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/assetbalance');
  await page.getByTestId('asset-kind-tab-fund').click();
  const table = page.getByTestId('asset-fund-table');
  await expect(table).toBeVisible();

  // 共有値が最新の行は基準価額の前日比をそのまま出す(50円/1万口あたり)。
  // 基準日は前日比の欄に出さず title にだけ入れる(2行の基準日は違う日にしてある)
  const latest = table.getByRole('row', { name: /架空バランスファンドA号/ });
  await expect(latest).toContainText('+¥50');
  await expect(latest).not.toContainText('更新待ち');
  await expect(latest).not.toContainText(/\(\d{1,2}\/\d{1,2}\)/);

  // 更新待ちの行は古い日の前日比(-30円)を出さず「更新待ち」とだけ示す
  const pending = table.getByRole('row', { name: /架空インデックスファンドB号/ });
  await expect(pending).toContainText('更新待ち');
  await expect(pending).not.toContainText('−¥30');

  // 件数行には件数だけを出す(前日比の集計は出さない)
  await expect(page.getByTestId('page-title-count')).toHaveCount(0);
  await expect(page.getByTestId('asset-search-count')).toContainText('2件 / 2件');
  await expect(page.getByText(/前日比が最新/)).toHaveCount(0);
  await expect(page.getByText(/更新待ち \d件/)).toHaveCount(0);

  // 「前日比(1万口あたり)」列の見出し。
  // 1280で表がはみ出さないよう単位だけ改行しているため読み上げ名は半角空白入り
  const header = table.getByRole('columnheader', {
    name: '前日比 (1万口あたり)',
    exact: true,
  });
  await expect(header).toBeVisible();

  // 注記行は出さず、更新待ちだけを帯のラベル横に出す
  await expect(page.locator('.page-skeleton-note')).toHaveCount(0);
  const bandText = listTotal(page);
  await expect(bandText).not.toContainText('時点');
  await expect(bandText).toContainText('一部更新待ち');

  // 「すべて」タブでも更新待ちの行は前日比を出さない
  await page.getByTestId('asset-kind-tab-all').click();
  const merged = page.getByTestId('asset-merged-table');
  await expect(merged).toBeVisible();
  const mergedPending = merged.getByRole('row', {
    name: /架空インデックスファンドB号/,
  });
  await expect(mergedPending).toContainText('更新待ち');
  await expect(mergedPending).not.toContainText('−¥30');

  // 「すべて」タブでもタイトルに前日比の集計を出さない
  await expect(page.getByTestId('page-title-count')).toHaveCount(0);
  await expect(page.getByText(/前日比が最新/)).toHaveCount(0);
  await expect(page.getByText(/更新待ち \d件/)).toHaveCount(0);

  // 「すべて」タブも、更新待ちを帯のラベル横に出す
  const allBand = listTotal(page);
  await expect(allBand).not.toContainText('時点');
  await expect(allBand).toContainText('一部更新待ち');

  // 「すべて」タブでは株と投信が混ざるため前日比は騰落率(%)で出す。
  // 架空バランスファンドA号: 50円×10000口/10000=50円、前日評価額 109,950円 → 0.0%
  const mergedLatest = merged.getByRole('row', { name: /架空バランスファンドA号/ });
  await expect(
    merged.getByRole('columnheader', { name: '前日比(%)', exact: true }),
  ).toBeVisible();
  await expect(mergedLatest).toContainText('0.0%');
  await expect(mergedLatest).not.toContainText(/[+−-]0\.0%/);
  await expect(mergedLatest).not.toContainText(/\(\d{1,2}\/\d{1,2}\)/);
});


