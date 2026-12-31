import type { Page } from '@playwright/test';
import { mockCsvKindStats, savedCount } from '../support/csv-page';
import { expect, test, json, MOCK_USER, mockSession, paginated } from '../support/test';
import { listTotal } from '../support/layout';

const STOCK = {
  date: '2026-01-01',
  code: '9905',
  name: '架空ゲーム',
  market_category: 'プライム',
  current_price: 2600,
  prev_close: 2550,
  price_as_of: '2026-01-01',
};

const HOLDING = {
  id: 'holding-1',
  created_at: '2026-01-01T00:00:00Z',
  security_code: '9905',
  security_name: '架空ゲーム',
  account: '特定',
  shares: 100,
  average_purchase_price: 2500,
  total_purchase_amount: 250000,
  current_price: 2600,
  daily_change: 50,
  price_as_of: '2026-01-01',
};

const FUND = {
  id: 'fund-1',
  created_at: '2026-01-01T00:00:00Z',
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
  price_as_of: '2026-01-05',
  price_source: 'api',
  nav_is_latest: true,
  expected_nav_date: null,
};

type Kind = 'stock' | 'fund';

async function setup(page: Page) {
  const counts = { stock: 0, fund: 0 };
  const failing = { stock: false, fund: false };
  const waiting: Record<Kind, Promise<void> | null> = { stock: null, fund: null };
  await mockSession(page);
  const mockList = (kind: Kind, url: RegExp, row: unknown) =>
    page.route(url, async (route) => {
      counts[kind] += 1;
      await waiting[kind];
      return route.fulfill(failing[kind] ? json({ error: 'bad request' }, 400) : json(paginated([row])));
    });
  await mockList('stock', /\/api\/v1\/asset-balances(?:\?.*)?$/, HOLDING);
  await mockList('fund', /\/api\/v1\/fund-balances(?:\?.*)?$/, FUND);
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) => route.fulfill(json(paginated([]))));
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })),
  );
  await page.route(/\/api\/v1\/stocks(?:\?.*)?$/, (route) => route.fulfill(json(STOCK)));
  return {
    counts,
    failing,
    reset: () => {
      counts.stock = 0;
      counts.fund = 0;
    },
    hold: (kind: Kind) => {
      let release!: () => void;
      waiting[kind] = new Promise<void>((resolve) => {
        release = () => {
          waiting[kind] = null;
          resolve();
        };
      });
      return release;
    },
  };
}

async function openLink(page: Page, href: string) {
  await page.evaluate((to) => {
    const link = document.createElement('a');
    link.href = to;
    document.body.append(link);
    link.click();
    link.remove();
  }, href);
}

const heading = (name: string) => (page: Page) => page.getByRole('heading', { name });
const held = heading('保有情報');

const SCREENS = [
  { path: '/search', loaded: (page: Page) => page.getByTestId('stock-candidate-row').first() },
  { path: '/search?code=9905', loaded: held },
  { path: '/assetbalance/funds/fund-1', loaded: heading('架空バランスファンドA号') },
  { path: '/assetbalance/holdings/holding-1', loaded: held },
  { path: '/assetbalance/holdings/missing', loaded: (page: Page) => page.getByText('銘柄が見つかりません') },
  { path: '/assetbalance/composition', loaded: (page: Page) => page.getByTestId('asset-composition-tabs') },
  { path: '/assetbalance', loaded: (page: Page) => page.getByTestId('asset-merged-table') },
];

for (const { path, loaded } of SCREENS) {
  test(`${path} を直接開くと一覧の取得は1回ずつ`, async ({ page }) => {
    const { counts } = await setup(page);
    await page.goto(path);
    await expect(loaded(page)).toBeVisible();
    await page.waitForLoadState('networkidle');
    expect(counts).toEqual({ stock: 1, fund: 1 });
  });

  test(`ホームから ${path} へ初めて移ると一覧の取得は1回ずつ`, async ({ page }) => {
    const { counts, reset } = await setup(page);
    await page.goto('/');
    await expect.poll(() => counts).toEqual({ stock: 1, fund: 1 });
    await page.waitForLoadState('networkidle');
    reset();
    await openLink(page, path);
    await expect(loaded(page)).toBeVisible();
    expect(counts).toEqual({ stock: 1, fund: 1 });
  });
}

