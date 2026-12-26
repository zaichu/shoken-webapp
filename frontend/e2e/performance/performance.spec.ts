import type { Locator, Page } from '@playwright/test';
import { expect, json, MOCK_USER, mockSession, paginated, test } from '../support/test';
import { importCsvFile, mockCsvKindStats, openCsvDelete, savedCount } from '../support/csv-page';

const report = {
  current_year_taxable_realized_pnl: 10000,
  current_year_taxable_dividends: 0,
  first_trade_date: '2020-12-01',
  first_dividend_date: null,
  securities: [
    {
      kind: 'domestic_stock', security_name: '架空工業', security_code: '9901',
      net_dividends: 200, gross_sales: 21000, realized_pnl: 1200, sale_taxes: 200, holdings: [],
    },
    {
      kind: 'domestic_stock', security_name: '架空商事', security_code: '9902',
      net_dividends: 500, gross_sales: null, realized_pnl: 0, sale_taxes: 0,
      holdings: [
        { account: '特定', shares: 100, market_value: 20000, purchase_amount: 21000, price_as_of: '2026-06-09' },
        { account: 'NISA', shares: 100, market_value: 30000, purchase_amount: 32000, price_as_of: '2026-06-08' },
      ],
    },
    {
      kind: 'mutual_fund', security_name: '架空投信', security_code: null,
      net_dividends: 0, gross_sales: null, realized_pnl: 0, sale_taxes: 0,
      holdings: [{ account: '特定', shares: 10000, market_value: null, purchase_amount: 1_234_567_890, price_as_of: null }],
    },
  ],
};

async function openReport(page: Page, rows = report.securities) {
  await page.clock.setFixedTime(new Date('2026-06-10T03:00:00Z'));
  await mockSession(page);
  await page.route('**/api/v1/security-performance', (route) => route.fulfill(json({ ...report, securities: rows })));
  await page.goto('/performance');
  await page.getByRole('tab', { name: /銘柄ごと/ }).waitFor();
  await page.evaluate(() => document.fonts.ready);
}

