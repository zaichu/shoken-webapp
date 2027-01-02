import type { Locator, Page } from '@playwright/test';
import { crossMidnight, rolloverTests } from '../support/rollover';
import { expect, test, json, paginated, mockSession } from '../support/test';
import { expectAmountFits, listTotal } from '../support/layout';
import { expectCopied } from '../support/amount-copy';

const jst = new Date(Date.now() + 9 * 3600_000);
const THIS_YEAR = jst.getUTCFullYear();
const LAST_YEAR = THIS_YEAR - 1;

const STOCKS = [
  {
    id: 'asset-balance-1',
    security_code: '9904',
    security_name: '架空自動車',
    shares: 100,
    average_purchase_price: 2500,
    total_purchase_amount: 250000,
    current_price: 2600,
    daily_change: 50,
    price_as_of: `${THIS_YEAR}-01-10`,
    created_at: `${THIS_YEAR}-01-01T00:00:00Z`,
  },
  {
    id: 'asset-balance-2',
    security_code: '9914',
    security_name: '架空エレクトロニクス',
    shares: 50,
    average_purchase_price: 3000,
    total_purchase_amount: 150000,
    current_price: 2000,
    daily_change: -20,
    price_as_of: `${THIS_YEAR}-01-10`,
    created_at: `${THIS_YEAR}-01-01T00:00:00Z`,
  },
];

const STOCK_SUMMARY = {
  total_purchase_amount: 400000,
  total_market_value: 360000,
  total_daily_change: 30,
  priced_purchase_amount: 400000,
  priced_market_value: 360000,
};

const FUNDS = [
  {
    id: 'fund-balance-1',
    fund_name: '架空投資信託グローバル株式ファンド',
    dividends_course: null,
    account: '特定',
    shares: 1000000,
    average_purchase_price: 10000,
    total_purchase_amount: 250000,
    base_price: 12000,
    base_price_day_change: null,
    base_price_month_change: null,
    market_value: 300000,
    profit_loss: 50000,
    profit_loss_rate: 20,
    total_return: null,
    price_as_of: `${THIS_YEAR}-01-10`,
    created_at: `${THIS_YEAR}-01-01T00:00:00Z`,
  },
];

const FUND_SUMMARY = {
  priced_purchase_amount: 250000,
  total_purchase_amount: 250000,
  total_market_value: 300000,
  total_daily_change: 0,
};

function dividend(id: string, settlementDate: string, net: number, name: string) {
  return {
    id,
    settlement_date: settlementDate,
    product: '国内株式',
    account: '特定',
    security_code: '9904',
    security_name: name,
    unit_price: 1,
    shares: 1,
    dividends_before_tax: net * 1.25,
    taxes: net * 0.25,
    net_amount_received: net,
    created_at: `${THIS_YEAR}-01-01T00:00:00Z`,
  };
}

const CURRENT_DIVIDENDS = [
  dividend('div-c1', `${THIS_YEAR}-03-10`, 12000, '架空自動車'),
  dividend('div-c2', `${THIS_YEAR}-06-15`, 8000, '架空エレクトロニクス'),
];
const PREVIOUS_DIVIDENDS = [
  dividend('div-p1', `${LAST_YEAR}-03-10`, 5000, '架空自動車'),
  dividend('div-p2', `${LAST_YEAR}-11-20`, 9000, '架空自動車'),
];
const RECENT_DIVIDENDS = Array.from({ length: 6 }, (_, i) =>
  dividend(`div-r${i}`, `${THIS_YEAR}-06-${String(20 - i).padStart(2, '0')}`, 1000 * (i + 1), `架空銘柄${i}`),
);

const ESTIMATES = {
  items: [
    { security_code: '9904', dividend_per_share: 50, status: 'ok' },
    { security_code: '9914', dividend_per_share: 0, status: 'zero' },
  ],
};

async function setupHomeMocks(page: Page) {
  await mockSession(page);

  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(STOCKS, { summary: STOCK_SUMMARY }))),
  );

  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(FUNDS, { summary: FUND_SUMMARY }))),
  );

  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) => {
    const url = new URL(route.request().url());
    const year = url.searchParams.get('year');
    const perPage = Number(url.searchParams.get('per_page') ?? '0');
    const rows =
      year === String(THIS_YEAR)
        ? CURRENT_DIVIDENDS
        : year === String(LAST_YEAR)
          ? PREVIOUS_DIVIDENDS
          : RECENT_DIVIDENDS;
    // 直近入金の取得は件数指定だけで year を付けない。per_page だけ効かせる
    return route.fulfill(json(paginated(perPage > 0 ? rows.slice(0, perPage) : rows)));
  });

  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json(ESTIMATES)),
  );
}

test('文字拡大時も配当グラフの月の数字が重ならない', async ({ page }) => {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
  await page.clock.setFixedTime(new Date(THIS_YEAR, 11, 15, 12));
  await setupHomeMocks(page);
  await page.goto('/');
  const labels = page.getByTestId('home-dividend-card').locator('.home-chart-month-label');
  await expect(labels).toHaveCount(12);
  for (const width of [360, 390]) {
    await page.setViewportSize({ width, height: 844 });
    const overlap = await labels.evaluateAll(nodes => {
      const boxes = nodes.map(node => {
        const range = document.createRange();
        range.selectNodeContents(node);
        return range.getBoundingClientRect();
      });
      return boxes.some((a, i) => boxes.slice(i + 1).some(b =>
        a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom,
      ));
    });
    expect(overlap).toBe(false);
  }
});

test('文字拡大時も今年と前年の配当の凡例がグラフに収まる', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 844 });
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
  await page.clock.setFixedTime(new Date(THIS_YEAR, 11, 15, 12));
  await setupHomeMocks(page);
  await page.goto('/');
  await expectAmountFits(page.locator('.home-cum-summary-current'));
  await expectAmountFits(page.locator('.home-cum-summary-previous'));
  const slider = page.getByRole('slider');
  await slider.press('ArrowLeft');
  await expect(slider).toHaveAttribute('aria-valuenow', '11');
  expect(await page.getByRole('main').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
});

test('フォーカスによる自動スクロールは直後の月選択を消さず、次のスクロールで閉じる', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 844 });
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
  await page.clock.setFixedTime(new Date(THIS_YEAR, 11, 15, 12));
  await setupHomeMocks(page);
  await page.goto('/');
  await expect(page.getByTestId('home-overview')).toHaveAttribute('aria-busy', 'false');
  const slider = page.getByRole('slider');
  await slider.evaluate((element: HTMLElement) => {
    const scrolled = new Promise<void>((resolve) => {
      document.addEventListener('scroll', () => resolve(), { capture: true, once: true });
    });
    element.focus();
    element.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true, cancelable: true }));
    return scrolled;
  });
  expect(await slider.getAttribute('aria-valuenow')).toBe('11');
  const card = page.getByTestId('home-dividend-card');
  await expectTipVisible(card, true);
  await page.locator('#main-content').evaluate((main) => { main.scrollTop = 0; });
  await expectTipVisible(card, false);
});

async function holdEstimates(page: Page) {
  const estimates = Promise.withResolvers<void>();
  await page.route('**/api/v1/dividend-per-share-estimates**', async (route) => {
    await estimates.promise;
    await route.fulfill(json(ESTIMATES));
  });
  return estimates.resolve;
}