test('ホームと同じ残高を再取得しても開いた投信の詳細を保つ', async ({ page }) => {
  const { hold } = await setup(page);
  await page.goto('/');
  await expect(page.getByTestId('home-overview')).toContainText('370,000');
  const stocks = hold('stock');
  const funds = hold('fund');
  await openLink(page, '/assetbalance?tab=fund');
  await page.getByRole('row', { name: /架空バランスファンド/ }).press('Enter');
  const dialog = page.getByTestId('asset-fund-dialog');
  await expect(dialog).toBeVisible();
  const workspace = page.getByTestId('assetbalance-workspace');
  await expect(workspace).toHaveAttribute('aria-busy', 'true');
  stocks();
  funds();
  await expect(workspace).toHaveAttribute('aria-busy', 'false');
  await expect(dialog).toBeVisible();
});

test('ホームを直接開くと一覧の取得は1回ずつ', async ({ page }) => {
  const { counts } = await setup(page);
  await page.goto('/');
  await expect.poll(() => counts).toEqual({ stock: 1, fund: 1 });
  await page.waitForLoadState('networkidle');
  expect(counts).toEqual({ stock: 1, fund: 1 });
});

test('ホームの再訪では取得中の年次配当を共有し、取得済みの配当だけ更新する', async ({ page }) => {
  await setup(page);
  const pending = Promise.withResolvers<void>();
  const counts = { current: 0, previous: 0, recent: 0 };
  const year = String(await page.evaluate(() => new Date().getFullYear()));
  await page.route('**/api/v1/dividends**', async (route) => {
    const params = new URL(route.request().url()).searchParams;
    if (params.has('date_to')) return route.fallback();
    const requested = params.get('year');
    if (requested === year) {
      counts.current += 1;
      await pending.promise;
    } else if (requested) {
      counts.previous += 1;
    } else {
      counts.recent += 1;
    }
    return route.fallback();
  });
  await page.goto('/');
  await expect.poll(() => counts).toEqual({ current: 1, previous: 1, recent: 1 });
  await openLink(page, '/assetbalance');
  await expect(page.getByTestId('asset-merged-table')).toBeVisible();
  await openLink(page, '/');
  await expect.poll(() => counts).toEqual({ current: 1, previous: 2, recent: 2 });
  pending.resolve();
  await page.waitForLoadState('networkidle');
  expect(counts).toEqual({ current: 1, previous: 2, recent: 2 });
});

test('ホームと資産管理を往復すると一覧を各1回更新し、投信の更新失敗時は前の合計を出さない', async ({ page }) => {
  const { counts, failing, reset } = await setup(page);
  const band = page.getByTestId('home-overview');
  await page.goto('/');
  await expect(band).toContainText('370,000');
  reset();
  await openLink(page, '/assetbalance');
  await expect(page.getByTestId('asset-merged-table')).toBeVisible();
  await page.waitForLoadState('networkidle');
  expect(counts).toEqual({ stock: 1, fund: 1 });

  reset();
  failing.fund = true;
  await openLink(page, '/');
  const notice = page.getByRole('status').filter({ hasText: '投資信託' });
  await expect(notice).toBeVisible();
  await expect(band.getByRole('definition').first()).toContainText('—');
  await expect(band).not.toContainText('¥');
  expect(counts).toEqual({ stock: 1, fund: 1 });
  failing.fund = false;
  await notice.getByRole('button').click();
  await expect(band).toContainText('370,000');
  await expect(notice).toBeHidden();
});

