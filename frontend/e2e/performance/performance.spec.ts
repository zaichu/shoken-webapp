import { checkAmountCell, expectCopied } from '../support/amount-copy';
import type { Locator, Page } from '@playwright/test';
import { crossMidnight, rolloverTests } from '../support/rollover';
import { applyJuneWithoutYear } from '../support/period';
import { expectAmountFits, expectTableFit, listTotal } from '../support/layout';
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

const endpoint = '**/api/v1/security-performance*';
function annual(data: typeof report) {
  return {
    ...data,
    available_years: [2025, 2024],
    selected_year_tax: { year: 2026, realized_pnl: 10000, dividends: 0 },
    account_rows: data.account_rows.map(row => ({
      ...row,
      period: row.gross_sales === null && !row.net_dividends ? undefined : {
        realized_pnl_after_tax: row.gross_sales === null ? null : row.realized_pnl - row.sale_taxes,
        net_dividends: row.net_dividends,
        return_of_capital: row.return_of_capital,
      },
    })),
  };
}
const navigate = (page: Page, path: string) => page.locator(`a[href="/${path}"]:visible`).first().click();
const checkbox = (page: Page, name: RegExp) => page.getByRole('checkbox', { name });
const saleBar = (page: Page) => page.getByTestId('sale-bar');
const lossesButton = (page: Page) => page.getByTestId('select-losses').filter({ visible: true });
const tableRows = (page: Page) => page.getByRole('table').locator('tbody tr');

async function openReport(page: Page, rows = report.account_rows) {
  await page.clock.setFixedTime(new Date('2026-06-10T03:00:00Z'));
  await mockSession(page);
  await page.route(endpoint, route => {
    const query = new URL(route.request().url()).searchParams;
    const data = { ...report, account_rows: rows };
    return route.fulfill(json(query.has('year') ? annual(data) : data));
  });
  await page.goto('/performance');
  await page.getByRole('tab', { name: /すべて/ }).waitFor();
  await page.evaluate(() => document.fonts.ready);
}

const boxes = (items: Locator) => items.evaluateAll((nodes) => nodes.map((node) => {
  const { x, y, width, height } = node.getBoundingClientRect();
  return { x, y, width, height };
}));

test('1024pxで価格と日付の見出しがそろい、8桁の評価損益と確定損益が同じ行に収まる', async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 768 });
  await openReport(page, [
    ...securities,
    {
      ...sold, security_code: '9950', security_name: '架空エレクトロニクス',
      realized_pnl: -12345678, sale_taxes: 0, net_dividends: 120000,
      holdings: [holding('特定', 3500, 20123.45, 31975300)],
    },
  ]);
  const headers = page.getByRole('columnheader');
  await headers.getByRole('button', { name: '評価損益' }).click();
  const [price, date] = await boxes(headers.getByRole('button', { name: /^価格/ }));
  expect(date).toMatchObject({ y: price.y, height: price.height });
  const total = tableRows(page).first().locator('td').last();
  await expect(total).toContainText('12,225,678');
  await expectAmountFits(total.locator('.numerals'));
  await expectTableFit(page);
});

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

