// 撮影する画面の一覧と、画面のモック設定。
//
// API は全て架空の応答を返す。本番の backend には繋がない。

import {
  MOCK_USER,
  FUND_NAMES,
  assetBalances,
  dividends,
  domesticStockTransactions,
  dividendEstimates,
  fundBalances,
  mutualFundTransactions,
  securityPerformance,
  stock,
} from './data.mjs';

export const VIEWPORTS = [
  { key: 'sp-360', width: 360, height: 800, label: 'スマホ 360×800' },
  { key: 'pc-1024', width: 1024, height: 768, label: 'PC 1024×768' },
  { key: 'pc-1280', width: 1280, height: 800, label: 'PC 1280×800' },
  { key: 'pc-1440', width: 1440, height: 900, label: 'PC 1440×900' },
  { key: 'pc-1920', width: 1920, height: 1080, label: 'PC 1920×1080' },
  { key: 'sp-390', width: 390, height: 844, label: 'スマホ 390×844' },
];

export const THEMES = ['light', 'dark'];

export function isDetail(screen) {
  return screen.key.endsWith('-detail');
}

export function shouldShoot(screen, viewport) {
  return !isDetail(screen) || viewport.key.startsWith('sp-');
}

export function shouldScroll(screen, viewport) {
  return Boolean(screen.scroll) && viewport.width > 768;
}

const CURRENT_YEAR = 2026;
const PREVIOUS_YEAR = 2025;

function paginated(data, extra = {}) {
  return {
    data,
    total: data.length,
    page: 1,
    per_page: Math.max(data.length, 1),
    ...extra,
  };
}

function json(body, status = 200) {
  return { status, contentType: 'application/json', body: JSON.stringify(body) };
}

// 撮影用の投信分配金。直近1年の窓に必ず入るよう撮影日の相対で作り、
// 保有ファンド名(FUND_NAMES)と突き合わせて表と帯の合計が一致することを確かめる
function fundDistributionRows() {
  const jst = new Date(Date.now() + 9 * 3600 * 1000);
  const at = (monthsAgo) => {
    const d = new Date(Date.UTC(jst.getUTCFullYear(), jst.getUTCMonth() - monthsAgo, 15));
    return d.toISOString().slice(0, 10);
  };
  const entries = [
    { name: FUND_NAMES[35], gross: 5000, monthsAgo: 3 },
    { name: FUND_NAMES[0], gross: 2000, monthsAgo: 6 },
  ];
  return entries.map(({ name, gross, monthsAgo }, index) => {
    const taxes = Math.floor(gross * 0.20315);
    return {
      id: `fund-distribution-${index + 1}`,
      settlement_date: at(monthsAgo),
      product: '投資信託',
      account: '特定',
      security_code: '',
      security_name: name,
      unit_price: gross,
      shares: 1,
      dividends_before_tax: gross,
      taxes,
      net_amount_received: gross - taxes,
      created_at: '2026-01-01T00:00:00Z',
      updated_at: '2026-01-01T00:00:00Z',
    };
  });
}

// 取引明細のタブ。ラベルは画面の表示と同じ
const RECEIPT_TAB = {
  stock: '国内株式',
  fund: '投資信託',
};