test('前回の株式配当と保有口座の分配金だけをホームと資産管理の年間予想に含める', async ({ page }) => {
  await setup(page);
  await page.route('**/api/v1/dividend-per-share-estimates**', (route) =>
    route.fulfill(json({ items: [{ security_code: HOLDING.security_code, dividend_per_share: 50, status: 'error' }] })),
  );
  await page.route('**/api/v1/dividends**', (route) => {
    const date = new URL(route.request().url()).searchParams.get('date_to');
    if (!date) return route.fallback();
    const distribution = {
      id: 'held',
      settlement_date: date,
      product: '投資信託',
      account: FUND.account,
      security_name: FUND.fund_name,
      security_code: '',
      shares: 1,
      unit_price: 2000,
      dividends_before_tax: 2000,
      taxes: 0,
      net_amount_received: 2000,
      created_at: FUND.created_at,
    };
    return route.fulfill(json(paginated([
      distribution,
      { ...distribution, id: 'sold', security_name: '架空売却済ファンド' },
      { ...distribution, id: 'other', account: 'NISA' },
    ])));
  });
  await page.goto('/');
  await expect(page.getByTestId('home-overview')).toContainText('7,000');
  await openLink(page, '/assetbalance');
  const summary = listTotal(page);
  await page.getByTestId('asset-kind-tab-stock').click();
  await expect(summary).toContainText('5,000');
  await expect(page.getByTestId('asset-holdings-table').getByRole('row', { name: /架空ゲーム/ })).toContainText('5,000');
  await page.getByTestId('asset-kind-tab-fund').click();
  await expect(summary).toContainText('2,000');
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(summary).toContainText(/\b2(?:\.0+)?%/);
});

test('株式がなくてもホームと資産管理の再訪時に投信の分配金を更新する', async ({ page }) => {
  await setup(page);
  await page.route('**/api/v1/asset-balances**', (route) => route.fulfill(json(paginated([]))));
  let amount = 1000;
  await page.route('**/api/v1/dividends**', (route) => {
    const date = new URL(route.request().url()).searchParams.get('date_to');
    if (!date) return route.fallback();
    return route.fulfill(json(paginated([{
      id: 'distribution',
      settlement_date: date,
      product: '投資信託',
      account: FUND.account,
      security_name: FUND.fund_name,
      security_code: '',
      shares: 1,
      unit_price: amount,
      dividends_before_tax: amount,
      taxes: 0,
      net_amount_received: amount,
      created_at: FUND.created_at,
    }])));
  });
  const home = page.getByTestId('home-overview');
  const assets = listTotal(page);
  await page.goto('/');
  await expect(home).toContainText('1,000');
  await openLink(page, '/assetbalance');
  await page.getByTestId('asset-kind-tab-fund').click();
  await expect(assets).toContainText('1,000');
  await page.waitForLoadState('networkidle');
  amount = 2000;
  await openLink(page, '/');
  await expect(home).toContainText('2,000');
  amount = 3000;
  await openLink(page, '/assetbalance');
  await page.getByTestId('asset-kind-tab-fund').click();
  await expect(assets).toContainText('3,000');
});

test('配当を取得している間に開いた口座の保有情報が応答後も開いている', async ({ page }) => {
  await setup(page);
  const other = { ...HOLDING, id: 'holding-2', account: '一般' };
  await page.route('**/api/v1/asset-balances**', (route) =>
    route.fulfill(json(paginated([HOLDING, other]))),
  );
  const response = Promise.withResolvers<void>();
  await page.route('**/api/v1/dividend-per-share-estimates**', async (route) => {
    await response.promise;
    await route.fulfill(json({ items: [{ security_code: HOLDING.security_code, dividend_per_share: 60, status: 'ok' }] }));
  });
  await page.goto('/search?code=9905');
  const toggle = page.getByTestId('holding-account-toggle').first();
  await toggle.click();
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  response.resolve();
  await expect(page.getByTestId('holding-rows').first()).toContainText('12,000');
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
});

async function switchUser(page: Page) {
  const other = { ...MOCK_USER, id: '00000000-0000-0000-0000-000000000003' };
  await mockSession(page, other);
  await page.evaluate((id) => {
    const channel = new BroadcastChannel('shoken_session');
    channel.postMessage(`login:${id}`);
    channel.close();
  }, other.id);
}

