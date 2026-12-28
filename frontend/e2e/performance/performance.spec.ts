import type { Locator, Page } from '@playwright/test';
import { listTotal } from '../support/layout';
import { expect, json, MOCK_USER, mockSession, paginated, test } from '../support/test';
import { importCsvFile, mockCsvKindStats, openCsvDelete, savedCount } from '../support/csv-page';

const holding = (account: string, shares: number, price: number | null, gain: number, priceAsOf = '2026-06-09') => ({
  account,
  shares,
  unit_price: price,
  market_value: price === null ? null : shares * price,
  purchase_amount: (price === null ? 39500 : shares * price) - gain,
  price_as_of: price === null ? null : priceAsOf,
});
const base = {
  kind: 'domestic_stock', security_name: '架空商事', security_code: '9902' as string | null,
  account: '特定' as string | null, net_dividends: 0, return_of_capital: 0,
  gross_sales: null as number | null, realized_pnl: 0, sale_taxes: 0,
  holdings: [] as ReturnType<typeof holding>[],
};
const sold = {
  ...base, security_name: '架空工業', security_code: '9901',
  net_dividends: 200, gross_sales: 21000, realized_pnl: 1200, sale_taxes: 200,
};
const specific = { ...base, net_dividends: 500, holdings: [holding('特定', 100, 200, -1000)] };
const nisa = {
  ...base, account: 'NISA成長投資枠',
  holdings: [holding('NISA成長投資枠', 150, 200, -2000, '2026-06-08')],
};
const unpriced = {
  ...base, kind: 'mutual_fund', security_name: '架空投信', security_code: null,
  holdings: [holding('特定', 10000, null, 0)],
};
const report = {
  current_year_taxable_realized_pnl: 10000,
  current_year_taxable_dividends: 0,
  account_rows: [sold, specific, nisa, unpriced],
};

const endpoint = '**/api/v1/security-performance';
const navigate = (page: Page, path: string) => page.locator(`a[href="/${path}"]:visible`).first().click();
const checkbox = (page: Page, name: RegExp) => page.getByRole('checkbox', { name });
const saleBar = (page: Page) => page.getByTestId('sale-bar');
const lossesButton = (page: Page) => page.getByTestId('select-losses').filter({ visible: true });
const tableRows = (page: Page) => page.getByRole('table').locator('tbody tr');

async function openReport(page: Page, rows = report.account_rows) {
  await page.clock.setFixedTime(new Date('2026-06-10T03:00:00Z'));
  await mockSession(page);
  await page.route(endpoint, (route) => route.fulfill(json({ ...report, account_rows: rows })));
  await page.goto('/performance');
  await page.getByRole('tab', { name: /すべて/ }).waitFor();
  await page.evaluate(() => document.fonts.ready);
}

const boxes = (items: Locator) => items.evaluateAll((nodes) => nodes.map((node) => {
  const { x, y, width, height } = node.getBoundingClientRect();
  return { x, y, width, height };
}));