export const SCREENS = [
  ...['all', 'stock', 'fund'].map((tab) => ({
    key: `performance-${tab}`,
    label: `損益・${{ all: 'すべて', stock: '国内株式', fund: '投資信託' }[tab]}`,
    path: `/performance?tab=${tab}`,
    fixedTime: '2026-12-10T03:00:00Z',
    ready: ['[data-testid="performance-rows"]'],
    scroll: true,
  })),
  {
    key: 'performance-sale',
    label: '損益・売った場合の試算',
    path: '/performance?tab=stock',
    fixedTime: '2026-12-10T03:00:00Z',
    ready: ['[data-testid="performance-rows"]'],
    prepare: async (page) => {
      await page.getByTestId('select-losses').filter({ visible: true }).click();
      await page.getByTestId('sale-bar').waitFor();
    },
    scroll: true,
  },
  {
    key: 'home',
    label: 'ホーム',
    path: '/',
    ready: ['[data-testid="home-overview"]'],
  },
  {
    key: 'home-dividend-tip',
    label: 'ホーム・配当グラフの月の内訳',
    path: '/',
    fixedTime: '2026-12-10T03:00:00Z',
    ready: ['[data-testid="home-dividend-card"] [role="slider"]'],
    prepare: async (page) => {
      const slider = page.getByTestId('home-dividend-card').getByRole('slider');
      await slider.press('End');
      for (let month = 12; month > 6; month--) await slider.press('ArrowLeft');
    },
  },
  {
    key: 'asset-all',
    label: '資産管理・すべて',
    path: '/assetbalance',
    loaded: ['[data-testid="asset-kind-tabs"]'],
    ready: ['[data-testid="asset-merged-table"] tbody tr', '[data-testid="asset-merged-list"] li'],
    prepare: async (page) => {
      await page.getByRole('tab', { name: /すべて/ }).click();
    },
    scroll: true,
  },
  {
    key: 'asset-stock',
    label: '資産管理・国内株式',
    path: '/assetbalance',
    loaded: ['[data-testid="asset-kind-tabs"]'],
    ready: ['[data-testid="asset-holdings-table"] tbody tr', '[data-testid="asset-holdings-list"] li'],
    prepare: async (page) => {
      await page.getByRole('tab', { name: /国内株式/ }).click();
    },
    scroll: true,
  },
  {
    key: 'asset-stock-detail',
    label: '資産管理・国内株式・詳細',
    path: '/assetbalance',
    loaded: ['[data-testid="asset-kind-tabs"]'],
    ready: ['[data-testid="asset-holdings-table"] tbody tr', '[data-testid="asset-holdings-list"] li'],
    prepare: async (page) => {
      await page.getByRole('tab', { name: /国内株式/ }).click();
      await page.getByTestId('asset-compact-row')
        .filter({ hasText: '架空先端産業技術研究開発機構' })
        .getByTestId('asset-row-button').click();
      await page.getByTestId('asset-holding-dialog').waitFor({ state: 'visible' });
    },
  },
  {
    key: 'asset-fund',
    label: '資産管理・投資信託',
    path: '/assetbalance',
    loaded: ['[data-testid="asset-kind-tabs"]'],
    ready: ['[data-testid="asset-fund-table"] tbody tr', '[data-testid="asset-fund-list"] li'],
    prepare: async (page) => {
      await page.getByRole('tab', { name: /投資信託/ }).click();
    },
    scroll: true,
  },
  {
    key: 'asset-fund-detail',
    label: '資産管理・投資信託・詳細',
    path: '/assetbalance',
    loaded: ['[data-testid="asset-kind-tabs"]'],
    ready: ['[data-testid="asset-fund-table"] tbody tr', '[data-testid="asset-fund-list"] li'],
    prepare: async (page) => {
      await page.getByRole('tab', { name: /投資信託/ }).click();
      await page.getByTestId('asset-compact-row')
        .filter({ hasText: '架空・世界革新テクノロジー株式インデックスファンド＜購入・換金手数料なし＞' })
        .getByTestId('asset-row-button').click();
      await page.getByTestId('asset-fund-dialog').waitFor({ state: 'visible' });
    },
  },
  {
    key: 'asset-composition',
    label: '資産管理・構成比',
    path: '/assetbalance/composition',
    ready: ['[data-testid="comp-row"]'],
  },
  {
    key: 'receipts-dividend',
    label: '取引明細・配当・分配金',
    path: '/receipts',
    ready: ['[data-testid="receipt-table-card"] tbody tr'],
    scroll: true,
  },
  {
    key: 'receipts-dividend-filtered',
    label: '取引明細・配当・分配金・銘柄絞り込み',
    path: '/receipts',
    loaded: ['[data-testid="receipts-workspace"]'],
    ready: ['[data-testid="list-total-details"]'],
    prepare: async (page) => {
      const pcInput = page.getByPlaceholder('銘柄名・コード');
      if (await pcInput.first().isVisible()) {
        await pcInput.first().fill('9904');
      } else {
        await page.getByTestId('receipts-search-sheet-entry').click();
        const sheet = page.getByTestId('receipts-search-sheet');
        await sheet.getByPlaceholder('銘柄名・コード').fill('9904');
        await sheet.getByTestId('search-dialog-search').click();
      }
    },
    scroll: true,
  },
  {
    key: 'receipts-stock',
    label: '取引明細・国内株式',
    path: '/receipts',
    loaded: ['[data-testid="receipts-workspace"]'],
    ready: ['[data-testid="receipt-table-card"] tbody tr'],
    prepare: async (page) => {
      await page.getByRole('tab', { name: new RegExp(RECEIPT_TAB.stock) }).click();
    },
    scroll: true,
  },
  {
    key: 'receipts-stock-detail',
    label: '取引明細・国内株式・詳細',
    path: '/receipts',
    loaded: ['[data-testid="receipts-workspace"]'],
    ready: ['[data-testid="receipt-card-list"] [data-testid="receipt-card"]'],
    prepare: async (page) => {
      await page.getByRole('tab', { name: new RegExp(RECEIPT_TAB.stock) }).click();
      await page.getByTestId('receipt-row-button').first().click();
      await page.getByTestId('receipt-detail-dialog').waitFor({ state: 'visible' });
    },
  },
  {
    key: 'receipts-fund',
    label: '取引明細・投資信託',
    path: '/receipts',
    loaded: ['[data-testid="receipts-workspace"]'],
    ready: ['[data-testid="receipt-table-card"] tbody tr'],
    prepare: async (page) => {
      await page.getByRole('tab', { name: new RegExp(RECEIPT_TAB.fund) }).click();
    },
    scroll: true,
  },
  {
    key: 'receipts-fund-detail',
    label: '取引明細・投資信託・詳細',
    path: '/receipts',
    loaded: ['[data-testid="receipts-workspace"]'],
    ready: ['[data-testid="receipt-card-list"] [data-testid="receipt-card"]'],
    prepare: async (page) => {
      await page.getByRole('tab', { name: new RegExp(RECEIPT_TAB.fund) }).click();
      await page.getByTestId('receipt-row-button').first().click();
      await page.getByTestId('receipt-detail-dialog').waitFor({ state: 'visible' });
    },
  },
  {
    key: 'search',
    label: '銘柄検索',
    path: '/search?code=9901',
    // 検索結果は銘柄名の見出し(h2)で出る
    ready: ['h2'],
  },
  {
    key: 'settings',
    label: '設定',
    path: '/settings',
    ready: ['#login-history tbody tr', '#devices li', '#operation-log li'],
    scroll: true,
  },
  {
    key: 'settings-login-history',
    label: '設定・ログイン履歴と登録端末',
    path: '/settings',
    ready: ['#login-history tbody tr', '#devices li', '#operation-log li'],
    prepare: async (page) => {
      await page.locator('#login-history').scrollIntoViewIfNeeded();
    },
    scroll: true,
  },
  {
    key: 'csv',
    label: 'CSV管理',
    path: '/csv',
    ready: ['[data-testid="csv-fetch-button"]'],
    scroll: true,
  },
  {
    key: 'login',
    label: 'ログイン(ログアウト状態)',
    path: '/login',
    ready: ['h1'],
    // ログアウト状態は session が 401 のとき
    anonymous: true,
  },
  {
    key: 'admin-logins',
    label: 'ログイン一覧(管理者)',
    path: '/admin/logins',
    ready: ['[data-testid="admin-login-table"] tbody tr', '[data-testid="admin-login-list"] li'],
    admin: true,
    scroll: true,
  },
  {
    key: 'admin-logins-empty',
    label: 'ログイン一覧(管理者)・検索0件',
    path: '/admin/logins',
    loaded: ['[data-testid="admin-login-table"] tbody tr', '[data-testid="admin-login-list"] li'],
    ready: ['[data-testid="empty-state"]'],
    admin: true,
    prepare: async (page) => {
      const pcSearch = page.getByRole('searchbox', { name: 'メール・場所で検索' });
      if (await pcSearch.count()) {
        await pcSearch.fill('no-matching-login');
      } else {
        await page.getByTestId('admin-login-search-entry').click();
        await page.getByTestId('admin-login-search-input').fill('no-matching-login');
        await page.getByTestId('search-dialog-search').click();
      }
    },
  },
];