test('再ログイン後は同じ銘柄でも前の利用者の予想配当を採用しない', async ({ page }) => {
  await setup(page);
  const response = Promise.withResolvers<void>();
  let requests = 0;
  await page.route('**/api/v1/dividend-per-share-estimates**', async (route) => {
    const first = ++requests === 1;
    if (first) await response.promise;
    const item = { security_code: HOLDING.security_code, dividend_per_share: first ? 60 : 80, status: 'ok' };
    await route.fulfill(json({ items: [item] }));
  });
  await page.goto('/');
  await expect.poll(() => requests).toBe(1);
  await switchUser(page);
  const band = page.getByTestId('home-overview');
  await expect(band).toContainText('8,000');
  const late = page.waitForResponse(/\/dividend-per-share-estimates/);
  response.resolve();
  await (await late).finished();
  await page.waitForLoadState('networkidle');
  await expect(band).toContainText('8,000');
});

test('別の利用者で再ログインした後は前の利用者の遅い株式応答を捨てる', async ({ page }) => {
  const { counts, hold } = await setup(page);
  const release = hold('stock');
  await page.goto('/');
  await expect.poll(() => counts).toEqual({ stock: 1, fund: 1 });

  await page.route('**/api/v1/asset-balances**', (route) =>
    route.fulfill(json(paginated([{ ...HOLDING, shares: 200 }]))),
  );
  await switchUser(page);
  const band = page.getByTestId('home-overview');
  await expect(band).toContainText('630,000');
  const late = page.waitForResponse(/\/asset-balances/);
  release();
  await (await late).finished();
  await page.waitForLoadState('networkidle');
  await expect(band).toContainText('630,000');
});

for (const [from, to] of [['/', '/assetbalance'], ['/assetbalance', '/']] as const) {
  test(`${from} で取得中の同じ予想配当を ${to} でも使い、最新の株数で計算する`, async ({ page }) => {
    await setup(page);
    const response = Promise.withResolvers<void>();
    let batches = 0;
    let distributions = 0;
    await page.route('**/api/v1/dividends**', (route) => {
      if (new URL(route.request().url()).searchParams.has('date_to')) distributions += 1;
      return route.fallback();
    });
    await page.route('**/api/v1/dividend-per-share-estimates**', async (route) => {
      batches += 1;
      await response.promise;
      await route.fulfill(json({ items: [{ security_code: HOLDING.security_code, dividend_per_share: 60, status: 'ok' }] }));
    });
    await page.goto(from);
    await expect.poll(() => batches).toBe(1);
    await page.route('**/api/v1/asset-balances**', (route) =>
      route.fulfill(json(paginated([{ ...HOLDING, shares: 200 }]))),
    );
    await openLink(page, to);
    const summary = to === '/' ? page.getByTestId('home-overview') : listTotal(page);
    await expect(summary).toContainText('630,000');
    if (to !== '/') await page.getByTestId('asset-kind-tab-stock').click();
    response.resolve();
    await expect(summary).toContainText('12,000');
    await page.waitForLoadState('networkidle');
    expect({ batches, distributions }).toEqual({ batches: 1, distributions: 1 });
  });

  test(`${from} で取得中の株式と投信は ${to} でも同じ応答を使う`, async ({ page }) => {
    const { counts, hold } = await setup(page);
    const stocks = hold('stock');
    const funds = hold('fund');
    await page.goto(from);
    await expect.poll(() => counts).toEqual({ stock: 1, fund: 1 });
    await openLink(page, to);
    await expect(page.getByTestId(to === '/' ? 'home-overview' : 'assetbalance-workspace')).toBeVisible();
    stocks();
    funds();
    if (to === '/') {
      await expect(page.getByTestId('home-overview')).toContainText('370,000');
    } else {
      await expect(page.getByTestId('asset-merged-table')).toBeVisible();
    }
    await page.waitForLoadState('networkidle');
    expect(counts).toEqual({ stock: 1, fund: 1 });
  });
}