for (const width of [1024, 1280, 1920]) {
  test(`検索・並べ替え・選択で列と行が動かず、枠に収まる（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await openReport(page, securities);
    const surface = page.getByTestId('performance-rows');
    await surface.waitFor();
    const headers = surface.getByRole('columnheader');
    const columns = await boxes(headers);
    expect(await surface.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
    await headers.getByRole('button', { name: '評価損益' }).click();
    expect(await boxes(headers)).toEqual(columns);
    const button = await boxes(lossesButton(page));
    const rows = await boxes(tableRows(page));
    await lossesButton(page).click();
    await expect(saleBar(page)).toBeVisible();
    expect(await boxes(tableRows(page))).toEqual(rows);
    expect(await boxes(lossesButton(page))).toEqual(button);
    await page.getByRole('searchbox').fill('9902');
    await expect(tableRows(page)).toHaveCount(2);
    expect(await boxes(headers)).toEqual(columns);
  });
}

test('はじめは保有中を評価損益の低い順に出し、合計は絞り込んだ行の和になる', async ({ page }) => {
  await openReport(page);
  const rows = tableRows(page);
  const total = listTotal(page);
  await expect(rows).toHaveCount(3);
  await expect(page.getByRole('columnheader', { name: '評価損益' })).toHaveAttribute('aria-sort', 'ascending');
  await expect(total).toContainText('通算損益');
  await expect(total).toContainText('−¥2,500');
  await expect(rows.nth(0)).toContainText('NISA成長');
  await expect(rows.nth(1)).toContainText('−¥500');
  await expect(rows.nth(1).getByRole('link')).toHaveAttribute('href', '/search?code=9902');
  await expect(rows.nth(2)).toContainText('価格なし');
  await expect(checkbox(page, /架空投信/)).toBeDisabled();
  await page.getByRole('button', { name: '条件をクリア' }).filter({ visible: true }).click();
  await expect(rows).toHaveCount(4);
  await expect(total).toContainText('−¥1,300');
  await page.getByRole('searchbox').fill('9901');
  await expect(rows).toHaveCount(1);
  await expect(total).toContainText('+¥1,200');
});

test('口座未確定の配当は保有と並べて出し、合計に1度だけ足す', async ({ page }) => {
  await openReport(page, [specific, { ...base, account: null, net_dividends: 70 }]);
  await expect(tableRows(page)).toHaveCount(2);
  await expect(listTotal(page)).toContainText('+¥570');
  await expect(checkbox(page, /口座未確定/)).toBeDisabled();
});

test('古いURLは一覧を開き、タブはURLに残る', async ({ page }) => {
  await openReport(page);
  for (const tab of ['securities', 'sale']) {
    await page.goto(`/performance?tab=${tab}`);
    await expect(page.getByRole('tab', { name: /すべて/ })).toHaveAttribute('aria-selected', 'true');
    await expect(page.getByTestId('performance-rows')).toBeVisible();
  }
  await page.getByRole('tab', { name: /投資信託/ }).click();
  await expect(page).toHaveURL(/tab=fund/);
  await page.reload();
  await expect(page.getByRole('tab', { name: /投資信託/ })).toHaveAttribute('aria-selected', 'true');
  await expect(tableRows(page)).toHaveCount(1);
});

test('タブを変えると口座の条件だけを外し、検索の文字と保有状況は続ける', async ({ page }) => {
  await openReport(page);
  await page.getByRole('searchbox').fill('架空');
  await page.getByRole('button', { name: '＋ 口座' }).click();
  await page.getByRole('dialog', { name: '口座を選ぶ' }).getByRole('button', { name: /NISA/ }).click();
  await page.getByRole('button', { name: '閉じる' }).click();
  await expect(tableRows(page)).toHaveCount(1);
  await page.getByRole('tab', { name: /投資信託/ }).click();
  await expect(tableRows(page)).toHaveCount(1);
  await expect(tableRows(page)).toContainText('架空投信');
  await expect(page.getByRole('searchbox')).toHaveValue('架空');
  await expect(page.getByRole('button', { name: '保有状況 保有中 を解除' })).toBeVisible();
});

test('評価損の一括選択は特定口座だけを足し引きし、手で選んだ行を残す', async ({ page }) => {
  await openReport(page);
  await checkbox(page, /NISA/).check();
  await expect(saleBar(page)).toContainText('30,000');
  await expect(saleBar(page)).not.toContainText('戻る税金');
  await lossesButton(page).click();
  await expect(checkbox(page, /架空商事 特定/)).toBeChecked();
  await expect(saleBar(page)).toContainText('選んだ2件');
  await expect(saleBar(page)).toContainText('50,203');
  await page.getByRole('columnheader', { name: /評価損益/ }).getByRole('button').click();
  await expect(saleBar(page)).toContainText('50,203');
  await lossesButton(page).click();
  await expect(checkbox(page, /架空商事 特定/)).not.toBeChecked();
  await expect(checkbox(page, /NISA/)).toBeChecked();
  await page.getByRole('button', { name: '試算をリセット' }).click();
  await expect(saleBar(page)).toHaveCount(0);
  await expect(checkbox(page, /NISA/)).not.toBeChecked();
});

test('検索を繰り返した後も、表示中の評価損だけを一括解除できる', async ({ page }) => {
  const other = { ...specific, security_name: '架空銀行', security_code: '9903' };
  await openReport(page, [specific, other]);
  const search = page.getByRole('searchbox');
  await lossesButton(page).click();
  for (let i = 0; i < 3; i++) {
    await search.fill('9902');
    await expect(tableRows(page)).toHaveCount(1);
    await search.clear();
    await expect(checkbox(page, /架空銀行/)).toBeChecked();
  }
  await search.fill('9902');
  await expect(tableRows(page)).toHaveCount(1);
  await lossesButton(page).click();
  await search.clear();
  await expect(checkbox(page, /架空銀行/)).toBeChecked();
  await expect(checkbox(page, /架空商事/)).not.toBeChecked();
  await expect(saleBar(page)).toContainText('20,203');
});

test('検索やタブで隠れた選択も試算に含める', async ({ page }) => {
  await openReport(page);
  await checkbox(page, /NISA/).check();
  await page.getByRole('searchbox').fill('投信');
  await expect(checkbox(page, /NISA/)).toHaveCount(0);
  await expect(lossesButton(page)).toBeDisabled();
  await expect(saleBar(page)).toContainText('30,000');
  await page.getByRole('tab', { name: /投資信託/ }).click();
  await expect(saleBar(page)).toContainText('30,000');
  await page.getByRole('tab', { name: /国内株式/ }).click();
  await page.getByRole('searchbox').fill('9902');
  await expect(checkbox(page, /NISA/)).toBeChecked();
});

const fundName = '架空・世界革新テクノロジー株式インデックスファンド＜購入・換金手数料なし＞';
const fund = {
  ...unpriced, security_name: fundName, gross_sales: 500000,
  realized_pnl: 90000.4, sale_taxes: 9000, net_dividends: 15000.6,
  holdings: [{
    account: '特定', shares: 1000000000, unit_price: 12345, market_value: 1234500000.5,
    purchase_amount: 1234515000, price_as_of: '2026-06-09',
  }],
};
const securities = [
  ...report.account_rows, fund,
  { ...base, account: null, security_name: '架空配当', security_code: null, net_dividends: 200 },
  ...Array.from({ length: 30 }, (_, i) => ({
    ...specific, security_name: `架空銀行${i}`, security_code: String(9910 + i),
    holdings: [holding('特定', 100, 260 + i, 5000 + i)],
  })),
];

async function holdRefresh(page: Page, next: typeof report) {
  const pending = Promise.withResolvers<void>();
  const started = Promise.withResolvers<void>();
  await page.route(endpoint, async route => {
    started.resolve();
    await pending.promise;
    await route.fulfill(json(next));
  }, { times: 1 });
  await navigate(page, 'performance');
  await started.promise;
  return pending.resolve;
}

async function expectInvalidated(page: Page) {
  const release = await holdRefresh(page, { ...report, account_rows: [] });
  await expect(page.getByTestId('performance-rows')).toHaveCount(0);
  release();
  await expect(page.getByTestId('performance-workspace').getByRole('link', { name: /CSV/ })).toBeVisible();
}

test('損益の取得中に往復すると通信は1回で、完了後の再訪では最新を取得する', async ({ page }) => {
  await mockSession(page);
  await page.route(/\/api\/v1\/(asset-balances|fund-balances)\?/, route => route.fulfill(json(paginated([]))));
  const pending = Promise.withResolvers<void>();
  let requests = 0;
  await page.route(endpoint, async route => {
    const first = ++requests === 1;
    await pending.promise;
    await route.fulfill(json(first ? report : { ...report, account_rows: [unpriced] }));
  });
  const started = page.waitForRequest(endpoint);
  await page.goto('/performance');
  await started;
  await navigate(page, 'assetbalance');
  await navigate(page, 'performance');
  await expect(page.getByTestId('list-skeleton').first()).toBeVisible();
  pending.resolve();
  const rows = page.getByTestId('performance-rows');
  await expect(rows).toBeVisible();
  expect(requests).toBe(1);
  await expect(rows).toContainText('架空商事');
  await navigate(page, 'assetbalance');
  await navigate(page, 'performance');
  await expect(rows).not.toContainText('架空商事');
  await expect(rows).toContainText('架空投信');
  expect(requests).toBe(2);
});

test('別画面で完了した損益は戻った直後から再取得中も表示する', async ({ page }) => {
  await mockSession(page);
  await page.goto('/assetbalance');
  const release = await holdRefresh(page, report);
  await navigate(page, 'assetbalance');
  const response = page.waitForResponse(endpoint);
  release();
  await (await response).finished();
  const refresh = await holdRefresh(page, { ...report, account_rows: [unpriced] });
  const rows = page.getByTestId('performance-rows');
  await expect(rows).toContainText('架空商事');
  refresh();
  await expect(rows).not.toContainText('架空商事');
});

test('ホームから損益と資産管理を往復しても再取得中の枠を一度も出さず、同じ行を保つ', async ({ page }) => {
  await mockSession(page);
  await page.route(/\/api\/v1\/(asset-balances|fund-balances|dividends)\?/, route =>
    route.fulfill(json(paginated([]))));
  await page.route(endpoint, route => route.fulfill(json(report)));
  await page.goto('/');
  await navigate(page, 'performance');
  const rows = page.getByTestId('performance-rows');
  await expect(rows).toBeVisible();
  await navigate(page, 'assetbalance');
  await expect(page.getByTestId('list-skeleton')).toHaveCount(0);
  const observed = await page.evaluateHandle(() => {
    const state = { loading: false };
    const selector = '[data-testid="list-skeleton"]';
    new MutationObserver(records => {
      for (const record of records) {
        for (const node of record.addedNodes) {
          if (node instanceof Element && (node.matches(selector) || node.querySelector(selector))) {
            state.loading = true;
          }
        }
      }
    }).observe(document.body, { childList: true, subtree: true });
    return state;
  });
  const release = await holdRefresh(page, report);
  await expect(rows).toBeVisible();
  const row = await rows.locator('tbody tr').first().elementHandle();
  const response = page.waitForResponse(endpoint);
  release();
  await (await response).finished();
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  expect(await observed.jsonValue()).toEqual({ loading: false });
  expect(await row.evaluate(el => el.isConnected)).toBe(true);
});

test('更新で行の順序と金額が変わっても検索・並べ替え・選択・スクロールを保つ', async ({ page }) => {
  await openReport(page, securities);
  await page.getByTestId('performance-rows').waitFor();
  await navigate(page, 'assetbalance');
  const updated = structuredClone(securities);
  updated[1].holdings = [holding('特定', 100, 210, -1000)];
  const release = await holdRefresh(page, { ...report, account_rows: updated.reverse() });
  const query = page.getByRole('searchbox');
  await query.fill('架空');
  const header = page.getByRole('columnheader', { name: /評価損益/ });
  await header.getByRole('button').click();
  await expect(header).toHaveAttribute('aria-sort', 'descending');
  const picked = checkbox(page, /架空商事 特定/);
  await picked.check();
  const scroll = await page.locator('main').evaluate(el => {
    el.scrollTop = 400;
    return el.scrollTop;
  });
  expect(scroll).toBeGreaterThan(0);
  release();
  await expect(saleBar(page)).toContainText('21,000');
  await expect(picked).toBeChecked();
  await expect(checkbox(page, /架空商事 NISA/)).not.toBeChecked();
  await expect(query).toHaveValue('架空');
  await expect(header).toHaveAttribute('aria-sort', 'descending');
  expect(await page.locator('main').evaluate(el => el.scrollTop)).toBe(scroll);
});

test('再取得で開いた詳細と絞り込みを保ち、新しい金額を表示する', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openReport(page);
  await page.getByTestId('performance-rows').waitFor();
  await navigate(page, 'assetbalance');
  const updated = structuredClone(report);
  updated.account_rows[1].net_dividends += 300;
  const release = await holdRefresh(page, updated);
  await page.getByRole('searchbox').fill('9902 特定');
  await page.getByTestId('performance-rows').getByRole('button', { name: /架空商事/ }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('−¥500');
  release();
  await expect(dialog).toContainText('−¥200');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('searchbox')).toHaveValue('9902 特定');
});

for (const action of ['取込', '削除']) {
  test(`CSV${action}後は再取得まで古い損益を表示しない`, async ({ page }) => {
    await openReport(page);
    await page.getByTestId('performance-rows').waitFor();
    let saved = action === '取込' ? 0 : 3;
    await mockCsvKindStats(page, { counts: () => ({ dividend: saved }) });
    await navigate(page, 'csv');
    if (action === '取込') {
      await page.route('**/api/v1/dividend-import-validations', route =>
        route.fulfill(json({ total_rows: 3, valid_rows: 3, errors: [], rows: [] })));
      await page.route('**/api/v1/dividend-imports', route => {
        saved = 3;
        return route.fulfill(json({ inserted: saved, skipped: 0, errors: [] }));
      });
      await importCsvFile(page, 'dividend', 'e2e/fixtures/csv/dividend-base.csv');
    } else {
      await page.route('**/api/v1/dividends', route => {
        saved = 0;
        return route.fulfill(json({}));
      });
      await openCsvDelete(page, 'dividend');
      await page.getByRole('dialog').getByRole('button', { name: /件を削除/ }).click();
    }
    await expect(savedCount(page, 'dividend')).toContainText(action === '取込' ? '3件' : '0件');
    await expectInvalidated(page);
  });
}

test('資産管理で現在値が更新されたら古い損益を捨てる', async ({ page }) => {
  let price = 200;
  await mockSession(page);
  await page.route(endpoint, route => route.fulfill(json(report)));
  await page.route('**/api/v1/fund-balances**', route => route.fulfill(json(paginated([]))));
  await page.route('**/api/v1/asset-balances**', route => route.fulfill(json(paginated([{
    id: 'asset-9902', security_code: '9902', security_name: '架空商事', account: '特定',
    shares: 100, average_purchase_price: 210, total_purchase_amount: 21000,
    current_price: price, daily_change: 0, created_at: '2026-06-01T00:00:00Z',
  }]))));
  await page.goto('/assetbalance');
  await expect(page.locator('main')).toContainText('20,000');
  await navigate(page, 'performance');
  await page.getByTestId('performance-rows').waitFor();
  price = 250;
  await navigate(page, 'assetbalance');
  await expect(page.locator('main')).toContainText('25,000');
  const updated = structuredClone(report);
  updated.account_rows[1].holdings = [holding('特定', 100, 250, 4000)];
  const release = await holdRefresh(page, updated);
  await expect(page.getByTestId('performance-rows')).toHaveCount(0);
  release();
  await expect(page.getByTestId('performance-rows')).toContainText('+¥4,000');
});

async function expectLateReportIgnored(page: Page, release: () => void) {
  await expectInvalidated(page);
  const response = page.waitForResponse(endpoint);
  release();
  await (await response).finished();
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await expect(page.getByTestId('performance-rows')).toHaveCount(0);
}

test('残高の取り込み前に始めた損益が後から届いても取り込み後の結果を保つ', async ({ page }) => {
  await mockSession(page);
  let saved = 0;
  await mockCsvKindStats(page, { counts: () => ({ assetbalance: saved }) });
  await page.goto('/csv');
  const release = await holdRefresh(page, report);
  await navigate(page, 'csv');
  await page.route('**/api/v1/asset-balance-import-validations', route =>
    route.fulfill(json({ total_rows: 3, valid_rows: 3, errors: [], rows: [] })));
  await page.route('**/api/v1/asset-balance-imports', route => {
    saved = 3;
    return route.fulfill(json({ inserted: saved, skipped: 0, errors: [] }));
  });
  await importCsvFile(page, 'assetbalance', 'e2e/fixtures/csv/assetbalance-base.csv');
  await expect(savedCount(page, 'assetbalance')).toContainText('3件');
  await expectLateReportIgnored(page, release);
});

test('別タブで利用者が変わったら前の損益を表示しない', async ({ page, context }) => {
  await mockSession(context);
  await page.route(endpoint, route => route.fulfill(json(report)));
  await page.goto('/performance');
  await page.getByTestId('performance-rows').waitFor();
  await navigate(page, 'assetbalance');
  const release = await holdRefresh(page, report);
  await navigate(page, 'assetbalance');
  await mockSession(context, { ...MOCK_USER, id: '00000000-0000-0000-0000-000000000003', name: '別の利用者' });
  const other = await context.newPage();
  await other.goto('/settings');
  await expect(page.getByRole('button', { name: /別の利用者/ })).toBeVisible();
  await expectLateReportIgnored(page, release);
});

test('損益の取得と自動再試行が時間切れになっても再読み込みできる', async ({ page }) => {
  await page.clock.install({ time: 0 });
  await page.clock.pauseAt(60_000);
  await mockSession(page);
  let requests = 0;
  await page.route(endpoint, async route => {
    if (++requests === 3) await route.fulfill(json(report));
  });
  await page.goto('/performance');
  for (const attempt of [1, 2]) {
    await expect.poll(() => requests).toBe(attempt);
    const aborted = page.waitForEvent('requestfailed', request => request.url().endsWith('/security-performance'));
    await page.clock.fastForward(10_000);
    await aborted;
    if (attempt === 1) await page.clock.fastForward(1_000);
  }
  await page.getByRole('button', { name: '再読み込み' }).click();
  await expect(page.getByTestId('performance-rows')).toBeVisible();
  expect(requests).toBe(3);
});

test('初回失敗から再試行でき、日付変更時の再取得が失敗しても一覧を残す', async ({ page }) => {
  await mockSession(page);
  await page.clock.install({ time: new Date('2026-06-10T14:59:30Z') });
  let requests = 0;
  await page.route(endpoint, route =>
    route.fulfill(++requests === 2 ? json(report) : json({}, 400)));
  await page.goto('/performance');
  await page.getByRole('button', { name: '再読み込み' }).click();
  await expect(page.getByTestId('performance-rows')).toBeVisible();
  const refresh = page.waitForResponse(endpoint);
  await page.clock.fastForward(60_000);
  await (await refresh).finished();
  await page.clock.runFor(100);
  await expect(page.getByTestId('performance-rows')).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
});

const yearEndReport = {
  ...report, account_rows: securities,
  next_year_taxable_realized_pnl: 300,
  next_year_taxable_dividends: 200,
};

async function openYearEndSale(page: Page, time: string) {
  await page.clock.install({ time: new Date(time) });
  await mockSession(page);
  await page.route(endpoint, route => route.fulfill(json(yearEndReport)));
  await page.goto('/performance');
  await page.getByRole('checkbox', { name: /架空商事 特定/ }).check();
  return saleBar(page);
}

for (const time of ['2026-12-28T15:30:00', '2026-12-29T09:00:00', '2027-01-01T09:00:00']) {
  test(`${time}に戻った直後から再取得を待たず翌年分の課税額を使う`, async ({ page }) => {
    const summary = await openYearEndSale(page, '2026-12-28T15:29:00+09:00');
    await expect(summary).toContainText('20,203');
    await navigate(page, 'assetbalance');
    await page.clock.setSystemTime(new Date(`${time}+09:00`));
    const stale = await page.evaluateHandle(() => {
      const notes: string[] = [];
      new MutationObserver(() => {
        const note = document.querySelector('[data-testid="performance-tax"]');
        if (note?.textContent && /2026|10,000/.test(note.textContent)) notes.push(note.textContent);
      }).observe(document.body, { childList: true, characterData: true, subtree: true });
      return notes;
    });
    const release = await holdRefresh(page, yearEndReport);
    await page.getByRole('checkbox', { name: /架空商事 特定/ }).check();
    await expect(summary).toContainText('20,101');
    await expect(page.getByTestId('performance-tax')).toContainText('2027');
    expect(await stale.jsonValue()).toEqual([]);
    release();
  });
}

test('再取得を待つ間も大引けと年明けをまたいで選択を保ち、日付変更時に取り直す', async ({ page }) => {
  const summary = await openYearEndSale(page, '2026-12-28T15:29:00+09:00');
  await navigate(page, 'assetbalance');
  const release = await holdRefresh(page, yearEndReport);
  const selected = page.getByRole('checkbox', { name: /架空商事 特定/ });
  await selected.check();
  await expect(summary).toContainText('20,203');
  await page.clock.setSystemTime(new Date('2026-12-28T15:30:00+09:00'));
  await page.clock.runFor(1_100);
  await expect(summary).toContainText('20,101');
  await expect(selected).toBeChecked();
  const refresh = page.waitForResponse(endpoint);
  await page.clock.setSystemTime(new Date('2027-01-01T00:00:00+09:00'));
  await page.clock.runFor(1_100);
  await refresh;
  await expect(summary).toContainText('20,203');
  await expect(selected).toBeChecked();
  release();
});

test('大引けをまたぐと選択した株の受渡年が切り替わる', async ({ page }) => {
  const summary = await openYearEndSale(page, '2026-12-28T15:29:00+09:00');
  await expect(summary).toContainText('20,203');
  const tax = page.getByTestId('performance-tax');
  await expect(tax).toContainText('2026');
  await page.clock.fastForward(60_000);
  await expect(summary).toContainText('20,101');
  await expect(tax).toContainText('2027');
});

test('年末に特定口座の投信を加えると税額と手取りと通算が未確定になる', async ({ page }) => {
  const summary = await openYearEndSale(page, '2026-12-24T12:00:00+09:00');
  await expect(summary).toContainText('20,203');
  await page.getByRole('checkbox', { name: /世界革新/ }).check();
  await expect(summary).toContainText('1,234,520,001');
  await expect(summary.locator('dd:visible').filter({ hasText: '—' })).toHaveCount(3);
});

test('翌年受渡の損失は翌年の確定益と配当分まで還付され、年を添える', async ({ page }) => {
  const summary = await openYearEndSale(page, '2026-12-29T12:00:00+09:00');
  await expect(summary).toContainText('20,101');
  await expect(summary).toContainText('戻る税金(2027年)');
});

test('年が変わると新しい年の集計を取り直す', async ({ page }) => {
  const summary = await openYearEndSale(page, '2026-12-31T23:59:00+09:00');
  await expect(summary).toContainText('20,101');
  const refresh = page.waitForResponse('**/api/v1/security-performance');
  await page.clock.fastForward(60_000);
  await refresh;
  await expect(summary).toContainText('20,203');
  await expect(page.getByRole('checkbox', { name: /架空商事 特定/ })).toBeChecked();
});

const bounds = (item: Locator) => item.evaluate(node => {
  const { top, bottom, height } = node.getBoundingClientRect();
  return { top, bottom, height };
});

test.describe('スマホの損益', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('行の種類を問わず内訳を開閉して同じ行に戻り、内訳の和が通算になる', async ({ page }) => {
    await openReport(page, securities);
    await page.getByRole('button', { name: '条件をクリア' }).filter({ visible: true }).click();
    const rows = page.getByTestId('list-row-button');
    await expect(rows).toHaveCount(securities.length);
    const dialog = page.getByRole('dialog');
    const fundRow = rows.filter({ hasText: fundName });
    for (const close of [
      () => page.keyboard.press('Escape'),
      () => page.mouse.click(2, 2),
      () => page.getByTestId('detail-dialog-close').click(),
    ]) {
      await fundRow.click();
      await expect(dialog).toBeVisible();
      await expect(dialog.getByRole('link')).toHaveCount(0);
      const amounts = await dialog.locator('dd').allTextContents();
      const [unrealized, realized, dividends, total] = amounts.slice(-4).map(text =>
        Number(text.replace(/[¥,+]/g, '').replace('−', '-')));
      expect(total).toBe(unrealized + realized + dividends);
      expect(total).toBe(81002);
      await close();
      await expect(fundRow).toBeFocused();
    }
    for (const [name, value] of [['架空工業', '1,200'], ['架空配当', '200'], ['架空投信', '—']]) {
      const row = rows.filter({ hasText: name });
      await row.click();
      await expect(dialog.locator('dd').last()).toContainText(value);
      await page.keyboard.press('Escape');
      await expect(row).toBeFocused();
    }
  });

  test('詳細から銘柄情報へ進み、戻ったときの検索・並べ替え・選択・位置を保つ', async ({ page }) => {
    await openReport(page, securities);
    await page.getByRole('searchbox').fill('銀行');
    await checkbox(page, /架空銀行3 /).check();
    const row = page.getByTestId('list-row-button').filter({ hasText: '架空銀行15' });
    await row.click();
    const before = await bounds(row);
    await page.getByRole('dialog').getByRole('link').click();
    await expect(page).toHaveURL(/search\?code=9925/);
    await expect(saleBar(page)).toHaveCount(0);
    await page.goBack();
    await expect(page.getByRole('searchbox')).toHaveValue('銀行');
    await expect(checkbox(page, /架空銀行3 /)).toBeChecked();
    await expect(page.getByTestId('list-row-button')).toHaveCount(30);
    await expect.poll(() => bounds(row)).toEqual(before);
  });

  test('試算は下部ナビの直上に出て、選択で高さが変わらず末尾の行も読める', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await openReport(page, securities);
    await checkbox(page, /世界革新/).check();
    const live = saleBar(page);
    await expect(live).toHaveAttribute('aria-live', 'polite');
    await expect(live).toHaveAttribute('aria-atomic', 'true');
    await expect(live).toContainText('1,234,500,001');
    await expect(live).toContainText('戻る税金');
    const initial = await bounds(live);
    expect(initial.bottom).toBe((await bounds(page.getByRole('navigation'))).top);
    await checkbox(page, /架空商事 特定/).check();
    await expect(live).toContainText('選んだ2件');
    expect(await bounds(live)).toEqual(initial);
    const search = page.getByRole('searchbox');
    await search.fill('存在しない');
    await expect(page.getByRole('checkbox')).toHaveCount(0);
    await expect(live).toContainText('選んだ2件');
    await page.getByRole('button', { name: '試算をリセット' }).click();
    await expect(live).toHaveCount(0);
    await search.clear();
    await checkbox(page, /架空銀行0 /).check();
    await expect(live).toContainText('増える税金');
    expect(await bounds(live)).toEqual(initial);
    await page.getByRole('main').evaluate(el => el.scrollTop = el.scrollHeight);
    const last = await bounds(page.getByTestId('list-row-button').last());
    const tax = await bounds(page.getByTestId('performance-tax'));
    expect(last.bottom).toBeLessThanOrEqual(tax.top);
    expect(tax.bottom).toBeLessThanOrEqual(initial.top);
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
    await expect(page.getByRole('main').getByTestId('sale-bar')).toBeVisible();
    await cdp.send('Page.setFontSizes', { fontSizes: { standard: 16 } });
    await expect.poll(() => bounds(live)).toEqual(initial);
  });

  test('文字を倍にしても長い名前と金額が収まり、試算は一覧の下に続く', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
    await openReport(page, securities);
    const fits = async (area: Locator) => {
      expect(await area.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
      expect(await area.locator('.numerals:visible').evaluateAll(items => items.every(item => {
        const rect = item.getBoundingClientRect();
        return rect.left >= 0 && rect.right <= window.innerWidth;
      }))).toBe(true);
    };
    const row = page.getByTestId('list-row-button').filter({ hasText: fundName });
    await fits(row);
    await row.click();
    await fits(page.getByRole('dialog'));
    await page.keyboard.press('Escape');
    await checkbox(page, /世界革新/).check();
    await fits(page.getByTestId('performance-workspace'));
    const result = saleBar(page);
    await fits(result);
    expect((await bounds(result)).top).toBeGreaterThanOrEqual((await bounds(page.getByTestId('performance-rows'))).bottom);
  });

  test('データがないときはどのタブもCSVの取込を案内する', async ({ page }) => {
    await openReport(page, []);
    for (const name of [/すべて/, /国内株式/, /投資信託/]) {
      await page.getByRole('tab', { name }).click();
      await expect(page.getByTestId('performance-workspace').getByRole('link', { name: /CSV/ })).toBeVisible();
      await expect(saleBar(page)).toHaveCount(0);
    }
  });
});