test('配当予想が後から届いても選択中の月と吹き出しを保つ', async ({ page }) => {
  await page.clock.setFixedTime(new Date(THIS_YEAR, 11, 15, 12));
  await setupHomeMocks(page);
  const releaseEstimates = await holdEstimates(page);
  await page.goto('/');
  const card = page.getByTestId('home-dividend-card');
  const slider = card.getByRole('slider');
  await slider.press('ArrowLeft');
  await expect(slider).toHaveAttribute('aria-valuenow', '11');
  await expectTipVisible(card, true);
  const plot = await slider.elementHandle();
  releaseEstimates();
  await expect(page.getByTestId('home-overview')).toContainText('¥5,000');
  await expect(slider).toHaveAttribute('aria-valuenow', '11');
  await expectTipVisible(card, true);
  await expect(slider).toBeFocused();
  expect(await slider.evaluate((element, original) => element === original, plot)).toBe(true);
});

test('配当予想の取得中に年が変わったら前年の選択を消す', async ({ page }) => {
  await page.clock.setFixedTime(new Date(`${THIS_YEAR}-12-31T23:59:00+09:00`));
  await setupHomeMocks(page);
  const releaseEstimates = await holdEstimates(page);
  await page.goto('/');
  const slider = page.getByRole('slider');
  await slider.press('ArrowLeft');
  await expect(slider).toHaveAttribute('aria-valuenow', '11');
  await page.clock.setFixedTime(new Date(`${THIS_YEAR + 1}-01-01T00:01:00+09:00`));
  releaseEstimates();
  await expect(slider).toHaveAttribute('aria-valuemax', '1');
  await expect(slider).toHaveAttribute('aria-valuenow', '1');
  await expectTipVisible(page.getByTestId('home-dividend-card'), false);
});

test('別の利用者に切り替わったら配当の選択を消す', async ({ page }) => {
  await page.clock.setFixedTime(new Date(THIS_YEAR, 11, 15, 12));
  await setupHomeMocks(page);
  await page.goto('/');
  const slider = page.getByRole('slider');
  await slider.press('ArrowLeft');
  await expect(slider).toHaveAttribute('aria-valuenow', '11');
  const id = '00000000-0000-0000-0000-000000000003';
  await mockSession(page, { id, name: '別の利用者', email: 'other@example.com' });
  await page.evaluate((id) => new BroadcastChannel('shoken_session').postMessage(`login:${id}`), id);
  await expect(page.getByRole('button', { name: /別の利用者/ })).toBeVisible();
  await expect(slider).toHaveAttribute('aria-valuenow', '12');
  await expectTipVisible(page.getByTestId('home-dividend-card'), false);
});

test('ホームの今年と最近で配当明細に引き継ぐ期間が変わる', async ({ page }) => {
  await page.clock.setFixedTime(new Date(THIS_YEAR, 11, 15, 12));
  await setupHomeMocks(page);
  const rows = [
    dividend('this', `${THIS_YEAR}-03-01`, 1000, '架空自動車'),
    dividend('last', `${LAST_YEAR}-03-01`, 2000, '架空商事'),
  ];
  await page.route('**/api/v1/dividends*', route => {
    const year = new URL(route.request().url()).searchParams.get('year');
    return route.fulfill(json(paginated(rows.filter(row => !year || row.settlement_date.startsWith(year)))));
  });
  await page.goto('/');
  await page.getByTestId('home-dividend-card').getByRole('link').click();
  const table = page.getByRole('table');
  await expect(table).toContainText('架空自動車');
  await expect(table).not.toContainText('架空商事');
  await page.getByRole('button', { name: '条件をクリア' }).click();
  await page.reload();
  await expect(table).toContainText('架空商事');
  await page.getByRole('searchbox').fill('架空商事');
  await page.goBack();
  await page.getByTestId('home-dividend-card').getByRole('link').click();
  await expect(page.getByRole('searchbox')).toHaveValue('');
  await expect(table).toContainText('架空自動車');
  await expect(table).not.toContainText('架空商事');
  await page.goBack();
  await page.getByTestId('home-recent-card').getByRole('link').click();
  await expect(table).toContainText('架空自動車');
  await expect(table).toContainText('架空商事');
});

test('ホーム再訪時の配当再取得で選択中の月の金額だけが更新される', async ({ page }) => {
  await page.clock.setFixedTime(new Date(THIS_YEAR, 11, 15, 12));
  await setupHomeMocks(page);
  await page.goto('/');
  const card = page.getByTestId('home-dividend-card');
  await expect(card).toContainText('¥20,000');
  await card.getByRole('link').click();
  await expect(page).toHaveURL(/\/receipts/);
  const refresh = Promise.withResolvers<void>();
  await page.route('**/api/v1/dividends?**', async (route) => {
    if (new URL(route.request().url()).searchParams.get('year') !== String(THIS_YEAR)) {
      return route.fallback();
    }
    await refresh.promise;
    const extra = dividend('div-c3', `${THIS_YEAR}-11-10`, 3000, '架空自動車');
    await route.fulfill(json(paginated([...CURRENT_DIVIDENDS, extra])));
  });
  await page.goBack();
  const slider = card.getByRole('slider');
  await slider.press('ArrowLeft');
  const tip = card.locator('.home-cum-tip');
  await expect(tip).toContainText('¥20,000');
  refresh.resolve();
  await expect(card).toContainText('¥23,000');
  await expect(slider).toHaveAttribute('aria-valuenow', '11');
  await expect(slider).toHaveAttribute('aria-valuetext', /3,000.*23,000/);
  await expectTipVisible(card, true);
  await expect(tip).toContainText('¥3,000');
  await expect(tip).toContainText('¥23,000');
  await expect(slider).toBeFocused();
  await page.keyboard.press('ArrowLeft');
  await expect(slider).toHaveAttribute('aria-valuenow', '10');
});

test('最近の配当入金と取引明細で商品ごとの詳細項目と値が一致する', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await setupHomeMocks(page);
  const rows = [
    { ...RECENT_DIVIDENDS[0], product: '投資信託', unit_price: 12.5, shares: 1_000_000 },
    { ...RECENT_DIVIDENDS[1], product: '国内株式', unit_price: 3.125, shares: 800 },
    { ...RECENT_DIVIDENDS[2], product: 'その他', unit_price: 0 },
  ];
  await page.route('**/api/v1/dividends?**', route => route.fulfill(json(paginated(rows))));
  const details = async (button: string, name: string) => {
    await page.getByTestId(button).filter({ hasText: name }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible();
    const fields = await dialog.locator('dt, dd').allTextContents();
    expect(fields.length).toBeGreaterThan(0);
    await dialog.getByTestId('detail-dialog-close').click();
    return fields;
  };
  await page.goto('/');
  const home = [];
  for (const row of rows) {
    home.push(await details('home-dividend-button', row.security_name));
  }
  await page.getByTestId('home-recent-card').getByRole('link').click();
  for (const [index, row] of rows.entries()) {
    expect.soft(home[index], row.product).toEqual(await details('receipt-row-button', row.security_name));
  }
});

test('最近の配当の再取得で行が移っても開いた入金の詳細を保つ', async ({ page }) => {
  await setupHomeMocks(page);
  await page.goto('/');
  const list = page.getByTestId('home-recent-list');
  await expect(list).toBeVisible();
  await page.getByTestId('home-recent-card').getByRole('link').click();
  await expect(page).toHaveURL(/\/receipts/);
  const refresh = Promise.withResolvers<void>();
  await page.route('**/api/v1/dividends?**', async (route) => {
    if (new URL(route.request().url()).searchParams.get('per_page') !== '5') return route.fallback();
    await refresh.promise;
    const extra = dividend('div-new', `${THIS_YEAR}-06-21`, 7000, '架空工業');
    await route.fulfill(json(paginated([extra, ...RECENT_DIVIDENDS.slice(0, 4)])));
  });
  await page.goBack();
  await list.getByTestId('home-dividend-button').first().click();
  const dialog = page.getByTestId('home-dividend-dialog');
  await expect(dialog.getByRole('link')).toHaveCount(1);
  await expect(dialog).toContainText('架空銘柄0');
  refresh.resolve();
  await expect(list).toContainText('架空工業');
  await expect(dialog).toContainText('架空銘柄0');
});