// モック以外の通信を失敗させる。本番への通信が混ざらないようにする
async function installGuards(context) {
  const unexpected = [];
  // 登録が後のものが優先される。全部の通信を一旦通し、その後に API だけを止める
  await context.route('**/*', async (route) => {
    const url = route.request().url();
    if (!url.startsWith('http://127.0.0.1')) {
      unexpected.push(url);
      await route.abort();
      return;
    }
    await route.continue();
  });
  await context.route(/\/api\//, async (route) => {
    unexpected.push(route.request().url());
    await route.abort();
  });
  return unexpected;
}

async function installMocks(context, { anonymous, admin }) {
  const stocks = assetBalances();
  const funds = fundBalances();
  const currentDividends = dividends(CURRENT_YEAR);
  const previousDividends = dividends(PREVIOUS_YEAR);
  const domesticStocks = domesticStockTransactions();
  const mutualFunds = mutualFundTransactions();

  await context.route('**/api/v1/security-performance', (route) =>
    route.fulfill(json(securityPerformance())),
  );

  await context.route(/\/api\/v1\/session$/, (route) =>
    route.fulfill(anonymous ? json({ message: 'unauthorized' }, 401) : json({ ...MOCK_USER, is_admin: Boolean(admin) })),
  );
  await context.route(/\/api\/v1\/admin\/logins(?:\?.*)?$/, (route) => {
    const params = new URL(route.request().url()).searchParams;
    if (!admin) return route.fulfill(json({ error: { code: 'FORBIDDEN', message: '管理者権限が必要です' } }, 403));
    const all = adminLogins();
    const q = (params.get('q') ?? '').toLowerCase().split(/\s+/).filter(Boolean);
    const email = (params.get('email') ?? '').toLowerCase();
    const place = (params.get('place') ?? '').toLowerCase();
    const rows = all.filter((row) => {
      const location = `${row.country ?? ''} ${row.region ?? ''}`.toLowerCase();
      return row.email.toLowerCase().includes(email) && location.includes(place)
        && q.every((token) => `${row.email} ${location}`.toLowerCase().includes(token));
    });
    const key = params.get('sort_by') ?? 'occurred_at';
    const value = (row) => key === 'place' ? `${row.country ?? ''} ${row.region ?? ''}` : row[key];
    rows.sort((a, b) => String(value(a)).localeCompare(String(value(b))) * (params.get('sort_order') === 'asc' ? 1 : -1));
    const page = Number(params.get('page') ?? 1);
    const per_page = Number(params.get('per_page') ?? 50);
    return route.fulfill(json({ data: rows.slice((page - 1) * per_page, page * per_page), total: rows.length, page, per_page }));
  });
  await context.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(stocks.rows, { summary: stocks.summary }))),
  );
  await context.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(funds.rows, { summary: funds.summary }))),
  );
  await context.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) => {
    const url = new URL(route.request().url());
    if (url.searchParams.get('product') === '投資信託') {
      const rows = fundDistributionRows();
      const sum = (key) => rows.reduce((total, row) => total + row[key], 0);
      return route.fulfill(
        json(
          paginated(rows, {
            summary: {
              total_dividends_before_tax: sum('dividends_before_tax'),
              total_taxes: sum('taxes'),
              total_net_amount_received: sum('net_amount_received'),
            },
          }),
        ),
      );
    }
    const year = url.searchParams.get('year');
    const perPage = Number(url.searchParams.get('per_page') ?? '0');
    const rows =
      year === String(PREVIOUS_YEAR) ? previousDividends.rows : currentDividends.rows;
    const summary =
      year === String(PREVIOUS_YEAR) ? previousDividends.summary : currentDividends.summary;
    // per_page を指定する要求(直近の入金)は先頭から切り出す
    const data = perPage > 0 ? rows.slice(0, perPage) : rows;
    return route.fulfill(json(paginated(data, { summary })));
  });
  await context.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(domesticStocks.rows, { summary: domesticStocks.summary }))),
  );
  await context.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(mutualFunds.rows, { summary: mutualFunds.summary }))),
  );
  await context.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json(dividendEstimates())),
  );
  await context.route(/\/api\/v1\/stocks(?:\?.*)?$/, (route) => {
    const url = new URL(route.request().url());
    return route.fulfill(json(stock(url.searchParams.get('query'))));
  });
  await context.route(/\/api\/v1\/login-history(?:\?.*)?$/, (route) => {
    const params = new URL(route.request().url()).searchParams;
    const limit = Number(params.get('limit') ?? 10);
    const offset = Number(params.get('offset') ?? 0);
    const rows = loginHistory().data;
    return route.fulfill(json({ data: rows.slice(offset, offset + limit) }));
  });
  await context.route(/\/api\/v1\/devices$/, (route) => route.fulfill(json(deviceList())));
  await context.route(/\/api\/v1\/operation-logs(?:\?.*)?$/, (route) =>
    (() => {
      const params = new URL(route.request().url()).searchParams;
      const limit = Number(params.get('limit') ?? 10);
      const offset = Number(params.get('offset') ?? 0);
      const rows = Array.from({ length: 35 }, (_, index) => {
        const kind = index % 4;
        return {
          occurred_at: new Date(Date.UTC(2026, 10, 19, 3) - index * 86_400_000).toISOString(),
          operation: ['csv_delete', 'logout_all', 'device_revoke'][kind % 3],
          target:
            kind === 0
              ? ['dividends', 'domestic_stocks', 'mutualfunds', 'asset_balances', 'fund_balances'][
                  Math.floor(index / 4) % 5
                ]
              : ['account', 'sessions', 'device'][kind - 1],
          count: 1_200 + index * 137,
        };
      });
      return route.fulfill(json({ data: rows.slice(offset, offset + limit) }));
    })(),
  );
  await context.route(/\/api\/v1\/notification-settings$/, (route) =>
    route.fulfill(json({ login_notify_enabled: true })),
  );
  await context.route(/\/api\/v1\/csv-kinds\/stats$/, (route) =>
    route.fulfill(
      json({
        kinds: [
          {
            kind: 'assetbalance',
            label: '資産管理(国内株式)',
            count: 22,
            latest_imported_at: '2026-10-31T00:12:00Z',
          },
          {
            kind: 'fundbalance',
            label: '資産管理(投資信託)',
            count: 8,
            latest_imported_at: '2026-10-31T00:12:00Z',
          },
          {
            kind: 'dividend',
            label: '取引明細(配当・分配金)',
            count: 64,
            latest_imported_at: '2026-10-29T09:44:00Z',
          },
          {
            kind: 'domesticstock',
            label: '取引明細(国内株式)',
            count: 41,
            latest_imported_at: '2026-10-20T04:00:00Z',
          },
          {
            kind: 'mutualfund',
            label: '取引明細(投資信託)',
            count: 0,
          },
        ],
      }),
    ),
  );
}