test('ホームに戻ると資産管理で更新した株価を使い、再取得後は最新の株価に切り替わる', async ({ page }) => {
  await setup(page);
  const band = page.getByTestId('home-overview');
  await page.goto('/');
  await expect(band).toContainText('370,000');

  const stocks = (price: number) => json(paginated([{ ...HOLDING, current_price: price }]));
  await page.route('**/api/v1/asset-balances**', (route) => route.fulfill(stocks(2700)));
  await openLink(page, '/assetbalance');
  await expect(page.getByTestId('asset-merged-table')).toContainText('270,000');

  const refresh = Promise.withResolvers<void>();
  await page.route('**/api/v1/asset-balances**', async (route) => {
    await refresh.promise;
    await route.fulfill(stocks(2800));
  });
  await openLink(page, '/');
  await expect(band).toContainText('380,000');
  refresh.resolve();
  await expect(band).toContainText('390,000');
});

test('CSV管理を直接開くと一覧を取得せずに統計を表示する', async ({ page }) => {
  const { counts } = await setup(page);
  await mockCsvKindStats(page, { counts: () => ({ assetbalance: 12, fundbalance: 5 }) });
  await page.goto('/csv');
  await expect(savedCount(page, 'assetbalance')).toContainText('12');
  await expect(savedCount(page, 'fundbalance')).toContainText('5');
  await page.waitForLoadState('networkidle');
  expect(counts).toEqual({ stock: 0, fund: 0 });
});

test('取得済みで画面を移ると、その画面が使う一覧だけを1回取り直す', async ({ page }) => {
  const { counts, reset } = await setup(page);
  await page.goto('/assetbalance');
  await expect(page.getByTestId('asset-merged-table')).toBeVisible();
  await expect.poll(() => counts).toEqual({ stock: 1, fund: 1 });
  await page.waitForLoadState('networkidle');

  for (const [path, expected] of [
    ['/search?code=9905', { stock: 1, fund: 0 }],
    ['/assetbalance/funds/fund-1', { stock: 0, fund: 1 }],
    ['/assetbalance/composition', { stock: 1, fund: 1 }],
    ['/assetbalance/holdings/holding-1', { stock: 1, fund: 0 }],
    ['/search', { stock: 1, fund: 0 }],
    ['/assetbalance', { stock: 1, fund: 1 }],
  ] as const) {
    reset();
    const { loaded } = SCREENS.find((screen) => screen.path === path)!;
    await openLink(page, path);
    await expect(loaded(page)).toBeVisible();
    await expect.poll(() => counts, path).toEqual(expected);
    // 取り直しが終わる前に次へ移ると、飛んでいる取得に相乗りして回数が変わる
    await page.waitForTimeout(300);
    expect(counts, path).toEqual(expected);
  }
});

test('前回失敗した一覧は、画面を開き直すと取り直して表示する', async ({ page }) => {
  const { counts, failing, reset } = await setup(page);
  failing.stock = true;
  failing.fund = true;
  await page.goto('/assetbalance/composition');
  await expect(page.getByTestId('list-load-error')).toBeVisible();
  expect(counts).toEqual({ stock: 1, fund: 1 });

  failing.stock = false;
  failing.fund = false;
  reset();
  await openLink(page, '/search?code=9905');
  await expect(held(page)).toBeVisible();
  await openLink(page, '/assetbalance/funds/fund-1');
  await expect(heading('架空バランスファンドA号')(page)).toBeVisible();
  expect(counts).toEqual({ stock: 1, fund: 1 });
});

test('投資信託だけ取得中のときは、国内株式だけを取り直す', async ({ page }) => {
  const { counts, hold, reset } = await setup(page);
  const release = hold('fund');
  await page.goto('/search?code=9905');
  await expect(held(page)).toBeVisible();
  expect(counts).toEqual({ stock: 1, fund: 1 });

  reset();
  await openLink(page, '/assetbalance/composition');
  await expect.poll(() => counts).toEqual({ stock: 1, fund: 0 });
  release();
  await expect(page.getByTestId('asset-composition-tabs')).toBeVisible();
  expect(counts).toEqual({ stock: 1, fund: 0 });
});