test('保有銘柄の追加後は遅れて届いた旧銘柄分だけの予想配当を採用しない', async ({ page }) => {
  await setupHomeMocks(page);
  let stocks = STOCKS.slice(0, 1);
  await page.route('**/api/v1/asset-balances**', (route) =>
    route.fulfill(json(paginated(stocks))),
  );
  const requests: string[][] = [];
  const first = Promise.withResolvers<void>();
  const refresh = Promise.withResolvers<void>();
  await page.route('**/api/v1/dividend-per-share-estimates**', async (route) => {
    const codes: string[] = route.request().postDataJSON().security_codes;
    requests.push(codes);
    if (requests.length === 1) await first.promise;
    if (requests.length === 3) await refresh.promise;
    const items = codes.map((security_code) => ({ security_code, dividend_per_share: 50, status: 'ok' }));
    await route.fulfill(json({ items }));
  });
  const revisit = async () => {
    await page.locator('a[href="/receipts"]:visible').first().click();
    await expect(page).toHaveURL(/\/receipts$/);
    await page.goBack();
  };
  await page.goto('/');
  await expect.poll(() => requests).toEqual([['9904']]);
  stocks = STOCKS;
  await revisit();
  const band = page.getByTestId('home-overview');
  await expect(band).toContainText('7,500');
  const late = page.waitForResponse(/\/dividend-per-share-estimates/);
  first.resolve();
  await (await late).finished();

  stocks = [STOCKS[1], { ...STOCKS[0], shares: 200 }];
  await page.route('**/api/v1/dividends**', (route) => {
    const date = new URL(route.request().url()).searchParams.get('date_to');
    if (!date) return route.fallback();
    const fund = {
      ...dividend('fund', date, 800, FUNDS[0].fund_name),
      product: '投資信託',
      account: FUNDS[0].account,
      security_code: '',
    };
    return route.fulfill(json(paginated([fund])));
  });
  await revisit();
  await expect.poll(() => requests).toEqual([['9904'], ['9904', '9914'], ['9904', '9914']]);
  await expect(band).toContainText('12,500');
  refresh.resolve();
  await expect(band).toContainText('13,500');
});

test('配当の取得中に先頭に追加されたら集計を要求せずに取り直す', async ({ page }) => {
  await setupHomeMocks(page);
  const rows = Array.from({ length: 1002 }, (_, index) =>
    dividend(`div-${index}`, `${THIS_YEAR}-01-10`, index === 0 ? 500 : 100, '架空自動車'),
  );
  const pages: number[] = [];
  const summaries: string[] = [];
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) => {
    const params = new URL(route.request().url()).searchParams;
    if (params.has('include_summary')) summaries.push(params.toString());
    if (params.get('year') !== String(THIS_YEAR)) return route.fallback();
    const current = Number(params.get('page'));
    const size = Number(params.get('per_page'));
    const list = pages.length === 0 ? rows.slice(1) : rows;
    pages.push(current);
    const data = list.slice((current - 1) * size, current * size);
    return route.fulfill(json(paginated(data, { page: current, per_page: size, total: list.length })));
  });

  await page.goto('/');
  await expect(page.getByTestId('home-dividend-card')).toContainText('100,600');
  expect(pages).toEqual([1, 2, 1, 2]);
  expect(summaries).toEqual([]);
});

async function expectPendingForecast(card: Locator) {
  await expect(card).toContainText('¥20,000');
  await expect(card).toContainText(/受取予想[^¥]*—.*進捗率\s*—/);
  await expect(card.locator('.home-progress > div')).toBeHidden();
}

test('未受取の配当予想が取得待ちなら受取済みの金額だけを示し、進捗バーを塗らない', async ({ page }) => {
  await page.clock.setFixedTime(new Date(THIS_YEAR, 6, 1));
  await setupHomeMocks(page);
  await page.route('**/api/v1/dividend-per-share-estimates**', (route) =>
    route.fulfill(json({ items: [{ security_code: '9904', status: 'pending' }, ESTIMATES.items[1]] })),
  );
  await page.goto('/');
  await expect(page.getByTestId('home-overview')).toHaveAttribute('aria-busy', 'false');
  await expectPendingForecast(page.getByTestId('home-dividend-card'));
});

test('投信残高が届くまで実績だけを表示し、保有なしなら株式だけで予想する', async ({ page }) => {
  await page.clock.setFixedTime(new Date(THIS_YEAR, 6, 1, 12));
  await setupHomeMocks(page);
  const funds = Promise.withResolvers<void>();
  await page.route('**/api/v1/fund-balances**', async route => {
    await funds.promise;
    await route.fulfill(json(paginated([])));
  });
  const estimates = page.waitForResponse(/\/dividend-per-share-estimates/);
  await page.goto('/');
  await (await estimates).finished();
  const card = page.getByTestId('home-dividend-card');
  await expect(card.getByRole('slider')).toBeVisible();
  await expectPendingForecast(card);
  funds.resolve();
  await expect(card).toContainText(/¥22,000.*91%/);
});

test('投信残高の初回失敗後に実績を保ったまま再取得し、年内の分配金を予想に含める', async ({ page }) => {
  await page.clock.setFixedTime(new Date(THIS_YEAR, 11, 1, 12));
  await setupHomeMocks(page);
  const fund = {
    ...dividend('fund', `${LAST_YEAR}-12-15`, 5000, FUNDS[0].fund_name),
    product: '投資信託',
    security_code: '',
  };
  await page.route('**/api/v1/dividends**', route =>
    new URL(route.request().url()).searchParams.get('year') === String(LAST_YEAR)
      ? route.fulfill(json(paginated([...PREVIOUS_DIVIDENDS, fund])))
      : route.fallback(),
  );
  await page.route('**/api/v1/fund-balances**', route => route.fulfill(json({}, 400)), { times: 1 });
  await page.goto('/');
  const notice = page.getByRole('status').filter({ hasText: '投資信託' });
  await expect(notice).toBeVisible();
  const band = page.getByTestId('home-overview');
  await expect(band).toHaveAttribute('aria-busy', 'false');
  await expect(band).not.toContainText('¥5,000');
  const card = page.getByTestId('home-dividend-card');
  const plot = await card.getByRole('slider').elementHandle();
  await expectPendingForecast(card);
  await notice.getByRole('button').click();
  await expect(card).toContainText(/¥25,000.*80%/);
  await expect(band).toContainText('¥5,000');
  await expect(notice).toBeHidden();
  expect(await plot.evaluate(element => element.isConnected)).toBe(true);
});

test('ホームの集計では評価額と評価損益の間から取得総額をコピーできる', async ({ page }) => {
  await setupHomeMocks(page);
  await page.goto('/');
  const values = page.getByTestId('home-overview').getByRole('definition');
  await expectCopied(values.nth(1).getByRole('button', { name: /^取得総額 / }), '650000');
});