// ログイン履歴・登録端末の撮影用データ。12件以上の履歴・長いブラウザ名・5台以上の端末
// 表にない国・地域(XX/Atlantis)も1件入れて、そのまま出すことを確かめる
function loginHistory() {
  const rows = [
    ['2026-10-31T00:12:00Z', 'success', 'JP', 'Tokyo', 'chrome', 'windows'],
    ['2026-10-30T15:03:00Z', 'new_device', 'JP', 'Osaka', 'safari', 'ios'],
    ['2026-10-29T09:44:00Z', 'success', 'JP', 'Tokyo', 'edge', 'windows'],
    ['2026-10-28T22:18:00Z', 'location_changed', 'US', 'California', 'firefox', 'linux'],
    ['2026-10-27T11:05:00Z', 'success', 'JP', 'Fukuoka', 'chrome', 'android'],
    ['2026-10-26T08:31:00Z', 'failure', null, null, 'chrome', 'windows'],
    ['2026-10-25T19:52:00Z', 'success', 'JP', 'Hokkaido', 'safari', 'macos'],
    [
      '2026-10-24T13:20:00Z',
      'success',
      'JP',
      'Tokyo',
      'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0 とても長いブラウザ名の表示確認用',
      'Windows 10 Pro 64ビット版とても長いOS名の表示確認用',
    ],
    ['2026-10-23T07:11:00Z', 'new_device', 'JP', 'Aichi', 'firefox', 'linux'],
    ['2026-10-22T18:40:00Z', 'success', 'JP', 'Kyoto', 'chrome', 'macos'],
    ['2026-10-21T12:26:00Z', 'location_changed', 'KR', 'Seoul', 'safari', 'ios'],
    ['2026-10-20T05:59:00Z', 'success', null, null, null, null],
    ['2026-10-20T04:00:00Z', 'success', 'XX', 'Atlantis', 'vivaldi', 'freebsd'],
    ['2026-10-19T21:14:00Z', 'success', 'JP', 'Okinawa', 'edge', 'windows'],
  ];
  return {
    data: rows.map(([occurred_at, result, country, region, browser, os]) => ({
      occurred_at,
      result,
      country,
      region,
      browser,
      os,
    })),
  };
}