test('PCで金額はコピー、余白は詳細、コードは銘柄へ移り、文字選択ではどれも起きない', async ({ page }) => {
  await openReport(page);
  const row = tableRows(page).filter({ hasText: sold.security_name });
  await checkAmountCell(row.getByRole('cell').last(), '1200');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await row.getByRole('link', { name: sold.security_code }).click();
  await expect(page).toHaveURL('/search?code=' + sold.security_code);
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('損益の合計は期間の有無にかかわらず表の金額列と同じ順で、年の税金は末尾に出る', async ({ page }) => {
  await openReport(page);
  const terms = listTotal(page).getByRole('term');
  for (const period of [true, false]) {
    if (!period) await clearPeriod(page);
    for (const tab of [/すべて/, /国内株式/, /投資信託/]) {
      await page.getByRole('tab', { name: tab }).click();
      await expect(terms).toHaveCount(4);
      const labels = await terms.allTextContents();
      await expect(page.getByRole('columnheader')).toContainText(period ? labels.slice(0, 3) : labels);
      await expect(terms.nth(period ? 0 : 1)).toContainText('税引後');
      if (period) {
        await expect(terms.last()).toContainText('年間の税額(特定口座)');
      }
    }
  }
});

test('期間の確定損益には売却のない配当も含め、期間を外すと通算損益をコピーできる', async ({ page }) => {
  await openReport(page);
  const amounts = listTotal(page).getByRole('definition').getByRole('button');
  for (const [index, value] of ['1000', '700', '1700', '2031'].entries()) {
    await expectCopied(amounts.nth(index), value);
  }
  await clearPeriod(page);
  await expect(listTotal(page)).toContainText('通算損益');
  for (const [index, value] of ['-3000', '1000', '700', '-1300'].entries()) {
    await expectCopied(amounts.nth(index), value);
  }
});

test('売却も配当もない期間は確定損益をコピーできず、配当の0円はコピーできる', async ({ page }) => {
  await openReport(page, [nisa]);
  const values = listTotal(page).getByRole('definition');
  await expect(values.nth(2)).toHaveText('—');
  await expect(values.nth(2).getByRole('button')).toHaveCount(0);
  await expectCopied(values.nth(1).getByRole('button'), '0');
});

test('はじめは今年の売却と保有を評価損益の低い順に出し、合計は絞り込んだ行の和になる', async ({ page }) => {
  await openReport(page);
  const rows = tableRows(page);
  const total = listTotal(page);
  await expect(rows).toHaveCount(4);
  await expect(page.getByRole('columnheader', { name: '評価損益' })).toHaveAttribute('aria-sort', 'ascending');
  await expect(total).toContainText('確定損益');
  await expect(total).toContainText('確定損益+¥1,700');
  await expect(total).toContainText('¥2,031');
  await expect(rows.nth(0)).toContainText('NISA成長');
  await expect(rows.nth(1)).toContainText('+¥500');
  await expect(rows.nth(1).getByRole('cell').last()).toContainText('—');
  await expect(rows.nth(1).getByRole('link', { name: specific.security_name })).toHaveAttribute('href', '/search?code=9902');
  await expect(rows.nth(3)).toContainText('価格なし');
  await page.getByRole('columnheader', { name: '確定損益' }).getByRole('button').click();
  await expect(rows.first()).toContainText('架空工業');
  await page.getByRole('searchbox').fill('9902');
  await expect(total).toContainText('+¥500');
  await expect(total).toContainText('確定損益+¥500');
  await expect(total).toContainText('¥2,031');
  await page.getByRole('searchbox').clear();
  await expect(checkbox(page, /架空投信/)).toBeDisabled();
  await page.getByRole('button', { name: '条件をクリア' }).filter({ visible: true }).click();
  await expect(rows).toHaveCount(4);
  await expect(total).toContainText('通算損益');
  await expect(total).not.toContainText('年間の税額(特定口座)');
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

test('タブを変えると候補にない口座だけを外し、検索の文字と保有状況は続ける', async ({ page }) => {
  await openReport(page);
  await page.getByRole('button', { name: /^保有状況 / }).click();
  await page.getByRole('dialog').getByRole('button', { name: '保有中' }).click();
  await page.getByRole('button', { name: '閉じる' }).click();
  await page.getByRole('searchbox').fill('架空');
  await page.getByRole('button', { name: /^口座 / }).click();
  await page.getByRole('dialog', { name: '口座を選ぶ' }).getByRole('button', { name: /NISA/ }).click();
  await page.getByRole('button', { name: '閉じる' }).click();
  await expect(tableRows(page)).toHaveCount(1);
  await page.getByRole('tab', { name: /投資信託/ }).click();
  await expect(tableRows(page)).toHaveCount(1);
  await expect(tableRows(page)).toContainText('架空投信');
  await expect(page.getByRole('searchbox')).toHaveValue('架空');
  await expect(page.getByRole('button', { name: '保有状況 保有中' })).toBeVisible();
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

test('一覧を読み進めた後も矢印キーで戻ったタブが画面内に見える', async ({ page }) => {
  await openReport(page, securities);
  await page.getByTestId('performance-rows').waitFor();
  const all = page.getByRole('tab', { name: /すべて/ });
  await all.focus();
  await page.keyboard.press('PageDown');
  await expect(all).not.toBeInViewport();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tab', { name: /国内株式/ })).toBeFocused();
  await page.keyboard.press('ArrowLeft');
  await expect(all).toBeFocused();
  await expect(all).toBeInViewport();
});

test('タブのクリックと矢印キーで各一覧の続きを表示し、並べ替えたら先頭に戻す', async ({ page }) => {
  await openReport(page, securities);
  const all = page.getByRole('tab', { name: /すべて/ });
  const stock = page.getByRole('tab', { name: /国内株式/ });
  const main = page.getByRole('main');
  const scroll = () => main.evaluate(el => el.scrollTop);
  await page.getByTestId('performance-rows').waitFor();
  await main.evaluate(el => el.scrollTop = 30);
  await stock.click();
  await expect.poll(scroll).toBe(0);
  await main.evaluate(el => el.scrollTop = 400);
  const stockTop = await scroll();
  expect(stockTop).toBeGreaterThan(30);
  await page.keyboard.press('ArrowLeft');
  await expect(all).toBeFocused();
  await expect.poll(scroll).toBe(30);
  await stock.click();
  await expect.poll(scroll).toBe(stockTop);
  await page.getByRole('columnheader', { name: /評価損益/ }).getByRole('button').click();
  await expect.poll(scroll).toBe(0);
  await all.click();
  await expect.poll(scroll).toBe(0);
});

test('別のタブで検索条件や期間が変わったら古い位置を使わない', async ({ page }) => {
  await openReport(page, securities);
  const stock = page.getByRole('tab', { name: /国内株式/ });
  const main = page.getByRole('main');
  const scroll = () => main.evaluate(el => el.scrollTop);
  await page.getByTestId('performance-rows').waitFor();
  for (const change of [
    () => page.getByRole('searchbox').fill('架空銀行'),
    () => clearPeriod(page),
  ]) {
    await stock.click();
    await main.evaluate(el => el.scrollTop = 400);
    expect(await scroll()).toBeGreaterThan(0);
    await page.keyboard.press('ArrowLeft');
    await expect(page.getByRole('tab', { name: /すべて/ })).toBeFocused();
    await main.evaluate(el => el.scrollTop = 30);
    await change();
    await expect.poll(scroll).toBe(0);
    await expect(page.getByTestId('performance-rows')).toBeVisible();
    await stock.click();
    await expect.poll(scroll).toBe(0);
  }
});

async function holdRefresh(page: Page, next: typeof report) {
  const pending = Promise.withResolvers<void>();
  const started = Promise.withResolvers<void>();
  await page.route(endpoint, async route => {
    started.resolve();
    await pending.promise;
    await route.fulfill(json(annual(next)));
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

test('損益の履歴の検索条件は同じ利用者だけに復元する', async ({ page }) => {
  await openReport(page);
  const search = page.getByRole('searchbox');
  await search.fill('9902');
  await page.reload();
  await expect(search).toHaveValue('9902');
  await mockSession(page, { ...MOCK_USER, id: '00000000-0000-0000-0000-000000000003' });
  await page.reload();
  await expect(search).toHaveValue('');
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
  await expect(dialog.locator('dd').nth(-2)).toContainText('+¥500');
  await expect(dialog.locator('dd').last()).toHaveText('—');
  release();
  await expect(dialog.locator('dd').nth(-2)).toContainText('+¥800');
  await expect(dialog.locator('dd').last()).toHaveText('—');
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
      await page.getByRole('dialog').getByRole('button', { name: /削除/ }).click();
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
    const aborted = page.waitForEvent('requestfailed', request => new URL(request.url()).pathname.endsWith('/security-performance'));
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
  await page.route(endpoint, route => route.fulfill(json(annual(yearEndReport))));
  await page.goto('/performance');
  await page.getByRole('checkbox', { name: /架空商事 特定/ }).check();
  return saleBar(page);
}

for (const time of ['2026-12-28T15:30:00', '2026-12-29T09:00:00', '2027-01-01T09:00:00']) {
  test(`${time}に戻った直後から再取得を待たず翌年分の課税額を使う`, async ({ page }) => {
    const summary = await openYearEndSale(page, '2026-12-28T15:29:00+09:00');
    await expect(summary).toContainText('20,203');
    await clearPeriod(page);
    await expect(page.getByRole('button', { name: /期間 2026年/ })).toHaveCount(0);
    await navigate(page, 'assetbalance');
    await page.clock.setSystemTime(new Date(`${time}+09:00`));
    const stale = await page.evaluateHandle(() => {
      const notes: string[] = [];
      new MutationObserver(() => {
        const bar = document.querySelector('[data-testid="sale-bar"]');
        if (bar?.textContent?.includes('20,203')) notes.push(bar.textContent);
      }).observe(document.body, { childList: true, characterData: true, subtree: true });
      return notes;
    });
    const release = await holdRefresh(page, yearEndReport);
    await page.getByRole('checkbox', { name: /架空商事 特定/ }).check();
    await expect(summary).toContainText('20,101');
    if (time.startsWith('2027')) {
      await expect(summary).not.toContainText('戻る税金(2027年)');
    } else {
      await expect(summary).toContainText('戻る税金(2027年)');
    }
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
  const tax = listTotal(page);
  await expect(tax).toContainText('¥2,031');
  await page.clock.fastForward(60_000);
  await expect(summary).toContainText('20,101');
  await expect(tax).toContainText('¥2,031');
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
  const refresh = page.waitForResponse(endpoint);
  await page.clock.fastForward(60_000);
  await refresh;
  await expect(summary).toContainText('20,203');
  await expect(page.getByRole('checkbox', { name: /架空商事 特定/ })).toBeChecked();
});

const bounds = (item: Locator) => item.evaluate(node => {
  const { top, bottom, height } = node.getBoundingClientRect();
  return { top, bottom, height };
});

for (const width of [411, 1280]) {
  test(`試算で選択行が隠れる分だけスクロールする（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await openReport(page, securities);
    const main = page.getByRole('main');
    const check = checkbox(page, /架空銀行15 /);
    const row = page.getByRole(width < 960 ? 'listitem' : 'row').filter({ has: check });
    const scrollTop = () => main.evaluate(el => el.scrollTop);
    for (const gap of [200, 10]) {
      const delta = (await bounds(row)).bottom - (await bounds(main)).bottom + gap;
      await main.evaluate((el, dy) => el.scrollBy(0, dy), delta);
      const before = await scrollTop();
      const bottom = (await bounds(row)).bottom;
      await check.check();
      const top = (await bounds(saleBar(page))).top;
      const hidden = Math.max(0, Math.ceil(bottom - top));
      expect(hidden > 0).toBe(gap === 10);
      await expect.poll(scrollTop).toBe(before + hidden);
      expect((await bounds(row)).bottom).toBeLessThanOrEqual(top);
      await check.uncheck();
      await expect(saleBar(page)).toBeHidden();
    }
  });
}

test.describe('スマホの損益', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('桁数や欠測が混在しても4項目が同じ段に並び、銘柄間で右端と文字サイズがそろう', async ({ page }) => {
    await openReport(page, [specific, unpriced, {
      ...sold, realized_pnl: 1534200, sale_taxes: 0, net_dividends: 531260,
      holdings: [holding('特定', 10000, 1000, -2680000)],
    }]);
    const cards = page.getByTestId('list-row-button');
    await expect(cards).toHaveCount(3);
    const rows = await cards.evaluateAll(nodes => nodes.map(node =>
      Array.from(node.querySelectorAll('dd .numerals'), amount => {
        const { top, right } = amount.getBoundingClientRect();
        return { top, right, size: getComputedStyle(amount).fontSize };
      })));
    for (const row of rows) {
      expect(row).toHaveLength(4);
      expect(row.every(amount => amount.top === row[0].top)).toBe(true);
      expect(row.map(amount => amount.right)).toEqual(rows[0].map(amount => amount.right));
      expect(row.every(amount => amount.size === rows[0][0].size)).toBe(true);
    }
  });

  test('幅を往復しても試算の選択と開いた内訳を保つ', async ({ page }) => {
    await openReport(page, securities);
    const check = checkbox(page, /架空銀行3 /);
    await check.check();
    const cards = page.getByTestId('list-row-button');
    await cards.filter({ hasText: '架空銀行3' }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('架空銀行3');
    const rows = page.getByTestId('performance-rows').locator('tbody tr');
    await expect(rows).toHaveCount(0);
    await page.setViewportSize({ width: 1280, height: 800 });
    await expect(rows.first()).toBeVisible();
    await expect(cards).toHaveCount(0);
    await expect(check).toBeChecked();
    await expect(dialog).toContainText('架空銀行3');
    await page.setViewportSize({ width: 390, height: 844 });
    await expect(cards.first()).toBeVisible();
    await expect(dialog).toContainText('架空銀行3');
    await page.keyboard.press('Escape');
    await expect(check).toBeChecked();
  });

  test('試算をリセットは上下44pxの範囲で押せて試算欄からはみ出さない', async ({ page }) => {
    await openReport(page, securities);
    await lossesButton(page).click();
    const bar = saleBar(page);
    const reset = bar.getByRole('button', { name: '試算をリセット' });
    const { x, y, width, height } = (await boxes(reset))[0];
    const center = { x: x + width / 2, y: y + height / 2 };
    const area = await bounds(bar);
    expect(center.y - 22).toBeGreaterThanOrEqual(area.top);
    expect(center.y + 22).toBeLessThanOrEqual(area.bottom);
    expect(await reset.evaluate((button, { x, y }) =>
      Array.from({ length: 44 }, (_, i) => document.elementFromPoint(x, y - 21.5 + i))
        .filter(hit => button.contains(hit)).length, center)).toBe(44);
    await page.mouse.click(center.x, center.y - 20);
    await expect(bar).toBeHidden();
  });

  test('行の種類を問わず内訳を開閉して同じ行に戻り、内訳の和が通算になる', async ({ page }) => {
    await openReport(page, securities);
    await page.getByRole('button', { name: '条件をクリア' }).filter({ visible: true }).click();
    await expect(listTotal(page)).toContainText('通算損益');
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
    expect(last.bottom).toBeLessThanOrEqual(initial.top);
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

async function clearPeriod(page: Page) {
  await page.getByRole('button', { name: /^期間 / }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: 'すべて' }).click();
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
}

async function chooseYear(page: Page, year: number) {
  await page.getByRole('button', { name: /^期間 / }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: '年', exact: true }).click();
  await dialog.getByRole('combobox', { name: '年', exact: true }).selectOption(String(year));
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
}

for (const width of [360, 390, 1024, 1280]) {
  test(`今日を含まない期間は試算を止め、期間を戻すと非表示の口座も含めて選択を復元する（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await openReport(page);
    const entry = page.getByRole('button', { name: /^(条件・並べ替え$|期間 )/, expanded: false });
    const dialog = page.getByRole('dialog');
    const apply = dialog.getByRole('button', { name: /この期間で絞る|この条件で表示/ });
    const stock = checkbox(page, /架空商事 特定/);
    const other = checkbox(page, /NISA/);
    const list = width < 960 ? page.getByTestId('list-row-button').first() : page.getByRole('table');
    const positions = async () => (await boxes(page.getByRole('searchbox').or(listTotal(page)).or(list)))
      .map(({ x, y }) => ({ x, y }));
    await stock.waitFor();
    const initial = await positions();
    const verifyPast = async () => {
      await expect(stock).toBeDisabled();
      await expect(other).toHaveCount(0);
      await expect(lossesButton(page)).toHaveCount(0);
      await expect(saleBar(page)).toHaveCount(0);
      expect(await positions()).toEqual(initial);
    };
    const verifyRestored = async () => {
      await expect(stock).toBeEnabled();
      await expect(stock).toBeChecked();
      await expect(other).toBeChecked();
      await expect(lossesButton(page)).toBeEnabled();
      await expect(saleBar(page)).toContainText('50,203');
      expect(await positions()).toEqual(initial);
    };
    await lossesButton(page).click();
    await other.check();
    await verifyRestored();
    await entry.click();
    await dialog.getByRole('combobox', { name: '年', exact: true }).selectOption('2025');
    await apply.click();
    await verifyPast();

    await entry.click();
    await dialog.getByRole('button', { name: '範囲' }).click();
    await dialog.getByLabel('開始日').fill('2026-06-01');
    await dialog.getByLabel('終了日').fill('2026-06-10');
    await apply.click();
    await verifyRestored();

    await page.route('**/security-performance?year_month=2026-05', route =>
      route.fulfill(json({ ...annual(report), selected_year_tax: undefined })));
    await entry.click();
    await dialog.getByRole('button', { name: '年月' }).click();
    await dialog.getByRole('combobox', { name: '年', exact: true }).selectOption('2026');
    await dialog.getByRole('combobox', { name: '月', exact: true }).selectOption('05');
    await apply.click();
    await verifyPast();
    if (width < 960) await page.getByRole('button', { name: /期間 .*を解除/ }).click();
    else await clearPeriod(page);
    await verifyRestored();
  });
}

const periodSpinner = (page: Page) => page.getByRole('search').getByRole('status');

async function holdPeriod(page: Page, url = endpoint) {
  const pending = Promise.withResolvers<ReturnType<typeof json>>();
  await page.route(url, async route => route.fulfill(await pending.promise), { times: 1 });
  return pending.resolve;
}

test('期間変更にすぐに応答したら処理中の印を出さない', async ({ page }) => {
  await page.clock.install({ time: 0 });
  await page.clock.pauseAt(60_000);
  await openReport(page);
  const tag = page.getByRole('button', { name: /^期間 2026年/ });
  await tag.waitFor();
  const respond = await holdPeriod(page);
  const started = page.waitForRequest(endpoint);
  await clearPeriod(page);
  await started;
  await expect(periodSpinner(page)).toBeHidden();
  respond(json(report));
  await expect(tag).toHaveCount(0);
  await page.clock.runFor(1000);
  await expect(periodSpinner(page)).toBeHidden();
});

for (const width of [390, 1280]) {
  test(`期間解除の処理中は再操作を受け付けず、同じ位置を押し直しても試算しない（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await openReport(page);
    const tag = page.getByRole('button', { name: /^期間 2026年/ });
    const entry = width === 390 ? page.getByTestId('asset-search-sheet-entry') : page.getByRole('button', { name: /^期間 / });
    await tag.waitFor();
    const respond = await holdPeriod(page);
    let requests = 0;
    page.on('request', request => {
      if (new URL(request.url()).pathname.endsWith('/security-performance')) requests++;
    });
    const [before] = await boxes(tag);
    const repeat = () => page.mouse.click(before.x + before.width * 0.85, before.y + before.height / 2);
    const total = await listTotal(page).innerText();
    if (width === 390) await repeat();
    else await clearPeriod(page);
    await expect(periodSpinner(page)).toBeVisible({ timeout: 1000 });
    await expect(tag).toBeDisabled();
    await expect(entry).toBeDisabled();
    await expect(lossesButton(page)).toBeDisabled();
    expect(await boxes(tag)).toEqual([before]);
    await repeat();
    await entry.click({ force: true });
    await expect(page.getByRole('dialog')).toHaveCount(0);
    expect(await listTotal(page).innerText()).toBe(total);
    respond(json(report));
    await tag.waitFor({ state: 'hidden' });
    await repeat();
    if (width !== 390) {
      await expect(page.getByRole('dialog')).toBeVisible();
      await page.keyboard.press('Escape');
    }
    await expect(periodSpinner(page)).toBeHidden();
    await expect(saleBar(page)).toHaveCount(0);
    await expect(entry).toBeEnabled();
    expect(requests).toBe(1);
    await lossesButton(page).click();
    await expect(saleBar(page)).toBeVisible();
  });
}

test('年の切り替え中は処理中の印を出し、一覧と位置を保って応答後に次の年を選べる', async ({ page }) => {
  await openReport(page);
  const rows = tableRows(page);
  await expect(rows).toHaveCount(4);
  await lossesButton(page).click();
  const previous = await boxes(rows);
  const slow = '**/security-performance?year=2025';
  const respond = await holdPeriod(page, slow);
  const started = page.waitForRequest(slow);
  await chooseYear(page, 2025);
  await started;
  await expect(periodSpinner(page)).toBeVisible({ timeout: 1000 });
  await expect(page.getByRole('button', { name: '期間 2026年' })).toBeDisabled();
  expect(await boxes(rows)).toEqual(previous);
  await expect(listTotal(page)).toContainText('+¥1,700');
  respond(json(annual(report)));
  await expect(page.getByRole('button', { name: '期間 2025年' })).toBeEnabled();
  await expect(periodSpinner(page)).toBeHidden();
  await page.route('**/security-performance?year=2024', route => route.fulfill(json({
    ...report, available_years: [2025, 2024],
    selected_year_tax: { year: 2024, realized_pnl: -300, dividends: 0 },
    account_rows: [
      { ...sold, period: { realized_pnl_after_tax: -300, net_dividends: 0, return_of_capital: 0 } },
      specific, nisa, unpriced,
    ],
  })));
  await chooseYear(page, 2024);
  await expect(rows).toHaveCount(1);
  await expect(listTotal(page)).toContainText('−¥300');
  await expect(listTotal(page)).toContainText('年間の税額(特定口座)¥0');
  await expect(listTotal(page)).not.toContainText('評価損益');
  await expect(rows.first().locator('td').nth(7)).toHaveText('—');
  await expect(lossesButton(page)).toHaveCount(0);
  await expect(saleBar(page)).toHaveCount(0);
  await clearPeriod(page);
  await expect(listTotal(page)).toContainText('−¥1,300');
  await expect(checkbox(page, /架空商事 特定/)).toBeChecked();
  await expect(saleBar(page)).toContainText('20,203');
});

test('スマホで期間解除の処理中は0件の案内からも条件を解除できず、失敗で印が消える', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openReport(page);
  await page.getByRole('searchbox').fill('該当なし');
  const clear = page.getByTestId('filtered-empty-clear').filter({ visible: true });
  await expect(clear).toBeEnabled();
  const respond = await holdPeriod(page);
  await page.getByRole('button', { name: '期間 2026年 を解除' }).click();
  await expect(periodSpinner(page)).toBeVisible({ timeout: 1000 });
  await expect(clear).toBeDisabled();
  respond(json({}, 400));
  await expect(page.getByRole('button', { name: '再読み込み' })).toBeVisible();
  await expect(periodSpinner(page)).toBeHidden();
});

test('異なる期間の取得に失敗したときは以前の合計を表示せず再試行する', async ({ page }) => {
  await openReport(page);
  const respond = await holdPeriod(page, '**/security-performance?year=2025');
  await chooseYear(page, 2025);
  await expect(periodSpinner(page)).toBeVisible({ timeout: 1000 });
  respond(json({}, 400));
  const retry = page.getByRole('button', { name: '再読み込み' });
  await expect(retry).toBeVisible();
  await expect(periodSpinner(page)).toBeHidden();
  await expect(listTotal(page)).toHaveCount(0);
  await retry.click();
  await expect(page.getByRole('button', { name: '期間 2025年' })).toBeVisible();
  await expect(tableRows(page)).toHaveCount(2);
});

test('コード順で投信へ移るとコードの選択肢が消え、既定の並びに戻る', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openReport(page);
  const entry = page.getByTestId('asset-search-sheet-entry');
  const target = page.getByTestId('asset-dialog-sort-target');
  const order = page.getByTestId('asset-dialog-sort-order');
  await entry.click();
  const initial = [await target.inputValue(), await order.inputValue()];
  const count = await target.locator('option').count();
  await target.selectOption('name');
  await expect(order).toHaveValue('asc');
  await target.selectOption('price_date');
  await expect(order).toHaveValue('desc');
  await target.selectOption('code');
  await expect(order).toHaveValue('asc');
  await order.selectOption('desc');
  await page.getByRole('button', { name: 'この条件で表示' }).click();
  await page.getByRole('tab', { name: /投資信託/ }).click();
  await entry.click();
  await expect(target.locator('option')).toHaveCount(count - 1);
  await expect(target.locator('option[value="code"]')).toHaveCount(0);
  await expect(target).toHaveValue(initial[0]);
  await expect(order).toHaveValue(initial[1]);
});

for (const width of [390, 1280]) {
  test(`年だけ外して適用すると最新年の同じ月で損益を取得する（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await openReport(page);
    const june = '**/security-performance?year_month=2026-06';
    await page.route(june, route => route.fulfill(json(annual({ ...report, account_rows: [sold] }))));
    await applyJuneWithoutYear(page);
    await expect(listTotal(page)).toContainText('+¥1,200');
  });
}

test('スマホで年月に絞り、確定損益で並べ替え、条件クリアで全期間に戻す', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openReport(page);
  const entry = page.getByTestId('asset-search-sheet-entry');
  await entry.click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('combobox', { name: '年', exact: true })).toHaveValue('2026');
  await dialog.getByRole('button', { name: '年月' }).click();
  await dialog.getByRole('combobox', { name: '年', exact: true }).selectOption('2025');
  await dialog.getByRole('combobox', { name: '月', exact: true }).selectOption('12');
  await dialog.getByTestId('asset-dialog-sort-target').selectOption({ label: '確定損益' });
  const month = '**/security-performance?year_month=2025-12';
  await page.route(month, route => route.fulfill(json({ ...annual(report), selected_year_tax: undefined })));
  const response = page.waitForResponse(month);
  await dialog.getByRole('button', { name: 'この条件で表示' }).click();
  await response;
  await expect(listTotal(page)).toContainText('年間の税額(特定口座)—');
  await expect(page.getByTestId('list-row-button').first()).toContainText('架空工業');
  await expect(lossesButton(page)).toHaveCount(0);
  await entry.click();
  await dialog.getByRole('button', { name: '条件をクリア' }).click();
  await expect(dialog.getByTestId('asset-dialog-sort-target')).toContainText('通算損益');
  await dialog.getByRole('button', { name: 'この条件で表示' }).click();
  await expect(listTotal(page)).toContainText('−¥1,300');
});

async function mockTransactions(page: Page) {
  const common = {
    id: '00000000-0000-0000-0000-000000000001', account: '特定口座',
    security_code: '9901', security_name: '架空工業', shares: 100,
    settlement_date: '2026-02-03', created_at: '2026-02-03T00:00:00Z',
  };
  await page.route('**/api/v1/domestic-stock-transactions?*', route => route.fulfill(json(paginated([{
    ...common, trade_date: '2026-02-01', asked_price: 210, proceeds: 21000, purchase_price: 198,
    realized_profit_and_loss: 1200, taxes: 200, realized_profit_and_loss_after_tax: 1000,
  }]))));
  await page.route('**/api/v1/dividends?*', route => route.fulfill(json(paginated([
    { ...common, product: '国内株式', unit_price: 2, dividends_before_tax: 200, taxes: 0, net_amount_received: 200 },
    { ...common, id: '00000000-0000-0000-0000-000000000002', security_code: '9902', security_name: '架空商事',
      product: '国内株式', unit_price: 5, dividends_before_tax: 500, taxes: 0, net_amount_received: 500 },
  ]))));
  await page.route('**/api/v1/mutual-fund-transactions?*', route => route.fulfill(json(paginated([{
    ...common, trade_date: '2026-02-01', fund_name: '架空投信', exchange_rate: 1, shares: 10000,
    cancellation_unit_price_yen: 20000, cancellation_amount_yen: 20000, average_acquisition_price_yen: 18000,
    realized_profit_and_loss: 2000, taxes: 406, realized_profit_and_loss_after_tax: 1594,
  }]))));
}

test('損益と取引明細で条件と並べ替えの共通項目が同じ順に並ぶ', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const fields = async () => {
    await page.getByRole('button', { name: '条件・並べ替え' }).click();
    const dialog = page.getByRole('dialog');
    const period = dialog.getByRole('group', { name: '期間', exact: true });
    const account = dialog.getByRole('button', { name: /^口座/ });
    const extra = dialog.getByRole('button', { name: /^保有状況/ }).or(dialog.getByRole('combobox', { name: '商品' }));
    const sort = dialog.getByRole('group', { name: '並べ替え' });
    for (const field of [period, account, extra, sort]) await expect(field).toBeVisible();
    return period.or(account).or(extra).or(sort).evaluateAll(nodes =>
      nodes.map(el => (el.getAttribute('aria-label') ?? el.textContent ?? '').match(/期間|口座|並べ替え|保有状況|商品/)?.[0].replace(/保有状況|商品/, '固有条件')),
    );
  };
  await openReport(page);
  const performance = await fields();
  await mockTransactions(page);
  await page.goto('/receipts');
  expect(await fields()).toEqual(performance);
});

test('同じ年の取引明細と損益で実現損益と配当の税引後合計が一致する', async ({ page }) => {
  await openReport(page, [...report.account_rows, {
    ...unpriced, gross_sales: 20000, realized_pnl: 2000, sale_taxes: 406,
  }]);
  const totals = listTotal(page);
  await expect(totals).toContainText('確定損益+¥3,294');
  const amount = async (cell: Locator) => Number((await cell.innerText()).replace(/[¥,+]/g, ''));
  const realized = await amount(totals.locator('dd').nth(0));
  const dividends = await amount(totals.locator('dd').nth(1));
  expect(await amount(totals.locator('dd').nth(2))).toBe(realized + dividends);
  await mockTransactions(page);
  const receiptNet = async (tab: string) => {
    await page.goto('/receipts?tab=' + tab);
    await chooseYear(page, 2026);
    await expect(page.getByRole('button', { name: '期間 2026年' })).toBeVisible();
    return amount(totals.getByRole('definition').last());
  };
  expect(await receiptNet('stock') + await receiptNet('fund')).toBe(realized);
  expect(await receiptNet('dividend')).toBe(dividends);
});

for (const [realized, dividends, sum] of [
  [650000, 653400, '+¥1,303,400'],
  [123456789, 111111111, '+¥234,567,900'],
] as const) {
  test(`320pxで期間の有無にかかわらず合計${sum}と内訳が同じ文字サイズで収まる`, async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 844 });
    await openReport(page, [{ ...sold, realized_pnl: realized + sold.sale_taxes, net_dividends: dividends }]);
    const total = listTotal(page);
    const figures = total.locator('.numerals:visible');
    for (const period of [true, false]) {
      if (!period) await page.getByRole('button', { name: '期間 2026年 を解除' }).click();
      await expect(total).toContainText(period ? '確定損益' : '通算損益');
      await expect(figures).toHaveCount(4);
      await expect(total).toContainText(sum);
      const sizes = await figures.evaluateAll(nodes => nodes.map(node => getComputedStyle(node).fontSize));
      expect(new Set(sizes).size).toBe(1);
      for (const figure of await figures.all()) await expectAmountFits(figure);
    }
  });
}

for (const [width, unrealized, realized] of [
  [390, 200000000, 0],
  [320, 0, 200000000],
] as const) {
  test(`一部の損益だけ桁が多くても期間の解除・再選択で一覧の先頭が動かない（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await openReport(page, [{
      ...sold, gross_sales: realized + 100000, realized_pnl: realized, sale_taxes: 0, net_dividends: 0,
      holdings: [holding('特定', 30000, 10000, unrealized)],
    }]);
    const first = page.getByTestId('list-row-button').first();
    const top = async () => (await first.boundingBox())!.y;
    await expect(first).toBeVisible();
    const terms = listTotal(page).locator('dt');
    const periodLabel = await terms.first().innerText();
    const initial = await top();
    await page.getByRole('button', { name: /期間 .*を解除/ }).click();
    await expect(listTotal(page)).toContainText('通算損益');
    expect(await terms.allInnerTexts()).toEqual(await first.locator('dt').allInnerTexts());
    expect(await terms.nth(1).innerText()).not.toBe(periodLabel);
    expect(await top()).toBe(initial);

    await page.getByTestId('asset-search-sheet-entry').click();
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('button', { name: '年', exact: true }).click();
    await dialog.getByRole('combobox', { name: '年', exact: true }).selectOption('2026');
    await dialog.getByRole('button', { name: 'この条件で表示' }).click();
    await expect(listTotal(page)).toContainText('確定損益');
    await expect(terms.first()).toHaveText(periodLabel);
    expect(await top()).toBe(initial);
  });
}

test('千円表示で桁数の異なる損益の合計がスマホの幅に収まる', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.addInitScript(() => localStorage.setItem('setting_amount_unit', 'sen'));
  await openReport(page, [{
    ...sold, realized_pnl: 650200, net_dividends: 13004878,
    holdings: [holding('特定', 1000, 1000, 528000)],
  }]);
  await page.getByRole('button', { name: '期間 2026年 を解除' }).click();
  const total = listTotal(page);
  await expect(total).toContainText('通算損益');
  const figures = total.getByRole('button', { name: /円をコピー/ });
  await expect(figures).toHaveCount(4);
  for (const figure of await figures.all()) await expectAmountFits(figure);
});

test('320pxで億単位の金額と税金を重ねずに表示する', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 800 });
  await openReport(page, [fund, { ...sold, realized_pnl: 123456789, net_dividends: 987654321 }]);
  const total = listTotal(page);
  await expect(total).toContainText('¥2,031');
  const figures = await boxes(total.locator('.numerals:visible'));
  expect(figures).toHaveLength(4);
  for (const [i, a] of figures.entries()) {
    expect(a.x).toBeGreaterThanOrEqual(0);
    expect(a.x + a.width).toBeLessThanOrEqual(320);
    for (const b of figures.slice(i + 1)) {
      expect(a.x + a.width <= b.x || b.x + b.width <= a.x ||
        a.y + a.height <= b.y || b.y + b.height <= a.y).toBe(true);
    }
  }
});

test('スマホで逆順の範囲を絞ると正しい順で損益を取得し、欄にも反映する', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openReport(page);
  const entry = page.getByTestId('asset-search-sheet-entry');
  await entry.click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: '範囲' }).click();
  await dialog.getByLabel('開始日').fill('2026-06-10');
  await dialog.getByLabel('終了日').fill('2026-05-01');
  const request = page.waitForRequest(endpoint);
  await dialog.getByTestId('search-dialog-search').click();
  const params = new URL((await request).url()).searchParams;
  expect(params.get('date_from')).toBe('2026-05-01');
  expect(params.get('date_to')).toBe('2026-06-10');
  await expect(page.getByRole('button', { name: /期間 2026年5月1日〜2026年6月10日/ })).toBeVisible();
  await entry.click();
  await expect(dialog.getByLabel('開始日')).toHaveValue('2026-05-01');
  await expect(dialog.getByLabel('終了日')).toHaveValue('2026-06-10');
});

test('履歴に逆順で残っていた範囲も正しい順で損益を再取得する', async ({ page }) => {
  await openReport(page);
  await page.evaluate(() => {
    const state = history.state;
    const saved = JSON.parse(state[2]);
    const period = saved.search.period;
    period.date_all = false;
    period.date_segment = 'Range';
    period.date_inputs.range_start = '2026-06-10';
    period.date_inputs.range_end = '2026-05-01';
    period.query = '2026-06-10..2026-05-01';
    state[2] = JSON.stringify(saved);
    history.replaceState(state, '');
  });
  const request = page.waitForRequest(endpoint);
  await page.reload();
  const params = new URL((await request).url()).searchParams;
  expect(params.get('date_from')).toBe('2026-05-01');
  expect(params.get('date_to')).toBe('2026-06-10');
  await page.getByRole('button', { name: /^期間 / }).click();
  await expect(page.getByLabel('開始日')).toHaveValue('2026-05-01');
  await expect(page.getByLabel('終了日')).toHaveValue('2026-06-10');
});

test('範囲を指定して別画面へ移り、戻ると同じ期間と検索条件で再取得する', async ({ page }) => {
  await openReport(page);
  const range = '**/security-performance?date_from=2026-05-01&date_to=2026-06-10';
  await page.route(range, route => route.fulfill(json({ ...annual(report), selected_year_tax: undefined })));
  await page.getByRole('searchbox').fill('9902');
  await page.getByRole('button', { name: /^期間 / }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: '範囲' }).click();
  await dialog.getByLabel('開始日').fill('2026-05-01');
  await dialog.getByLabel('終了日').fill('2026-06-10');
  await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
  const tag = page.getByRole('button', { name: /期間 2026年5月1日〜2026年6月10日/ });
  await expect(tag).toBeVisible();
  await expect(lossesButton(page)).toBeEnabled();
  await expect(listTotal(page)).toContainText('年間の税額(特定口座)—');
  await expect(listTotal(page)).toContainText('確定損益+¥500');
  await navigate(page, 'assetbalance');
  const response = page.waitForResponse(range);
  await page.goBack();
  await response;
  await expect(tag).toBeVisible();
  await expect(page.getByRole('searchbox')).toHaveValue('9902');
});

rolloverTests(yearEnd => {
  test('初期期間だけが今年に追従し、保有の試算と検索・並べ替えを維持する', async ({ page }) => {
    await mockSession(page);
    const years: string[] = [];
    await page.route(endpoint, route => {
      const year = new URL(route.request().url()).searchParams.get('year')!;
      years.push(year);
      const row = { ...specific, net_dividends: 0 };
      return route.fulfill(json({ ...yearEndReport, available_years: [2026], account_rows: [row] }));
    });
    await page.goto('/performance');
    const period = page.getByRole('button', { name: /期間 \d+年/ });
    await expect(period).toContainText(yearEnd ? '2026' : '2027');
    await page.getByRole('searchbox').fill('9902');
    const header = page.getByRole('columnheader', { name: '評価損益' });
    await header.getByRole('button').click();
    const selected = checkbox(page, /架空商事 特定/);
    await selected.check();
    await crossMidnight(page);
    const verify = async () => {
      await expect(period).toContainText('2027');
      await expect(selected).toBeChecked();
      await expect(saleBar(page)).toBeVisible();
      await expect(page.getByRole('searchbox')).toHaveValue('9902');
      await expect(header).toHaveAttribute('aria-sort', 'descending');
    };
    await verify();
    await expect.poll(() => years.slice(1)).toEqual(['2027']);
    await page.reload();
    await verify();
  });
});

test('年越し後に再読み込みしても手動で指定した年を保つ', async ({ page }) => {
  await page.clock.install({ time: new Date('2026-12-31T23:59:00+09:00') });
  await mockSession(page);
  await page.route(endpoint, route => route.fulfill(json(annual(yearEndReport))));
  await page.goto('/performance');
  await chooseYear(page, 2025);
  const period = page.getByRole('button', { name: /期間 2025年/ });
  await expect(period).toBeVisible();
  const refresh = page.waitForRequest(endpoint);
  await crossMidnight(page);
  expect(new URL((await refresh).url()).searchParams.get('year')).toBe('2025');
  await page.reload();
  await expect(period).toBeVisible();
});

test('手動で今年を選んだ場合は年越し後に指定年を保ち、期間を外すまで試算を止める', async ({ page }) => {
  await page.clock.install({ time: new Date('2026-12-31T23:59:00+09:00') });
  await mockSession(page);
  await page.route(endpoint, route => route.fulfill(json({
    ...annual(yearEndReport), available_years: [2026, 2025], account_rows: [nisa, sold],
  })));
  await page.goto('/performance');
  await chooseYear(page, 2025);
  await expect(page.getByRole('button', { name: /期間 2025年/ })).toBeVisible();
  await chooseYear(page, 2026);
  await checkbox(page, /NISA/).check();
  await expect(saleBar(page)).toBeVisible();
  const refreshed = page.waitForResponse(endpoint);
  await crossMidnight(page);
  await (await refreshed).finished();
  await expect(page.getByRole('button', { name: /期間 2026年/ })).toBeVisible();
  await expect(saleBar(page)).toHaveCount(0);
  await clearPeriod(page);
  await expect(checkbox(page, /NISA/)).toBeChecked();
  await expect(saleBar(page)).toBeVisible();
});