test('ホームと資産管理の千円表示から元の円未満までコピーできる', async ({ page }) => {
  await page.clock.setFixedTime(new Date(THIS_YEAR, 11, 15, 12));
  await page.addInitScript(() => localStorage.setItem('setting_amount_unit', 'sen'));
  await setupHomeMocks(page);
  const fund = {
    ...FUNDS[0], shares: 2500, average_purchase_price: 4999, total_purchase_amount: 1249.75,
    base_price: 9998, base_price_day_change: 41, nav_is_latest: true,
    market_value: 2499.5, profit_loss: 1249.75, profit_loss_rate: 100,
  };
  await page.route('**/api/v1/asset-balances*', route => route.fulfill(json(paginated([]))));
  await page.route('**/api/v1/fund-balances*', route => route.fulfill(json(paginated([fund]))));
  const payment = dividend('payment', `${THIS_YEAR}-03-10`, 1249.75, STOCKS[0].security_name);
  await page.route('**/api/v1/dividends*', route => {
    const year = new URL(route.request().url()).searchParams.get('year');
    return route.fulfill(json(paginated(year === String(LAST_YEAR) ? [] : [payment])));
  });
  await page.goto('/');
  const card = page.getByTestId('home-dividend-card');
  await expectCopied(card.getByRole('button', { name: /^今年の配当・分配金/ }), '1249.75');
  await expectCopied(card.getByRole('button', { name: /^今年の受取予想/ }), '1249.75');
  const band = page.getByTestId('home-overview');
  await expectCopied(band.getByRole('button', { name: /^取得総額 / }), '1249.75');
  await expectCopied(band.getByRole('button', { name: /^前日比 / }), '10.25');
  await expectCopied(band.getByRole('button', { name: /^評価額 / }), '2499.5');
  await expectCopied(band.getByRole('button', { name: /^評価損益 / }), '1249.75');
  const composition = page.getByTestId('home-composition-card');
  await expectCopied(composition.getByRole('button', { name: /^合計 / }), '2499.5');
  await page.goto('/assetbalance?tab=fund');
  await expectCopied(listTotal(page).getByRole('button', { name: /^評価額 / }), '2499.5');
  await expectCopied(listTotal(page).getByRole('button', { name: /^評価損益 / }), '1249.75');
  await page.goto('/assetbalance/composition');
  await expectCopied(page.getByRole('button', { name: /^評価額 / }), '2499.5');
});

test('帯は5項目で株式と投信を合算し、カード群が埋まる', async ({ page }) => {
  await mockDecember(page);
  await setupHomeMocks(page);

  await page.goto('/');

  const band = page.getByTestId('home-overview');
  // 株式 360,000 + 投信 300,000 の合算
  await expect(band).toContainText('¥660,000');
  // 損益 = (360,000-400,000) + (300,000-250,000)
  await expect(band).toContainText('+¥10,000');
  // 年間予想配当 = 9904 の 100株 × ¥50
  await expect(band).toContainText('¥5,000');
  // 帯に置くのは5項目だけ(評価額・評価損益・前日比・年間予想配当・取得総額)。「今年の税引後配当金」は置かない
  // スマホ用の内訳は閉じたまま DOM にあるため、見えている項目だけ数える
  await expect(band.locator('dt:visible')).toHaveCount(5);
  await expect(band).not.toContainText('税引後');

  // 今年の配当金カード: 税引後の配当金と予想への進捗
  const dividend = page.getByTestId('home-dividend-card');
  await expect(dividend).not.toContainText('残り');
  await expect(dividend).not.toContainText('前年の12月は');
  await expect(dividend).not.toContainText('前年同期より');
  await expect(dividend).toContainText('¥20,000');

  // 資産の内訳: 商品別は株式・投信の2区分
  const composition = page.getByTestId('home-composition-card');
  await expect(composition).toContainText('国内株式');
  await expect(composition).toContainText('投資信託');

  // グラフの累計の折れ線は本番 CSP 下でも描画される
  const ticks = dividend.locator('.home-cum-tick');
  await expect(ticks.filter({ hasText: /^0$/ })).toHaveCount(1);
  expect(await ticks.count()).toBeGreaterThanOrEqual(3);
  await expect(dividend.locator('.home-cum-line-current')).toBeVisible();
  await expect(dividend.locator('.home-cum-line-previous')).toBeVisible();
  const progress = dividend.locator('.home-progress > div');
  expect((await progress.boundingBox())?.width).toBeGreaterThan(0);
  const compositionRows = composition.locator('.home-composition-rows').first().locator('li');
  await expect(compositionRows).toHaveCount(2);
  const compositionAmounts = await compositionRows.locator('> span').allTextContents();
  expect(compositionAmounts).toEqual(['¥360,000', '¥300,000']);
  const compositionTotal = composition.getByRole('button', { name: /^合計 .*円をコピー$/ });
  await expect(compositionTotal).toHaveText('¥660,000');
  expect(
    compositionAmounts.reduce((sum, amount) => sum + Number(amount.replace(/[^\d-]/g, '')), 0),
  ).toBe(Number((await compositionTotal.textContent())?.replace(/[^\d-]/g, '')));
  await expect(compositionRows.nth(0)).toContainText('2件');
  await expect(compositionRows.nth(1)).toContainText('1件');
  const productBar = composition.locator('.home-stacked-bar').first().locator('> span');
  expect(await productBar.count()).toBeGreaterThan(0);
  expect((await productBar.first().boundingBox())?.width).toBeGreaterThan(0);
  const accountBar = composition.locator('.home-stacked-bar > span').first();
  expect((await accountBar.boundingBox())?.width).toBeGreaterThan(0);

  // 最近の配当入金: per_page=5 の要求なので 6 件用意しても 5 行
  await expect(page.getByTestId('home-recent-list').locator('li')).toHaveCount(5);

  // 評価損益の大きい銘柄: 含み益と含み損の両方が出る
  const pnl = page.getByTestId('home-pnl-card');
  await expect(pnl).toContainText('架空投資信託グローバル株式ファンド');
  await expect(pnl).toContainText('含み損');
});

async function expectTipVisible(chart: Locator, visible: boolean) {
  await expect.poll(() => chart.locator('.home-cum-overlay').evaluate((overlay) => {
    if (overlay.getAnimations({ subtree: true }).length) return null;
    return overlay.querySelector('.home-cum-tip')?.checkVisibility({ opacityProperty: true, visibilityProperty: true });
  })).toBe(visible);
}