function deviceList() {
  const rows = [
    ['device-1', '2026-10-31T00:12:00Z', 'JP', 'Tokyo', 'chrome', 'windows', true],
    ['device-2', '2026-10-30T15:03:00Z', 'JP', 'Osaka', 'safari', 'ios', false],
    ['device-3', '2026-10-28T22:18:00Z', 'US', 'California', 'firefox', 'linux', false],
    ['device-4', '2026-10-25T19:52:00Z', 'JP', 'Hokkaido', 'safari', 'macos', false],
    [
      'device-5',
      '2026-10-24T13:20:00Z',
      'JP',
      'Tokyo',
      'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0 とても長いブラウザ名の表示確認用',
      'Windows 10 Pro 64ビット版とても長いOS名の表示確認用',
      false,
    ],
    ['device-6', '2026-10-21T12:26:00Z', 'KR', 'Seoul', 'chrome', 'android', false],
    ['device-7', '2026-10-20T04:00:00Z', 'XX', 'Atlantis', 'vivaldi', 'freebsd', false],
  ];
  return {
    data: rows.map(([id, last_used_at, country, region, browser, os, is_current]) => ({
      id,
      last_used_at,
      country,
      region,
      browser,
      os,
      is_current,
    })),
  };
}

export async function prepareContext(context, { anonymous, admin }) {
  const unexpected = await installGuards(context);
  await installMocks(context, { anonymous, admin });
  return unexpected;
}

export function adminLogins() {
  return Array.from({ length: 64 }, (_, index) => {
    if (index === 3) {
      return {
        occurred_at: new Date(Date.UTC(2026, 9, 31, 0, 12) - index * 3600000).toISOString(),
        email: `user${String(index).padStart(2, '0')}@example.com`,
        result: 'success',
        country: 'XX',
        region: 'Atlantis',
        browser: 'vivaldi',
        os: 'freebsd',
      };
    }
    return {
      occurred_at: new Date(Date.UTC(2026, 9, 31, 0, 12) - index * 3600000).toISOString(),
      email: index % 5 === 0
        ? `long.email.for.administrator.login.history.display.check.${index}@example.com`
        : `user${String(index).padStart(2, '0')}@example.com`,
      result: ['success', 'new_device', 'location_changed', 'failure'][index % 4],
      country: index % 7 === 0 ? null : 'JP',
      region: [null, 'Tokyo', 'Osaka', 'Hokkaido'][index % 4],
      browser: ['chrome', 'safari', 'edge', 'firefox'][index % 4],
      os: ['windows', 'ios', 'macos', 'linux'][index % 4],
    };
  });
}