for (const width of [1024, 1280, 390]) {
  test(`検索・並べ替え・売却の選択で集計項目や列が動かない（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await openReport(page);
    const query = page.getByRole('searchbox');
    const geometry = async (id: string) => {
      const band = page.getByTestId(id);
      const items = band.locator('.summary-item');
      await items.first().waitFor();
      await expect(band.getByRole('term')).toHaveCount(await items.count());
      return items.evaluateAll((nodes) => nodes.map((node) => {
        const { x, y, width, height } = node.getBoundingClientRect();
        const { fontSize } = getComputedStyle(node.querySelector('dd')!);
        return { x, y, width, height, fontSize };
      }));
    };

    await page.getByTestId('performance-rows').waitFor();
    await page.evaluate(() => document.fonts.ready);
    const headers = page.getByTestId('performance-rows').getByRole('columnheader');
    const columns = () => headers.evaluateAll((nodes) => nodes.map((node) => {
      const { x, width } = node.getBoundingClientRect();
      return { x, width };
    }));
    const beforeSearch = await geometry('performance-summary');
    const beforeColumns = await columns();
    if (width >= 1024) {
      await headers.getByRole('button', { name: '株価の日付' }).click();
      expect(await columns()).toEqual(beforeColumns);
      const [purchase, sales, dividends, market, total] = beforeSearch;
      for (const amount of [purchase, sales, market, total]) {
        expect(amount.width).toBeGreaterThan(dividends.width);
      }
    }
    await query.fill('9901');
    await expect(page.getByTestId('performance-summary')).toContainText('1,200');
    expect(await geometry('performance-summary')).toEqual(beforeSearch);
    expect(await columns()).toEqual(beforeColumns);
    await query.clear();

    await page.getByRole('tab', { name: /もし売ったら/ }).click();
    const beforeSale = await geometry('sale-summary');
    if (width >= 1024) {
      const [sales, pnl, tax, proceeds] = beforeSale;
      expect(sales.width).toBeGreaterThan(pnl.width);
      expect(proceeds.width).toBeGreaterThan(tax.width);
    }
    await page.getByRole('checkbox', { name: /NISA/ }).check();
    await expect(page.getByTestId('sale-summary')).toContainText('30,000');
    expect(await geometry('sale-summary')).toEqual(beforeSale);
    await page.getByRole('button', { name: /損の出ている/ }).click();
    await expect(page.getByTestId('sale-summary')).toContainText('20,203');
    expect(await geometry('sale-summary')).toEqual(beforeSale);
  });
}

test('銘柄別の並べ替えと絞り込み、保有株への移動', async ({ page }) => {
  await openReport(page);
  const rows = page.getByRole('table').locator('tbody tr');
  await expect(rows.first()).toContainText('架空工業');
  await expect(page.getByTestId('performance-summary')).toContainText('6/8');
  await expect(rows.first()).toContainText('19,800');
  await expect(rows.first()).toContainText('20,800');
  await page.getByRole('button', { name: /トータル損益/ }).click();
  await expect(rows.first()).toContainText('架空商事');
  await page.getByRole('button', { name: '売却済み' }).click();
  await expect(rows).toHaveCount(1);
  await expect(page.getByTestId('performance-summary')).toContainText('1,200');
  await page.getByRole('button', { name: '保有中' }).click();
  await page.getByPlaceholder(/銘柄名/).filter({ visible: true }).fill('9902');
  await expect(rows).toHaveCount(1);
  await expect(rows.getByRole('link')).toHaveAttribute('href', '/search?code=9902');
});

test('日付なしの価格が混ざる合計は日付を出さず、絞り込むと戻る', async ({ page }) => {
  const undated = {
    ...report.securities[2],
    holdings: [{ ...report.securities[2].holdings[0], market_value: 40000, price_as_of: null }],
  };
  await openReport(page, [report.securities[1], undated]);
  const summary = page.getByTestId('performance-summary');
  await expect(summary).toContainText('90,000');
  await expect(summary).not.toContainText('6/8');
  await page.getByRole('searchbox').fill('9902');
  await expect(summary).toContainText('6/8');
});

test('損失の一括選択と手動選択、解除', async ({ page }) => {
  await openReport(page);
  await page.getByRole('tab', { name: 'もし売ったら' }).click();
  const summary = page.getByTestId('sale-summary').filter({ visible: true });
  const specific = page.getByRole('checkbox', { name: /架空商事 特定/ });
  const nisa = page.getByRole('checkbox', { name: /NISA/ });
  await expect(page.getByRole('checkbox', { name: /架空投信/ })).toBeDisabled();
  await page.getByRole('button', { name: /損の出ている/ }).click();
  await expect(specific).toBeChecked();
  await expect(summary).toContainText('6/9');
  await expect(nisa).not.toBeChecked();
  await expect(summary).toContainText('20,203');
  await page.getByRole('columnheader', { name: /評価額/ }).getByRole('button').click();
  await expect(specific).toBeChecked();
  await expect(nisa).not.toBeChecked();
  await expect(summary).toContainText('20,203');
  await nisa.check();
  await expect(summary).toContainText('50,203');
  await expect(summary).toContainText('6/8');
  await page.getByRole('button', { name: '選択を外す' }).click();
  await expect(specific).not.toBeChecked();
  await expect(nisa).not.toBeChecked();
  await expect(summary).not.toContainText('50,203');
});

test('売却試算の検索で隠れた保有も選択と合計に含める', async ({ page }) => {
  await openReport(page);
  await page.getByRole('tab', { name: 'もし売ったら' }).click();
  const query = page.getByRole('searchbox');
  const summary = page.getByTestId('sale-summary').filter({ visible: true });
  const specific = page.getByRole('checkbox', { name: /架空商事 特定/ });
  const nisa = page.getByRole('checkbox', { name: /NISA/ });
  await nisa.check();
  await query.fill('投信');
  await expect(nisa).toBeHidden();
  await expect(summary).toContainText('30,000');
  await query.fill('9902');
  await expect(nisa).toBeChecked();

  await query.fill('投信');
  await page.getByRole('button', { name: /損の出ている/ }).click();
  await expect(summary).toContainText('20,203');
  await page.getByRole('button', { name: '選択を外す' }).click();
  await query.clear();
  await expect(specific).not.toBeChecked();
  await expect(nisa).not.toBeChecked();
  await expect(summary).not.toContainText('20,203');
});

const fundName = '架空・世界革新テクノロジー株式インデックスファンド＜購入・換金手数料なし＞';
const fund = {
  ...report.securities[2], security_name: fundName, gross_sales: 500000,
  realized_pnl: 90000.4, sale_taxes: 9000, net_dividends: 15000.6,
  return_of_capital: 0,
  holdings: [{
    account: '特定', shares: 1000000000, market_value: 1234500000.5,
    purchase_amount: 1234515000, price_as_of: '2026-06-09',
  }],
};
const securities = [
  ...report.securities, fund,
  { ...report.securities[0], security_name: '架空配当', security_code: null, gross_sales: null,
    realized_pnl: 0, sale_taxes: 0 },
  ...Array.from({ length: 30 }, (_, i) => ({
    ...report.securities[1], security_name: `架空銀行${i}`, security_code: String(9910 + i),
    holdings: [{ ...report.securities[1].holdings[0], market_value: 26000 + i }],
  })),
];

const endpoint = '**/api/v1/security-performance';
const navigate = (page: Page, path: string) => page.locator(`a[href="/${path}"]:visible`).first().click();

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
  const release = await holdRefresh(page, { ...report, securities: [] });
  await expect(page.getByTestId('performance-rows')).toHaveCount(0);
  release();
  await expect(page.getByRole('tabpanel').getByRole('link', { name: /CSV/ })).toBeVisible();
}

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

test('更新で保有の順序と金額が変わっても検索・並べ替え・選択・スクロールを保つ', async ({ page }) => {
  await openReport(page, securities);
  await page.getByTestId('performance-rows').waitFor();
  await navigate(page, 'assetbalance');
  const updated = structuredClone(securities);
  updated[1].holdings[0].market_value = 21000;
  updated[1].holdings.reverse();
  const release = await holdRefresh(page, { ...report, securities: updated.reverse() });
  await page.getByRole('tab', { name: /もし売ったら/ }).click();
  const query = page.getByRole('searchbox');
  await query.fill('架空');
  const header = page.getByRole('columnheader', { name: /評価額/ });
  await header.getByRole('button').click();
  await expect(header).toHaveAttribute('aria-sort', 'descending');
  const specific = page.getByRole('checkbox', { name: /架空商事 特定/ });
  await specific.check();
  const scroll = await page.locator('main').evaluate(el => {
    el.scrollTop = 400;
    return el.scrollTop;
  });
  expect(scroll).toBeGreaterThan(0);
  release();
  await expect(page.getByTestId('sale-summary').filter({ visible: true })).toContainText('21,000');
  await expect(specific).toBeChecked();
  await expect(page.getByRole('checkbox', { name: /架空商事 NISA/ })).not.toBeChecked();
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
  updated.securities[0].net_dividends += 300;
  const release = await holdRefresh(page, updated);
  await page.getByRole('searchbox').fill('9901');
  await page.getByTestId('performance-rows').getByRole('button', { name: /架空工業/ }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('1,200');
  release();
  await expect(dialog).toContainText('1,500');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('searchbox')).toHaveValue('9901');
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
  updated.securities[1].holdings[0].market_value = 25000;
  const release = await holdRefresh(page, updated);
  await expect(page.getByTestId('performance-rows')).toHaveCount(0);
  release();
  await expect(page.getByTestId('performance-rows')).toContainText('55,000');
});

test('別タブで利用者が変わったら前の損益を表示しない', async ({ page, context }) => {
  await mockSession(context);
  await page.route(endpoint, route => route.fulfill(json(report)));
  await page.goto('/performance');
  await page.getByTestId('performance-rows').waitFor();
  await navigate(page, 'assetbalance');
  await mockSession(context, { ...MOCK_USER, id: '00000000-0000-0000-0000-000000000003', name: '別の利用者' });
  const other = await context.newPage();
  await other.goto('/settings');
  await expect(page.getByRole('button', { name: /別の利用者/ })).toBeVisible();
  await expectInvalidated(page);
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
  ...report, securities,
  next_year_taxable_realized_pnl: 300,
  next_year_taxable_dividends: 200,
};

async function openYearEndSale(page: Page, time: string) {
  await page.clock.install({ time: new Date(time) });
  await mockSession(page);
  await page.route(endpoint, route => route.fulfill(json(yearEndReport)));
  await page.goto('/performance?tab=sale');
  await page.getByRole('checkbox', { name: /架空商事 特定/ }).check();
  return page.getByTestId('sale-summary').filter({ visible: true });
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
        const note = document.querySelector('#panel-sale [data-testid="page-skeleton-note-text"]');
        if (note?.textContent && /2026|10,000/.test(note.textContent)) notes.push(note.textContent);
      }).observe(document.body, { childList: true, characterData: true, subtree: true });
      return notes;
    });
    const release = await holdRefresh(page, yearEndReport);
    await page.getByRole('tab', { name: /もし売ったら/ }).click();
    await page.getByRole('checkbox', { name: /架空商事 特定/ }).check();
    await expect(summary).toContainText('20,101');
    await expect(page.getByTestId('page-skeleton-note-text').filter({ visible: true })).toContainText('2027');
    expect(await stale.jsonValue()).toEqual([]);
    release();
  });
}

test('再取得を待つ間も大引けと年明けをまたいで選択を保ち、日付変更時に取り直す', async ({ page }) => {
  const summary = await openYearEndSale(page, '2026-12-28T15:29:00+09:00');
  await navigate(page, 'assetbalance');
  const release = await holdRefresh(page, yearEndReport);
  await page.getByRole('tab', { name: /もし売ったら/ }).click();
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
  const base = page.getByTestId('page-skeleton-note-text').filter({ visible: true });
  await expect(base).toContainText('2026');
  await page.clock.fastForward(60_000);
  await expect(summary).toContainText('20,101');
  await expect(base).toContainText('2027');
});

test('年末に特定口座の投信を加えると税額と手取りだけが未確定になる', async ({ page }) => {
  const summary = await openYearEndSale(page, '2026-12-24T12:00:00+09:00');
  await expect(summary).toContainText('20,203');
  await page.getByRole('checkbox', { name: /世界革新/ }).check();
  await expect(summary).toContainText('1,234,520,001');
  await expect(summary.locator('dd:visible').filter({ hasText: '—' })).toHaveCount(2);
});

test('翌年受渡の損失は翌年の確定益と配当分まで還付される', async ({ page }) => {
  const summary = await openYearEndSale(page, '2026-12-29T12:00:00+09:00');
  await expect(summary).toContainText('20,101');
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

  test('3件が見え、行の種類を問わず内訳を開閉して同じ行に戻る', async ({ page }) => {
    await openReport(page, securities);
    const list = page.getByTestId('performance-rows');
    const rows = list.getByRole('button');
    await expect(rows).toHaveCount(securities.length);
    expect((await bounds(rows.nth(2))).bottom).toBeLessThanOrEqual((await bounds(page.getByRole('main'))).bottom);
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
      const [cost, sales, dividends, market, total] = amounts.map(text =>
        Number(text.replace(/[¥,]/g, '').replace('−', '-')));
      expect(total).toEqual(sales + dividends + market - cost);
      expect(total).toBe(81002);
      await expect(dialog.locator('dt').nth(3)).toContainText('6/9');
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

  test('詳細から銘柄情報へ進み、戻ったときの一覧位置を保つ', async ({ page }) => {
    await openReport(page, securities);
    await page.getByRole('searchbox').fill('銀行');
    await page.getByRole('button', { name: '保有中' }).click();
    const row = page.getByTestId('performance-rows').getByRole('button', { name: /架空銀行15/ });
    await row.click();
    const before = await bounds(row);
    await page.getByRole('dialog').getByRole('link').click();
    await expect(page).toHaveURL(/search\?code=9925/);
    await page.goBack();
    await expect(page.getByRole('searchbox')).toHaveValue('銀行');
    await expect(page.getByRole('button', { name: '保有中' })).toHaveAttribute('aria-pressed', 'true');
    await expect.poll(() => bounds(row)).toEqual(before);
  });

  test('選択・税額・検索で結果が動かず、末尾の保有と税金も読める', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await openReport(page, securities);
    await page.getByRole('tab', { name: /もし売ったら/ }).click();
    const live = page.locator('[aria-live="polite"]:visible').filter({ has: page.getByTestId('sale-summary') });
    await expect(live).toHaveCount(1);
    await expect(live).toHaveAttribute('aria-atomic', 'true');
    const initial = await bounds(live);
    expect(initial.bottom).toBe((await bounds(page.getByRole('navigation'))).top);
    const check = async (count: number) => {
      await expect(live).toContainText(`${count}件選択`);
      expect(await bounds(live)).toEqual(initial);
    };
    await check(0);
    await page.getByRole('checkbox', { name: /世界革新/ }).check();
    await check(1);
    await expect(live).toContainText('1,234,500,001');
    await expect(live).toContainText('戻る税金');
    await page.getByRole('checkbox', { name: /架空商事 特定/ }).check();
    await check(2);
    const search = page.getByRole('searchbox');
    await search.fill('存在しない');
    await expect(page.getByRole('checkbox')).toHaveCount(0);
    await check(2);
    await page.getByRole('button', { name: '選択解除' }).click();
    await check(0);
    await search.clear();
    await page.getByRole('checkbox', { name: /架空銀行0 / }).check();
    await expect(live).toContainText('増える税金');
    await check(1);
    await page.getByRole('main').evaluate(el => el.scrollTop = el.scrollHeight);
    const last = await bounds(page.getByTestId('sale-rows').getByRole('listitem').last());
    const tax = await bounds(page.getByTestId('page-skeleton-note-text'));
    expect(last.top).toBeGreaterThanOrEqual(0);
    expect(last.bottom).toBeLessThanOrEqual(tax.top);
    expect(tax.bottom).toBeLessThanOrEqual(initial.top);
    await check(1);
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
    await expect(page.getByRole('main').getByTestId('sale-summary')).toBeVisible();
    await cdp.send('Page.setFontSizes', { fontSizes: { standard: 16 } });
    await expect.poll(() => bounds(live)).toEqual(initial);
    await page.getByRole('tab', { name: /銘柄ごと/ }).click();
    await expect(live).toHaveCount(0);
  });

  test('文字を倍にしても長い名前と金額が収まり、結果は一覧の下に続く', async ({ page }) => {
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
    const row = page.getByTestId('performance-rows').getByRole('button', { name: /世界革新/ });
    await fits(row);
    await row.click();
    await fits(page.getByRole('dialog'));
    await page.keyboard.press('Escape');
    await page.getByRole('tab', { name: /もし売ったら/ }).click();
    const item = page.getByRole('listitem').filter({ hasText: fundName });
    await item.getByRole('checkbox').check();
    await fits(item);
    const result = page.getByTestId('sale-summary');
    await fits(result);
    expect((await bounds(result)).top).toBeGreaterThanOrEqual((await bounds(page.getByTestId('sale-rows'))).bottom);
  });

  test('データがないときはどちらのタブも試算を表示しない', async ({ page }) => {
    await openReport(page, []);
    for (const name of [/銘柄ごと/, /もし売ったら/]) {
      await page.getByRole('tab', { name }).click();
      await expect(page.getByRole('tabpanel').getByRole('link', { name: /CSV/ })).toBeVisible();
      await expect(page.getByTestId('sale-summary')).toHaveCount(0);
    }
  });
});