test('配当グラフは配当金の累計の折れ線で、点からその月までの累計を出せる', async ({ page }) => {
  await setupHomeMocks(page);
  await page.goto('/');

  const dividend = page.getByTestId('home-dividend-card');
  const chart = dividend.locator('.home-chart').first();

  await expect(dividend.locator('.home-cum-legend')).toHaveCount(0);
  const summary = dividend.locator('.home-cum-summary');
  await expect(summary.locator('.home-cum-summary-current')).toContainText(/今年.*¥[\d,]+/);
  await expect(summary.locator('.home-cum-summary-previous')).toContainText(/前年.*¥[\d,]+/);
  const summaryBox = await summary.boundingBox();
  const plotBox = await chart.locator('.home-chart-plot').boundingBox();
  expect(summaryBox!.y + summaryBox!.height).toBeLessThanOrEqual(plotBox!.y);
  const axis = chart.locator('.home-cum-axis');
  const gridLines = chart.locator('.home-chart-grid-line');
  const ticks = axis.locator('.home-cum-tick');
  await expect(gridLines).toHaveCount(await ticks.count());
  const alignment = await chart.evaluate((element) => {
    const axisElement = element.querySelector('.home-cum-axis')!;
    const plotElement = element.querySelector('.home-chart-plot')!;
    const axisRect = axisElement.getBoundingClientRect();
    const plotRect = plotElement.getBoundingClientRect();
    return {
      axis: { top: axisRect.top, bottom: axisRect.bottom },
      plot: { top: plotRect.top, bottom: plotRect.bottom },
    };
  });
  expect(Math.abs(alignment.axis.top - alignment.plot.top)).toBeLessThanOrEqual(2);
  expect(Math.abs(alignment.axis.bottom - alignment.plot.bottom)).toBeLessThanOrEqual(2);
  for (let index = 0; index < await gridLines.count(); index++) {
    const lineBox = await gridLines.nth(index).boundingBox();
    const tickBox = await ticks.nth(index).boundingBox();
    const tickCenter = tickBox!.y + tickBox!.height / 2;
    const lineY = lineBox!.y - 1;
    expect(Math.abs(tickCenter - lineY)).toBeLessThanOrEqual(2);
  }
  const axisTickCenters = await ticks.evaluateAll((elements) =>
    elements.map((element) => {
      const rect = element.getBoundingClientRect();
      return rect.top + rect.height / 2;
    }),
  );
  expect(Math.abs(axisTickCenters[0] - alignment.axis.top)).toBeLessThanOrEqual(2);
  expect(Math.abs(axisTickCenters.at(-1)! - alignment.axis.bottom)).toBeLessThanOrEqual(2);
  await expect(dividend.locator('.home-cum-bar-previous')).toHaveCount(PREVIOUS_DIVIDENDS.length);

  // 点を押すとその月の配当金とその月までの今年と前年の累計が出る
  const currentMonth = jst.getUTCMonth() + 1;
  const monthOf = (date: string) => Number(date.slice(5, 7));
  const currentMonthly = CURRENT_DIVIDENDS.filter((row) => monthOf(row.settlement_date) === currentMonth).reduce(
    (sum, row) => sum + row.net_amount_received,
    0,
  );
  const currentCum = CURRENT_DIVIDENDS.filter((row) => monthOf(row.settlement_date) <= currentMonth).reduce(
    (sum, row) => sum + row.net_amount_received,
    0,
  );
  const previousCum = PREVIOUS_DIVIDENDS.filter((row) => monthOf(row.settlement_date) <= currentMonth).reduce(
    (sum, row) => sum + row.net_amount_received,
    0,
  );
  const plot = chart.locator('.home-chart-plot');
  const tip = chart.locator('.home-cum-tip');
  const expectMonth = async (month: number) => {
    await expectTipVisible(chart, true);
    await expect(tip.locator('strong')).toContainText(`${month}月`);
    await expect(plot).toHaveAttribute('aria-valuenow', String(month));
  };
  // 描画域は1つのスライダー操作子(12個の柱ボタンは置かない)
  await expect(plot).toHaveAttribute('role', 'slider');
  await expect(plot).toHaveAttribute('aria-valuemin', '1');
  await expect(plot).toHaveAttribute('aria-valuemax', String(currentMonth));
  expect(await chart.locator('.home-cum-col[role="button"]').count()).toBe(0);

  // 描画域のその月の位置を押すと、その月の配当金とその月までの今年と前年の累計が出る
  const box = await plot.boundingBox();
  const xFor = (month: number) => (box!.width * (month - 0.5)) / 12;
  await plot.click({ position: { x: xFor(currentMonth), y: box!.height / 2 } });
  await expectMonth(currentMonth);
  await expect(tip).toContainText(`¥${currentMonthly.toLocaleString('en-US')}`);
  await expect(tip).toContainText(`¥${currentCum.toLocaleString('en-US')}`);
  await expect(tip).toContainText(`¥${previousCum.toLocaleString('en-US')}`);

  // キーボードで月を移動できる(Home で1月、矢印で1か月ずつ、End で今月)
  await plot.press('Home');
  await expectMonth(1);
  await expect(plot).toHaveAttribute('aria-valuetext', /1月 配当・分配金/);
  const afterRight = Math.min(2, currentMonth);
  await plot.press('ArrowRight');
  await expectMonth(afterRight);
  await plot.press('ArrowLeft');
  await expectMonth(1);
  await plot.press('End');
  await expectMonth(currentMonth);

  // Escape で閉じる
  await plot.press('Escape');
  await expectTipVisible(chart, false);

  // 外側タップで閉じる
  const probeMonth = Math.min(3, currentMonth);
  await plot.click({ position: { x: xFor(probeMonth), y: box!.height / 2 } });
  await expectMonth(probeMonth);
  await dividend.locator('h2').first().click();
  await expectTipVisible(chart, false);

  // Tab だけで操作域に到達し、Enter/Space で吹き出しを開閉できる
  await dividend.getByRole('link', { name: /明細/ }).focus();
  for (let i = 0; i < 10; i++) {
    if (await plot.evaluate((el) => el === document.activeElement)) {
      break;
    }
    await page.keyboard.press('Tab');
  }
  await expect(plot).toBeFocused();
  await page.keyboard.press('Enter');
  await expectMonth(currentMonth);
  await page.keyboard.press(' ');
  await expectTipVisible(chart, false);

  // 資産の内訳の行には横棒と同じ色の印が出る
  const composition = page.getByTestId('home-composition-card');
  const rows = composition.locator('.home-composition-row');
  const swatches = rows.locator('.home-swatch');
  expect(await swatches.count()).toBe(await rows.count());
  const firstBarFill = await composition
    .locator('.home-stacked-bar')
    .first()
    .locator('> span')
    .first()
    .getAttribute('data-fill');
  const firstSwatchFill = await rows.first().locator('.home-swatch').getAttribute('data-fill');
  expect(firstBarFill).toBeTruthy();
  expect(firstSwatchFill).toBe(firstBarFill);
});

test('前年が取得できないときは今月までの入金だけを月の中央に描く', async ({ page }) => {
  await page.clock.setFixedTime(new Date(THIS_YEAR, 3, 15, 12));
  await setupHomeMocks(page);
  await page.route('**/api/v1/dividends?**', (route) =>
    new URL(route.request().url()).searchParams.get('year') === String(LAST_YEAR)
      ? route.fulfill(json({}, 503))
      : route.fallback(),
  );
  await page.goto('/');

  const plot = page.getByTestId('home-dividend-card').getByRole('slider');
  await expect(plot).toHaveAttribute('aria-valuemax', '4');
  await expect(plot.locator('.home-cum-bar')).toHaveCount(1);
  const march = plot.locator('.home-cum-col').nth(2);
  const bar = (await march.locator('.home-cum-bar-current').boundingBox())!;
  const col = (await march.boundingBox())!;
  expect(Math.abs(bar.x + bar.width / 2 - col.x - col.width / 2)).toBeLessThan(1);
});

test('PCではホバーだけで月の金額が同じ吹き出しに出て、外に出ると消える', async ({ page }) => {
  await mockDecember(page);
  await setupHomeMocks(page);
  await page.goto('/');

  const dividend = page.getByTestId('home-dividend-card');
  const chart = dividend.locator('.home-chart').first();
  const plot = chart.locator('.home-chart-plot');
  const tip = chart.locator('.home-cum-tip');
  const probeMonth = 3;
  const box = await plot.boundingBox();
  const xFor = (month: number) => (box!.width * (month - 0.5)) / 12;

  await plot.hover({ position: { x: xFor(probeMonth), y: box!.height / 2 } });
  await expectTipVisible(chart, true);
  await expect(tip).toContainText(`${probeMonth}月`);
  await expect(plot).toHaveAttribute('aria-valuenow', String(probeMonth));

  await expect(tip).toHaveCount(1);
  const original = await tip.elementHandle();
  const march = plot.locator('.home-cum-col').nth(2);
  const left = (await march.locator('.home-cum-bar-previous').boundingBox())!;
  const right = (await march.locator('.home-cum-bar-current').boundingBox())!;
  expect(left.x + left.width).toBeLessThanOrEqual(right.x);
  expect(left.height / right.height).toBeCloseTo(5000 / 12000, 2);
  expect(left.y + left.height).toBeCloseTo(right.y + right.height, 1);
  await plot.hover({ position: { x: xFor(11), y: box!.height / 2 } });
  await expect(tip).toContainText('¥9,000');
  await expect(plot).toHaveAttribute('aria-valuetext', /¥9,000/);
  await expect(dividend.locator('.home-cum-table tbody tr').nth(10)).toContainText('¥9,000');
  await expect(tip).toHaveCount(1);
  expect(await tip.evaluate((element, first) => element === first, original)).toBe(true);
  await dividend.locator('h2').first().hover();
  await expectTipVisible(chart, false);
});

// 12月決め打ちで端の月(1月・12月)と最大値の月を選べるようにする。
// 実機の日付に依存しないよう、アプリ側の Date だけ12月に固定する
async function mockDecember(page: Page) {
  await page.addInitScript((fixedTime: number) => {
    const RealDate = Date;
    class FixedDate extends RealDate {
      constructor(...args: unknown[]) {
        // @ts-expect-error 時計固定のため引数なしだけ差し替える
        super(...(args.length === 0 ? [fixedTime] : args));
      }
      static now() {
        return fixedTime;
      }
    }
    // @ts-expect-error 時計固定のため Date を差し替える
    window.Date = FixedDate;
  }, new Date(THIS_YEAR, 11, 15, 12, 0, 0).getTime());
}

type Box = { x: number; y: number; width: number; height: number };

function overlaps(a: Box, b: Box) {
  return a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
}

async function expectSideTip(page: Page, month: number, side: 'right' | 'left') {
  const dividend = page.getByTestId('home-dividend-card');
  const cardBox = (await dividend.boundingBox())!;
  const chart = dividend.locator('.home-chart').first();
  const summaryBox = (await dividend.locator('.home-cum-summary').boundingBox())!;
  const tip = chart.locator('.home-cum-tip');
  const plot = chart.locator('.home-chart-plot');
  await expect(plot).toHaveAttribute('aria-valuenow', String(month));
  await expectTipVisible(chart, true);
  const tipBox = (await tip.boundingBox())!;
  const currentBox = (await chart
    .locator('.home-cum-col')
    .nth(month - 1)
    .locator('.home-cum-dot-current')
    .boundingBox())!;
  const previousBox = await chart
    .locator('.home-cum-col')
    .nth(month - 1)
    .locator('.home-cum-dot-previous')
    .boundingBox();
  const plotBox = (await plot.boundingBox())!;
  expect(tipBox.x).toBeGreaterThanOrEqual(plotBox.x - 1);
  expect(tipBox.x + tipBox.width).toBeLessThanOrEqual(plotBox.x + plotBox.width + 1);
  expect(tipBox.y).toBeGreaterThanOrEqual(plotBox.y - 1);
  expect(tipBox.y + tipBox.height).toBeLessThanOrEqual(plotBox.y + plotBox.height + 1);
  for (const bar of await chart.locator('.home-cum-col').nth(month - 1).locator('.home-cum-bar').all()) {
    expect(overlaps(tipBox, (await bar.boundingBox())!)).toBe(false);
  }
  expect(overlaps(tipBox, currentBox)).toBe(false);
  if (previousBox) {
    expect(overlaps(tipBox, previousBox)).toBe(false);
  }
  // 点の横に出る
  if (side === 'right') {
    expect(tipBox.x).toBeGreaterThanOrEqual(currentBox.x + currentBox.width);
  } else {
    expect(tipBox.x + tipBox.width).toBeLessThanOrEqual(currentBox.x);
  }
  // 凡例(上の行)と重ならない
  expect(overlaps(tipBox, summaryBox)).toBe(false);
  // 横軸の文字と重ならない
  const monthLabels = chart.locator('.home-chart-month-label');
  for (let index = 0; index < await monthLabels.count(); index++) {
    const labelBox = await monthLabels.nth(index).boundingBox();
    if (labelBox) {
      expect(overlaps(tipBox, labelBox)).toBe(false);
    }
  }
  // カード内に収まる
  expect(tipBox.x).toBeGreaterThanOrEqual(cardBox.x - 1);
  expect(tipBox.x + tipBox.width).toBeLessThanOrEqual(cardBox.x + cardBox.width + 1);
  expect(tipBox.y).toBeGreaterThanOrEqual(cardBox.y - 1);
  expect(tipBox.y + tipBox.height).toBeLessThanOrEqual(cardBox.y + cardBox.height + 1);
}

test.describe('PC 1280 吹き出し横配置', () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  test('吹き出しは点の横に出て凡例・横軸と重ならずカードに収まる', async ({ page }) => {
    await mockDecember(page);
    await setupHomeMocks(page);
    await page.goto('/');

    const dividend = page.getByTestId('home-dividend-card');
    const chart = dividend.locator('.home-chart').first();
    const plot = chart.locator('.home-chart-plot');
    await expect(plot).toHaveAttribute('aria-valuemax', '12');
    const box = await plot.boundingBox();
    const xFor = (month: number) => (box!.width * (month - 0.5)) / 12;

    for (const month of [1, 3, 6, 7, 11, 12]) {
      await plot.hover({ position: { x: xFor(month), y: box!.height / 2 } });
      await expectSideTip(page, month, month <= 6 ? 'right' : 'left');
    }
  });
});

test.describe('タッチ操作', () => {
  test.use({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 } });

  test('スマホのタップでは従来どおり開閉できる', async ({ page }) => {
    await setupHomeMocks(page);
    await page.goto('/');

    const dividend = page.getByTestId('home-dividend-card');
    const chart = dividend.locator('.home-chart').first();
    const plot = chart.locator('.home-chart-plot');
    const currentMonth = jst.getUTCMonth() + 1;
    const probeMonth = Math.min(3, currentMonth);
    const box = await plot.boundingBox();
    const tapPlot = async (expectVisible: boolean) => {
      await page.touchscreen.tap(
        box!.x + (box!.width * (probeMonth - 0.5)) / 12,
        box!.y + box!.height / 2,
      );
      await expectTipVisible(chart, expectVisible);
    };

    await tapPlot(true);
    await tapPlot(false);
    await tapPlot(true);

    const head = await dividend.locator('h2').first().boundingBox();
    await page.touchscreen.tap(head!.x + head!.width / 2, head!.y + head!.height / 2);
    await expectTipVisible(chart, false);
  });

  for (const scale of [1, 60]) {
    test(`スマホのタップでも吹き出しは点の横に出てカードに収まる（金額${scale}倍）`, async ({ page }) => {
      await page.setViewportSize({ width: scale === 1 ? 390 : 360, height: 844 });
      await mockDecember(page);
      await setupHomeMocks(page);
      await page.route('**/api/v1/dividends?**', (route) => {
        const year = new URL(route.request().url()).searchParams.get('year');
        if (scale === 1 || !year) return route.fallback();
        const rows = year === String(THIS_YEAR) ? CURRENT_DIVIDENDS : PREVIOUS_DIVIDENDS;
        return route.fulfill(json(paginated(rows.map((row) => ({
          ...row, net_amount_received: row.net_amount_received * scale,
        })))));
      });
      await page.goto('/');

      const dividend = page.getByTestId('home-dividend-card');
      const chart = dividend.locator('.home-chart').first();
      const plot = chart.locator('.home-chart-plot');
      const box = await plot.boundingBox();

      for (const month of [1, 3, 6, 7, 11, 12]) {
        await page.touchscreen.tap(
          box!.x + (box!.width * (month - 0.5)) / 12,
          box!.y + box!.height / 2,
        );
        await expectSideTip(page, month, month <= 6 ? 'right' : 'left');
      }
    });
  }
});

test.describe('グラフを指でなぞる', () => {
  test.use({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 } });

  test('横になぞると指の位置の月へ切り替わり、離しても残る。縦に払うと切り替わらずスクロールする', async ({ page }) => {
    await mockDecember(page);
    await setupHomeMocks(page);
    await page.goto('/');

    const plot = page.getByTestId('home-dividend-card').locator('.home-chart-plot');
    await expect(plot).toHaveAttribute('aria-valuenow', '12');
    const selected = page.getByTestId('home-dividend-card').locator('.home-cum-col[data-selected="true"]');
    const box = (await plot.boundingBox())!;
    const at = (month: number, dy = 0) => ({
      x: box.x + (box.width * (month - 0.5)) / 12,
      y: box.y + box.height / 2 + dy,
    });
    const cdp = await page.context().newCDPSession(page);
    const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', point?: { x: number; y: number }) =>
      cdp.send('Input.dispatchTouchEvent', { type, touchPoints: point ? [point] : [] });

    await touch('touchStart', at(10));
    for (const month of [9, 8, 7, 6, 5, 4]) {
      await touch('touchMove', at(month));
    }
    await expect(plot).toHaveAttribute('aria-valuenow', '4');
    await touch('touchMove', at(5));
    await expect(plot).toHaveAttribute('aria-valuenow', '5');
    await touch('touchEnd');
    await expect(selected).toHaveCount(1);
    await expect(plot).toHaveAttribute('aria-valuenow', '5');

    const head = (await page.getByTestId('home-dividend-card').locator('h2').boundingBox())!;
    await page.touchscreen.tap(head.x + 5, head.y + 5);
    await expect(selected).toHaveCount(0);

    // スクロールすると選択は解除されるため、途中で一度でも選ばれたかを記録する
    await plot.evaluate((element) => {
      element.dataset.selectedCount = '0';
      new MutationObserver((records) => {
        const count = records.filter(
          (record) => (record.target as HTMLElement).dataset.selected === 'true',
        ).length;
        element.dataset.selectedCount = String(Number(element.dataset.selectedCount) + count);
      }).observe(element, { attributes: true, attributeFilter: ['data-selected'], subtree: true });
    });
    await touch('touchStart', at(8));
    for (const dy of [-20, -60, -100, -140]) {
      await touch('touchMove', at(8, dy));
    }
    await touch('touchEnd');
    await expect
      .poll(() => page.locator('#main-content').evaluate((main) => main.scrollTop))
      .toBeGreaterThan(0);
    await expect(plot).toHaveAttribute('data-selected-count', '0');
  });
});

test.describe('タッチ操作 360', () => {
  test.use({ hasTouch: true, isMobile: true, viewport: { width: 360, height: 740 } });

  test('幅360でも吹き出しは点の横に出てカードに収まる', async ({ page }) => {
    await mockDecember(page);
    await setupHomeMocks(page);
    await page.goto('/');

    const dividend = page.getByTestId('home-dividend-card');
    const chart = dividend.locator('.home-chart').first();
    const plot = chart.locator('.home-chart-plot');
    const box = await plot.boundingBox();

    for (const month of [1, 3, 6, 7, 11, 12]) {
      await page.touchscreen.tap(
        box!.x + (box!.width * (month - 0.5)) / 12,
        box!.y + box!.height / 2,
      );
      await expectSideTip(page, month, month <= 6 ? 'right' : 'left');
    }
  });
});

test('各月の丸はその月の目盛りの文字の真上にある', async ({ page }) => {
  await mockDecember(page);
  await setupHomeMocks(page);
  await page.goto('/');

  const chart = page.getByTestId('home-dividend-card').locator('.home-chart').first();
  await expect(chart.locator('.home-cum-line-current')).toBeVisible();
  await expect(chart.locator('.home-chart-month-label')).toHaveCount(12);

  const diffs = await chart.evaluate((root) => {
    const labels = Array.from(root.querySelectorAll('.home-chart-month-label'));
    return Array.from(root.querySelectorAll('.home-cum-col')).flatMap((col, index) => {
      const label = labels[index] as HTMLElement | undefined;
      if (!label) return [];
      const labelBox = label.getBoundingClientRect();
      const center = labelBox.left + labelBox.width / 2;
      return Array.from(col.querySelectorAll('.home-cum-dot')).map((dot) => {
        const box = (dot as HTMLElement).getBoundingClientRect();
        return Math.abs(box.left + box.width / 2 - center);
      });
    });
  });
  expect(diffs.length).toBeGreaterThan(0);
  for (const dx of diffs) {
    expect(dx).toBeLessThanOrEqual(2);
  }
});

test('価格のない投信は取得総額にだけ残し、ホームと資産管理の評価損益をそろえる', async ({ page }) => {
  await setupHomeMocks(page);
  const missing = {
    ...FUNDS[0],
    id: 'missing',
    fund_name: '架空未公表',
    base_price: 0,
    total_purchase_amount: 1000000,
    market_value: 0,
    profit_loss: -1000000,
    profit_loss_rate: -100,
  };
  const summary = { ...FUND_SUMMARY, total_purchase_amount: 1250000 };
  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([...FUNDS, missing], { summary }))),
  );

  await page.goto('/');
  const band = page.getByTestId('home-overview');
  await expect(band).toContainText('¥1,650,000');
  await expect(band).toContainText('+¥10,000');
  await page.goto('/assetbalance');
  await expect(page.getByTestId('list-total')).toContainText('+¥10,000');
  await page.getByRole('searchbox').fill(missing.fund_name);
  await expect(page.getByTestId('asset-merged-table').locator('tbody tr')).toHaveCount(1);
  await expect(page.getByTestId('list-total')).not.toContainText('¥');
});

for (const failure of ['株式', '投信', '両方']) {
  test(`残高の取得失敗（${failure}）では合計を出さず再読み込みで復旧する`, async ({ page }) => {
    await setupHomeMocks(page);
    let failed = true;
    for (const [kind, path] of [['株式', 'asset'], ['投信', 'fund']]) {
      await page.route(`**/api/v1/${path}-balances**`, route => {
        if (!failed) return route.fallback();
        if (failure === kind || failure === '両方') return route.fulfill(json({}, 429));
        return failure === '株式' ? route.fulfill(json(paginated([]))) : route.fallback();
      });
    }
    await page.goto('/');
    const band = page.getByTestId('home-overview');
    await expect(band).toHaveAttribute('aria-busy', 'false');
    await expect(band).not.toContainText('¥');
    const notice = page.getByRole('status').filter({ hasText: /国内株式|投資信託/ });
    await expect(notice.getByRole('button')).toBeVisible();
    const retry = (card: string) => page.getByTestId(card).getByRole('button', { name: '再読み込み' });
    await expect(retry('home-composition-card')).toBeVisible();
    await expect(retry('home-pnl-card')).toBeVisible();
    failed = false;
    if (failure === '両方') await notice.getByRole('button').click();
    else await retry('home-composition-card').click();
    await expect(band).toContainText('¥650,000');
    await expect(notice).toBeHidden();
    await expect(page.getByTestId('home-pnl-list')).toBeVisible();
  });
}

test('片方の残高が応答待ちの間は保有なしと判定しない', async ({ page }) => {
  await setupHomeMocks(page);
  const gate = Promise.withResolvers<void>();
  await page.route('**/api/v1/asset-balances**', async route => {
    await gate.promise;
    await route.fallback();
  });
  await page.route('**/api/v1/fund-balances**', route => route.fulfill(json(paginated([]))));
  const funds = page.waitForResponse('**/api/v1/fund-balances**');
  await page.goto('/');
  await (await funds).finished();
  await expect(page.getByTestId('home-overview')).toHaveAttribute('aria-busy', 'true');
  await expect(page.getByText('保有データがありません')).toHaveCount(0);
  gate.resolve();
  await expect(page.getByTestId('home-overview')).toContainText('¥400,000');
});

test('評価額のそばに取り込み日は出さない', async ({ page }) => {
  await setupHomeMocks(page);
  await page.goto('/');

  const band = page.getByTestId('home-overview');
  await expect(band).toHaveAttribute('aria-busy', 'false');
  await expect(band).toContainText('¥');
  await expect(band).not.toContainText('時点');
  await expect(band).not.toContainText('取り込み');
  await expect(band).not.toContainText('（');
  await expect(page.locator('.page-frame-head')).not.toContainText('取り込み');
});

test('取込の状態によらず評価額のそばに取り込み日は出さない', async ({ page }) => {
  await mockSession(page);

  const freshStocks = STOCKS.map((row) => ({
    ...row,
  }));
  const freshFunds = FUNDS.map((row) => ({
    ...row,
  }));
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(freshStocks, { summary: STOCK_SUMMARY }))),
  );
  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(freshFunds, { summary: FUND_SUMMARY }))),
  );
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) => {
    const url = new URL(route.request().url());
    const year = url.searchParams.get('year');
    const perPage = Number(url.searchParams.get('per_page') ?? '0');
    const rows =
      year === String(THIS_YEAR)
        ? CURRENT_DIVIDENDS
        : year === String(LAST_YEAR)
          ? PREVIOUS_DIVIDENDS
          : RECENT_DIVIDENDS;
    return route.fulfill(json(paginated(perPage > 0 ? rows.slice(0, perPage) : rows)));
  });
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json(ESTIMATES)),
  );

  await page.goto('/');

  const band = page.getByTestId('home-overview');
  await expect(band).toHaveAttribute('aria-busy', 'false');
  await expect(band).toContainText('¥');
  await expect(band).not.toContainText('時点');
  await expect(band).not.toContainText('取り込み');
  await expect(page.locator('.page-frame-head')).not.toContainText('取り込み');
});

rolloverTests(yearEnd => {
  test('配当の年別取得とグラフの月を更新し、再表示しても同じ集計になる', async ({ page }) => {
    await setupHomeMocks(page);
    const years: string[] = [];
    const rows = [
      dividend('jan', '2026-01-10', 1200, '架空自動車'),
      dividend('feb', '2026-02-10', 2000, '架空自動車'),
    ];
    await page.route('**/api/v1/dividends*', route => {
      const year = new URL(route.request().url()).searchParams.get('year');
      if (!year) return route.fallback();
      years.push(year);
      return route.fulfill(json(paginated(year === '2026' ? rows : [])));
    });
    await page.goto('/');
    const card = page.getByTestId('home-dividend-card');
    const slider = card.getByRole('slider');
    await expect(slider).toHaveAttribute('aria-valuemax', yearEnd ? '12' : '1');
    const original = await slider.elementHandle();
    await page.clock.fastForward(10_000);
    expect(await slider.evaluate((el, old) => el === old, original)).toBe(true);
    expect(years).toHaveLength(2);
    await crossMidnight(page);
    const verify = async () => {
      await expect(slider).toHaveAttribute('aria-valuemax', yearEnd ? '1' : '2');
      await expect(card.locator('strong').first()).toContainText('¥0');
      await expect(card).toContainText(/\s0%/);
      await expect(card).toContainText(yearEnd ? '¥4,000' : '¥2,000');
      await expect(card.locator('.home-cum-summary-previous')).toContainText(yearEnd ? '1,200' : '3,200');
    };
    await verify();
    expect(years).toHaveLength(yearEnd ? 4 : 2);
    expect(years.slice(-2).sort()).toEqual(['2026', '2027']);
    await page.reload();
    await verify();
  });
});

test('スリープ復帰後の最初の確認で年を更新し、遅れて届く前年の集計を捨てる', async ({ page }) => {
  await page.clock.install({ time: new Date('2026-12-31T23:59:00+09:00') });
  await setupHomeMocks(page);
  const held = Promise.withResolvers<void>();
  const oldYear = /\/dividends\?.*\byear=2026\b/;
  const old = page.waitForRequest(oldYear);
  await page.route(/\/dividends\?.*\byear=/, route => route.fulfill(json(paginated([]))));
  await page.route(oldYear, async route => {
    await held.promise;
    await route.fulfill(json(paginated([dividend('old', '2026-12-15', 8000, '架空自動車')])));
  }, { times: 1 });
  await page.goto('/');
  const pending = await old;
  await page.clock.setSystemTime(new Date('2027-01-01T00:04:00+09:00'));
  await page.clock.runFor(1100);
  const card = page.getByTestId('home-dividend-card');
  await expect(card.getByRole('slider')).toHaveAttribute('aria-valuemax', '1');
  held.resolve();
  await (await pending.response())?.finished();
  await page.clock.runFor(100);
  await expect(card.locator('strong').first()).toContainText('¥0');
});

test.describe('UTC端末', () => {
  test.use({ timezoneId: 'UTC' });

  test('日本時間の元日0時半に最新の入金年から新年まで進める', async ({ page }) => {
    await page.clock.setFixedTime(new Date('2027-01-01T00:30:00+09:00'));
    await setupHomeMocks(page);
    const rows = [dividend('jan', '2026-01-10', 1200, '架空自動車')];
    await page.route('**/api/v1/dividends*', route => {
      const year = new URL(route.request().url()).searchParams.get('year');
      return route.fulfill(json(paginated(!year || year === '2026' ? rows : [])));
    });
    await page.goto('/');
    const card = page.getByTestId('home-dividend-card');
    await expect(card.getByRole('slider')).toHaveAttribute('aria-valuemax', '1');
    await expect(card.locator('[aria-label*="2027年"][aria-label*="2026年"]').first()).toBeVisible();
    await expect(card.locator('strong').first()).toContainText('¥0');
    await expect(card.locator('.home-cum-summary-previous')).toContainText('1,200');
    await card.getByRole('link').click();
    await expect(page.getByRole('button', { name: /期間 2027年/ })).toBeVisible();
    await page.getByRole('search').getByRole('button', { name: '条件をクリア' }).click();
    await page.getByRole('button', { name: /2026年を振り返る/ }).click();
    const january = page.getByRole('button', { name: /^1月/ });
    await expect(january).toContainText('1,200');
    await page.getByRole('button', { name: '2027年', exact: true }).click();
    await expect(page.locator('.review-head')).toContainText(/2026年.*2027年/);
    await expect(page.getByTestId('receipts-search-count')).toHaveText('0件');
    await expect(january).toBeEnabled();
    await expect(january).toContainText(/1,200.*—.*−100\.0%/);
    await january.click();
    await expect(page.getByTestId('review-security')).toContainText('架空自動車');
  });
});

test('配当の再取得失敗時は同じ年の値だけを残し、年越し後は旧年の値を出さない', async ({ page }) => {
  await page.clock.install({ time: new Date(`${THIS_YEAR}-12-31T23:59:00+09:00`) });
  await setupHomeMocks(page);
  await page.goto('/');
  const card = page.getByTestId('home-dividend-card');
  await expect(card).toContainText('¥20,000');
  await card.getByRole('link').click();
  await expect(page).toHaveURL(/\/receipts/);
  await page.route(/\/dividends\?.*\byear=/, route => route.fulfill(json({ message: 'error' }, 500)));
  await page.goBack();
  await expect(page.getByText('一部の集計を取得できませんでした')).toBeVisible();
  await expect(card).toContainText('¥20,000');
  await crossMidnight(page);
  await expect(card).toContainText(/取得できません/);
  await expect(card).not.toContainText('¥20,000');
  await expect(card.getByRole('slider')).toHaveCount(0);
});
