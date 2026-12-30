import type { Browser, Locator, Page } from '@playwright/test';
import { expect, test, json, paginated, mockSession } from '../support/test';
import AxeBuilder from '@axe-core/playwright';
import { listTotal } from '../support/layout';

const ROUTES = {
  authMe: /\/api\/v1\/session$/,
  dividends: /\/api\/v1\/dividends(?:\?.*)?$/,
  domesticStocks: /\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/,
  mutualfunds: /\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/,
  assetBalances: /\/api\/v1\/asset-balances(?:\?.*)?$/,
  fundBalances: /\/api\/v1\/fund-balances(?:\?.*)?$/,
  stock: /\/api\/v1\/stocks(?:\?.*)?$/,
  dividendPerShare: /\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/,
};

const EMPTY_PAGE = { data: [], total: 0, page: 1, per_page: 0 };

const DIVIDEND_ROW = {
  id: '00000000-0000-0000-0000-000000000001',
  settlement_date: '2024-03-01',
  product: '特定口座',
  account: 'SBI証券',
  security_code: '9904',
  security_name: '架空自動車',
  unit_price: '30.0',
  shares: '100',
  dividends_before_tax: '3000',
  taxes: '609',
  net_amount_received: '2391',
  created_at: '2024-03-01T00:00:00Z',
};

const NEGATIVE_DOMESTIC_ROW = {
  id: '00000000-0000-0000-0000-000000000004',
  trade_date: '2024-02-01',
  settlement_date: '2024-02-03',
  account: 'SBI証券',
  security_code: '9905',
  security_name: '架空ゲーム',
  shares: 10,
  asked_price: 5000,
  proceeds: 55000,
  purchase_price: 5000,
  realized_profit_and_loss: -8000,
  taxes: 0,
  realized_profit_and_loss_after_tax: -8000,
  created_at: '2024-02-01T00:00:00Z',
};

const ASSET_ROW = {
  id: 'asset-balance-1',
  created_at: '2026-01-01T00:00:00Z',
  security_code: '9904',
  security_name: '架空自動車',
  shares: 100,
  average_purchase_price: 2500,
  total_purchase_amount: 250000,
  current_price: 2600,
  daily_change: 50,
  market_value: 260000,
  profit_loss_rate: 4.0,
};

const FUND_ROW = {
  id: 'fund-balance-1',
  created_at: '2026-01-01T00:00:00Z',
  fund_name: '架空バランスファンド',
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

const MOCK_STOCK = {
  date: '2024-03-01',
  code: '9905',
  name: '架空ゲーム',
  market_category: 'プライム',
  current_price: 2600,
  prev_close: 2550,
  price_as_of: '2026-10-20',
};

const PC = { width: 1280, height: 800 };
const MOBILE = { width: 390, height: 844 };

async function mockEmptyLists(page: Page) {
  await page.route(ROUTES.dividends, (route) => route.fulfill(json(EMPTY_PAGE)));
  await page.route(ROUTES.domesticStocks, (route) => route.fulfill(json(EMPTY_PAGE)));
  await page.route(ROUTES.mutualfunds, (route) => route.fulfill(json(EMPTY_PAGE)));
  await page.route(ROUTES.assetBalances, (route) => route.fulfill(json(EMPTY_PAGE)));
  await page.route(ROUTES.fundBalances, (route) => route.fulfill(json(EMPTY_PAGE)));
  await page.route(ROUTES.stock, (route) => route.fulfill(json([])));
  await page.route(ROUTES.dividendPerShare, (route) => route.fulfill(json({ items: [] })));
}

async function mockReceiptsData(page: Page) {
  await page.route(ROUTES.dividends, (route) =>
    route.fulfill(json(paginated([DIVIDEND_ROW]))),
  );
  await page.route(ROUTES.domesticStocks, (route) =>
    route.fulfill(json(paginated([NEGATIVE_DOMESTIC_ROW]))),
  );
  await page.route(ROUTES.mutualfunds, (route) => route.fulfill(json(EMPTY_PAGE)));
}

async function mockAssetData(page: Page) {
  await page.route(ROUTES.assetBalances, (route) =>
    route.fulfill(json(paginated([ASSET_ROW]))),
  );
  await page.route(ROUTES.fundBalances, (route) =>
    route.fulfill(json(paginated([FUND_ROW]))),
  );
  await page.route(ROUTES.dividendPerShare, (route) =>
    route.fulfill(
      json({
        items: [
          {
            security_code: '9904',
            dividend_per_share: 90,
            status: 'ok',
            fetched_at: '2026-01-01T00:00:00Z',
            is_stale: false,
          },
        ],
      }),
    ),
  );
}

interface AxeExclusion {
  issue: number;
  rule: string;
  target: string;
  labelPrefix: string;
}

const AXE_EXCLUSIONS: AxeExclusion[] = [];

const AXE_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

async function scanAxe(page: Page, label: string) {
  const results = await new AxeBuilder({ page }).withTags(AXE_TAGS).analyze();
  const applied: string[] = [];
  const remaining = results.violations
    .filter((v) => v.impact === 'critical' || v.impact === 'serious' || v.impact === 'moderate')
    .map((v) => {
      const nodes = v.nodes.filter((n) => {
        const target = (n.target ?? []).join(' ');
        const html = n.html ?? '';
        const hit = AXE_EXCLUSIONS.find(
          (e) =>
            e.rule === v.id &&
            label.startsWith(e.labelPrefix) &&
            (target.includes(e.target) || html.includes(e.target)),
        );
        if (hit) {
          applied.push(`#${hit.issue} ${v.id} ${target}`);
          return false;
        }
        return true;
      });
      return { ...v, nodes };
    })
    .filter((v) => v.nodes.length > 0);
  const minor = results.violations.filter((v) => v.impact === 'minor');
  if (minor.length > 0) {
    console.log(
      `[minor] ${label}: ` +
        minor.map((v) => `${v.id}(${(v.nodes ?? []).length})`).join(', '),
    );
  }
  for (const a of applied) {
    console.log(`[除外] ${label}: ${a}`);
  }
  expect(
    remaining,
    `[${label}] ` +
      remaining
        .map(
          (v) =>
            `[${v.impact}] ${v.id}: ${v.nodes.map((n) => (n.target ?? []).join(' ')).join(' / ')}`,
        )
        .join('\n'),
  ).toHaveLength(0);
}

async function scanBothViewports(
  page: Page,
  label: string,
  go: () => Promise<void>,
  waitNetworkIdle = true,
  assertState?: () => Promise<void>,
) {
  for (const [name, size] of [['PC', PC], ['mobile', MOBILE]] as const) {
    await page.setViewportSize(size);
    await go();
    if (waitNetworkIdle) {
      await page.waitForLoadState('networkidle');
      await page.waitForTimeout(400);
    } else {
      await page.waitForTimeout(900);
    }
    if (assertState) {
      await assertState();
    }
    await scanAxe(page, `${label}(${name})`);
  }
  await page.setViewportSize(PC);
}

test('ホームに moderate 以上の WCAG 違反がない', async ({ page }) => {
  await mockSession(page);
  await mockEmptyLists(page);
  await scanBothViewports(page, 'ホーム', () => page.goto('/'));
});

test('銘柄検索に moderate 以上の WCAG 違反がない', async ({ page }) => {
  await mockSession(page);
  await mockEmptyLists(page);
  await page.route(ROUTES.stock, (route) => route.fulfill(json(MOCK_STOCK)));
  await scanBothViewports(page, '銘柄検索(空)', () => page.goto('/search'));
  await page.setViewportSize(PC);
  await page.goto('/search');
  await page.waitForLoadState('networkidle');
  await page.getByRole('searchbox', { name: /\S/ }).fill('9905');
  await page.keyboard.press('Enter');
  await expect(page.getByText('架空ゲーム').first()).toBeVisible({ timeout: 10000 });
  await scanAxe(page, '銘柄検索(結果あり,PC)');
  await page.setViewportSize(MOBILE);
  await page.waitForTimeout(400);
  await scanAxe(page, '銘柄検索(結果あり,mobile)');
  await page.setViewportSize(PC);
});

test('資産管理に moderate 以上の WCAG 違反がない', async ({ page }) => {
  await mockSession(page);
  await mockEmptyLists(page);
  await scanBothViewports(
    page,
    '資産管理(空)',
    () => page.goto('/assetbalance'),
    true,
    () =>
      expect(page.getByTestId('empty-state').getByRole('heading').first()).toBeVisible({
        timeout: 10000,
      }),
  );
  await mockAssetData(page);
  await scanBothViewports(
    page,
    '資産管理(データあり)',
    () => page.goto('/assetbalance'),
    true,
    () => expect(listTotal(page)).toBeVisible({ timeout: 10000 }),
  );
});

test('資産管理の取得失敗と読み込み中に moderate 以上の WCAG 違反がない', async ({
  page,
}) => {
  await mockSession(page);
  await mockEmptyLists(page);
  await page.route(ROUTES.assetBalances, (route) =>
    route.fulfill(json({ error: '取得に失敗しました' }, 500)),
  );
  await scanBothViewports(
    page,
    '資産管理(取得失敗)',
    () => page.goto('/assetbalance'),
    true,
    () => expect(page.getByTestId('list-load-error')).toBeVisible({ timeout: 10000 }),
  );
  await page.unroute(ROUTES.assetBalances);
  await page.route(ROUTES.assetBalances, () => {});
  await scanBothViewports(
    page,
    '資産管理(読み込み中)',
    () => page.goto('/assetbalance'),
    false,
    async () => {
      await expect(page.getByTestId('list-skeleton')).toBeVisible({ timeout: 10000 });
      await expect(page.getByTestId('list-skeleton')).toHaveAttribute('role', 'status');
    },
  );
});

test('取引明細の3タブに moderate 以上の WCAG 違反がない', async ({ page }) => {
  await mockSession(page);
  await mockEmptyLists(page);
  await mockReceiptsData(page);
  const tabs = [
    { label: '配当・分配金', id: 'tab-dividend', visible: DIVIDEND_ROW.security_name },
    { label: '国内株式', id: 'tab-domesticstock', visible: NEGATIVE_DOMESTIC_ROW.security_name },
    { label: '投資信託', id: 'tab-mutualfund' },
  ];
  for (const [name, size] of [['PC', PC], ['mobile', MOBILE]] as const) {
    await page.setViewportSize(size);
    await page.goto('/receipts');
    await page.waitForLoadState('networkidle');
    for (const tab of tabs) {
      // 見えている側のタブを押す(スマホは集計の下、PC はページ上部)
      await page.getByRole('tab', { name: tab.label }).click();
      await expect(page.getByRole('tab', { name: tab.label })).toHaveAttribute('aria-selected', 'true');
      const panel = page.locator(`#tabpanel-${tab.id.replace('tab-', '')}`);
      const content = tab.visible ? panel.getByText(tab.visible) : panel.getByTestId('empty-state');
      await expect(content.filter({ visible: true }).first()).toBeVisible({ timeout: 10000 });
      await scanAxe(page, `取引明細${tab.label}(${name})`);
    }
  }
  await page.setViewportSize(PC);
});

test('取引明細の取得失敗と読み込み中に moderate 以上の WCAG 違反がない', async ({
  page,
}) => {
  await mockSession(page);
  await mockEmptyLists(page);
  await page.route(ROUTES.dividends, (route) =>
    route.fulfill(json({ error: '取得に失敗しました' }, 500)),
  );
  await scanBothViewports(
    page,
    '取引明細(取得失敗)',
    () => page.goto('/receipts'),
    true,
    () => expect(page.getByTestId('list-load-error')).toBeVisible({ timeout: 10000 }),
  );
  await page.unroute(ROUTES.dividends);
  await page.route(ROUTES.dividends, () => {});
  await scanBothViewports(
    page,
    '取引明細(読み込み中)',
    () => page.goto('/receipts'),
    false,
    async () => {
      await expect(page.getByTestId('list-skeleton')).toBeVisible({ timeout: 10000 });
      await expect(page.getByTestId('list-skeleton')).toHaveAttribute('role', 'status');
    },
  );
});

test('取引明細の検索と条件を足す小窓に moderate 以上の WCAG 違反がない', async ({ page }) => {
  await mockSession(page);
  await mockEmptyLists(page);
  await mockReceiptsData(page);
  await mockAssetData(page);
  for (const [name, size] of [['PC', PC], ['mobile', MOBILE]] as const) {
    await page.setViewportSize(size);
    await page.goto('/receipts');
    await page.waitForLoadState('networkidle');
    await page.waitForTimeout(400);
    await expect(page.getByRole('search')).toBeVisible({ timeout: 10000 });
    await scanAxe(page, `取引明細の検索(${name})`);
    // 条件を足すの小窓・シートを開いた状態もスキャンする
    if (name === 'PC') {
      await page.getByRole('button', { name: /^口座 / }).click();
      await expect(page.getByRole('dialog', { name: '口座を選ぶ' })).toBeVisible({
        timeout: 10000,
      });
    } else {
      await page.getByTestId('receipts-search-sheet-entry').click();
      await expect(page.getByRole('dialog', { name: '条件・並べ替え' })).toBeVisible({
        timeout: 10000,
      });
    }
    await scanAxe(page, `条件を足すの小窓(${name})`);
    await page.keyboard.press('Escape');
    await page.goto('/assetbalance');
    await page.waitForLoadState('networkidle');
    await page.waitForTimeout(400);
    // 資産管理の検索入力は行がある時だけ描画されるので
    // 空・取得失敗だと入力欄が無くスキャンが黙って飛ばされる。
    if (name === 'PC') {
      await expect(page.getByTestId('asset-search-input-pc')).toBeVisible({ timeout: 10000 });
    } else {
      await expect(page.getByTestId('asset-search-input-inline')).toBeVisible();
      await page.getByTestId('asset-search-sheet-entry').click();
      await expect(page.getByTestId('asset-search-sheet')).toBeVisible({ timeout: 10000 });
    }
    await scanAxe(page, `資産フィルター(${name})`);
    await page.keyboard.press('Escape');
  }
  await page.setViewportSize(PC);
});

test('ログインと404に moderate 以上の WCAG 違反がない', async ({ page }) => {
  await page.unrouteAll({ behavior: 'wait' });
  await page.route(ROUTES.authMe, (route) => route.fulfill(json({}, 401)));
  await scanBothViewports(page, 'ログイン', () => page.goto('/login'), true, () =>
    expect(page.getByRole('button', { name: /Googleでログイン/ })).toBeVisible({ timeout: 10000 }),
  );
  await mockSession(page);
  await scanBothViewports(page, '404', () => page.goto('/no-such-page-xyz'), true, () =>
    expect(page.getByRole('heading', { name: '404 - ページが見つかりません' })).toBeVisible({
      timeout: 10000,
    }),
  );
});

test('ダークテーマの主要画面に moderate 以上の WCAG 違反がない', async ({ page }) => {
  await mockSession(page);
  await mockEmptyLists(page);
  await mockReceiptsData(page);
  await mockAssetData(page);
  await page.route(ROUTES.stock, (route) => route.fulfill(json(MOCK_STOCK)));
  await page.addInitScript(() => {
    localStorage.setItem('setting_theme', 'dark');
  });
  await scanBothViewports(page, 'ダーク(ホーム)', () => page.goto('/'));
  await scanBothViewports(page, 'ダーク(銘柄検索)', () => page.goto('/search'));
  await scanBothViewports(page, 'ダーク(取引明細)', () => page.goto('/receipts'));
  await scanBothViewports(page, 'ダーク(資産管理)', () => page.goto('/assetbalance'), true, () =>
    expect(listTotal(page)).toBeVisible({ timeout: 10000 }),
  );
  await scanBothViewports(page, 'ダーク(設定)', () => page.goto('/settings'));
  // ログイン画面は未ログインのときだけ出るので、認証モックを 401 に差し替える
  await page.unrouteAll({ behavior: 'wait' });
  await page.route(ROUTES.authMe, (route) => route.fulfill(json({}, 401)));
  await scanBothViewports(page, 'ダーク(ログイン)', () => page.goto('/login'), true, () =>
    expect(page.getByRole('button', { name: /Googleでログイン/ })).toBeVisible({ timeout: 10000 }),
  );
});

// ダークでも全タブ・CSV 管理の文字色を color-contrast 含めて走査する

// .focus() は tabindex=-1 や順序外にも当たるため、Tab キーだけで到達できることを固定する
async function tabTo(page: Page, target: Locator, maxPresses = 250): Promise<void> {
  await expect(target).toBeVisible();
  const reached = () =>
    target
      .evaluate((el) => el === document.activeElement)
      .catch(() => false);
  for (let pressed = 0; pressed < maxPresses; pressed += 1) {
    if (await reached()) {
      return;
    }
    await page.keyboard.press('Tab');
  }
  expect(await reached(), `${maxPresses}回 Tab しても ${target} に届かなかった`).toBe(true);
}



test('フォーカスが見えてスキップリンクが使える', async ({ page }) => {
  await mockSession(page);
  await mockEmptyLists(page);
  await page.setViewportSize(PC);
  await page.goto('/receipts');
  await page.waitForLoadState('networkidle');
  await expect(page.getByRole('tab')).toHaveCount(3, { timeout: 10000 });
  await expect(page.getByRole('button', { name: 'メニュー' })).toBeVisible({ timeout: 10000 });
  const skip = page.locator('.skip-link');
  await skip.focus();
  await expect(skip).toBeFocused();
  const skipBox = await skip.boundingBox();
  expect(skipBox).not.toBeNull();
  expect(skipBox!.height).toBeGreaterThan(24);
  const csvLink = page.getByRole('navigation').getByRole('link', { name: 'CSV管理' });
  await tabTo(page, page.getByRole('link', { name: '証券Web トップ' }));
  await tabTo(page, page.getByRole('link', { name: '取引明細' }));
  await tabTo(page, csvLink);
  await expect(csvLink).toBeFocused();
  await tabTo(page, page.getByRole('button', { name: 'メニュー' }));

  // キーボードでタブへ移動した次の要素にもフォーカス表示が出る
  await tabTo(page, page.locator('button[role="tab"][id="tab-dividend"]'));
  await page.keyboard.press('Tab');
  const outline = await page.evaluate(() => {
    const el = document.activeElement;
    if (!el) {
      return 'none';
    }
    const style = getComputedStyle(el);
    return `${style.outlineStyle}/${style.outlineWidth}/${style.boxShadow.slice(0, 20)}`;
  });
  expect(outline).not.toMatch(/^none\/0px\/none/);
});

interface TargetOffender {
  tag: string;
  coversText: boolean;
  name: string;
  testid: string;
  cls: string;
  w: number;
  h: number;
}

interface TargetExclusion {
  issue: number;
  mobileOnly: boolean;
  match: (t: TargetOffender) => boolean;
}

const TARGET_EXCLUSIONS: TargetExclusion[] = [
  {
    issue: 2879,
    mobileOnly: false,
    // 密に並ぶ金額は隣の値や余白を押したときに誤コピーしないよう、文字の範囲だけで操作する。
    match: (t) => t.tag === 'BUTTON' && t.cls.split(' ').includes('copy-amount') && t.coversText,
  },
];

function targetExcluded(t: TargetOffender, mobile: boolean): number | null {
  const hit = TARGET_EXCLUSIONS.find((e) => (mobile || !e.mobileOnly) && e.match(t));
  return hit ? hit.issue : null;
}

async function collectSmallTargets(page: Page, min: number): Promise<TargetOffender[]> {
  return page.evaluate((threshold: number) => {
    const list: TargetOffender[] = [];
    const els = document.querySelectorAll(
      'button, a[href], input, select, textarea, [role="tab"]',
    );
    for (const el of Array.from(els)) {
      const h = el as HTMLElement;
      if (h.hasAttribute('disabled')) {
        continue;
      }
      if (h.getAttribute('aria-hidden') === 'true') {
        continue;
      }
      // 非選択のタブは roving tabindex で -1 だが、クリックで選べるので測る
      if (h.getAttribute('tabindex') === '-1' && h.getAttribute('role') !== 'tab') {
        continue;
      }
      const inputType = h.getAttribute('type');
      if (inputType === 'hidden') {
        continue;
      }
      const style = getComputedStyle(h);
      if (style.display === 'none' || style.visibility === 'hidden' || style.opacity === '0') {
        continue;
      }
      let rect = h.getBoundingClientRect();
      if (rect.width < 2 && rect.height < 2) {
        const label = h instanceof HTMLInputElement ? h.labels?.[0] : undefined;
        if (!label) {
          continue;
        }
        rect = label.getBoundingClientRect();
        if (rect.width < 2 && rect.height < 2) {
          continue;
        }
      }
      if (rect.width < threshold || rect.height < threshold) {
        const cls = h.className && typeof h.className === 'string' ? h.className : '';
        const range = document.createRange();
        range.selectNodeContents(h);
        const text = range.getBoundingClientRect();
        // Range はフォントの上下の余白も含むため、縦は実際の行の高さを測る。
        const lineHeight = parseFloat(style.lineHeight) || parseFloat(style.fontSize);
        list.push({
          tag: h.tagName,
          coversText: text.width > 0 && text.height > 0 &&
            rect.left <= text.left + 1 && rect.right >= text.right - 1 &&
            rect.height >= lineHeight - 1 && text.height < lineHeight * 2,
          name: (h.getAttribute('aria-label') ?? (h as HTMLElement).innerText ?? '').trim().slice(0, 32),
          testid: h.dataset.testid ?? '',
          cls: cls.slice(0, 80),
          w: Math.round(rect.width),
          h: Math.round(rect.height),
        });
      }
    }
    return list;
  }, min);
}

async function assertTargetSize(
  page: Page,
  size: { width: number; height: number },
  min: number,
) {
  await page.setViewportSize(size);
  const mobile = min >= 44;
  const routes: Array<[string, () => Promise<void>]> = [
    ['ホーム', () => page.goto('/')],
    ['銘柄検索', () => page.goto('/search')],
    [
      '資産管理',
      async () => {
        await page.goto('/assetbalance');
        await expect(listTotal(page)).toBeVisible({ timeout: 10000 });
      },
    ],
    [
      '取引明細(配当・分配金)',
      async () => {
        await page.goto('/receipts');
        await expect(
          page.getByText(DIVIDEND_ROW.security_name).filter({ visible: true }).first(),
        ).toBeVisible({ timeout: 10000 });
      },
    ],
    [
      '取引明細(国内株式)',
      async () => {
        // 見えている側のタブを押す(スマホは集計の下、PC はページ上部)
        await page.getByRole('tab', { name: '国内株式' }).click();
        await expect(
          page.getByRole('tab', { name: '国内株式' }),
        ).toHaveAttribute('aria-selected', 'true');
        await expect(
          page.getByText(NEGATIVE_DOMESTIC_ROW.security_name).filter({ visible: true }).first(),
        ).toBeVisible({ timeout: 10000 });
      },
    ],
  ];
  for (const [label, go] of routes) {
    await go();
    await page.waitForLoadState('networkidle');
    await page.waitForTimeout(500);
    const small = await collectSmallTargets(page, min);
    const remaining = small.filter((t) => targetExcluded(t, mobile) === null);
    for (const t of small) {
      const issue = targetExcluded(t, mobile);
      if (issue !== null) {
        console.log(`[除外] ${label}: #${issue} ${t.tag} "${t.name}" ${t.w}x${t.h}`);
      }
    }
    expect(
      remaining,
      `[${label}] ` +
        remaining.map((t) => `${t.tag} "${t.name}" ${t.w}x${t.h} (${t.testid})`).join('\n'),
    ).toHaveLength(0);
  }
  await page.setViewportSize(PC);
}

test('スマホで操作要素が44px以上ある(除外はIssue付き)', async ({ page }) => {
  await mockSession(page);
  await mockEmptyLists(page);
  await mockReceiptsData(page);
  await mockAssetData(page);
  await page.route(ROUTES.stock, (route) => route.fulfill(json(MOCK_STOCK)));
  await assertTargetSize(page, MOBILE, 44);
});

test('PC幅で操作要素が24px以上ある(除外はIssue付き)', async ({ page }) => {
  await mockSession(page);
  await mockEmptyLists(page);
  await mockReceiptsData(page);
  await mockAssetData(page);
  await page.route(ROUTES.stock, (route) => route.fulfill(json(MOCK_STOCK)));
  await assertTargetSize(page, PC, 24);
});

test('320px幅で横スクロールが出ない', async ({ page }) => {
  await mockSession(page);
  await mockEmptyLists(page);
  await mockReceiptsData(page);
  await page.setViewportSize({ width: 320, height: 800 });
  for (const url of ['/', '/search', '/assetbalance', '/receipts']) {
    await page.goto(url);
    await page.waitForLoadState('networkidle');
    await page.waitForTimeout(300);
    const width = await page.evaluate(() => document.scrollingElement?.scrollWidth ?? 0);
    expect(width, url).toBeLessThanOrEqual(320);
  }
  await page.setViewportSize(PC);
});

test('読み込み中が支援技術に伝わる', async ({ page }) => {
  await mockSession(page);
  await page.route(ROUTES.dividends, () => {});
  await page.route(ROUTES.domesticStocks, (route) => route.fulfill(json(EMPTY_PAGE)));
  await page.route(ROUTES.mutualfunds, (route) => route.fulfill(json(EMPTY_PAGE)));
  await page.setViewportSize(PC);
  await page.goto('/receipts');
  const loading = page
    .getByTestId('receipts-workspace')
    .getByRole('status')
    .filter({ hasText: /読み込んでいます|確認しています/ });
  await expect(loading.first()).toBeVisible({ timeout: 10000 });
  await expect(page.locator('[data-testid="receipts-workspace"]').locator('..')).toHaveAttribute(
    'aria-busy',
    'true',
  );
  // 読み込み中は選択タブのパネルだけだと非選択タブの aria-controls が解決しない
  for (const id of ['dividend', 'domesticstock', 'mutualfund']) {
    const controls = await page
      .locator(`button[role="tab"][id="tab-${id}"]`)
      .getAttribute('aria-controls');
    await expect(page.locator(`#${controls}`)).toHaveCount(1);
  }
});

test('取得失敗が支援技術に伝わる', async ({ page }) => {
  await mockSession(page);
  await page.route(ROUTES.dividends, (route) =>
    route.fulfill(json({ error: '取得に失敗しました' }, 500)),
  );
  await page.route(ROUTES.domesticStocks, (route) => route.fulfill(json(EMPTY_PAGE)));
  await page.route(ROUTES.mutualfunds, (route) => route.fulfill(json(EMPTY_PAGE)));
  await page.setViewportSize(PC);
  await page.goto('/receipts');
  await expect(page.getByRole('alert').filter({ hasText: /エラー/ }).first()).toBeVisible({
    timeout: 10000,
  });
  await expect(page.getByRole('button', { name: '再読み込み' })).toBeVisible();
});

test('マイナスは符号と色の両方で表す', async ({ page }) => {
  await mockSession(page);
  await mockEmptyLists(page);
  await mockReceiptsData(page);
  await page.setViewportSize(PC);
  await page.goto('/receipts');
  await page.waitForLoadState('networkidle');
  await page.click('button[role="tab"][id="tab-domesticstock"]');
  await page.waitForTimeout(500);
  const negative = await page.evaluate(() => {
    // 合計の行は地が青いため、その中だけ濃い負色を使う。置かれた場所の負色と比べる
    const negativeColorAt = (parent: Element) => {
      const probe = document.createElement('span');
      probe.style.color = 'var(--color-negative)';
      parent.append(probe);
      const color = getComputedStyle(probe).color;
      probe.remove();
      return color;
    };
    return {
      cells: Array.from(document.querySelectorAll('[data-negative="true"]')).map((el) => ({
        text: (el.textContent ?? '').trim().slice(0, 40),
        color: getComputedStyle(el).color,
        expected: negativeColorAt(el),
      })),
    };
  });
  expect(negative.cells.length).toBeGreaterThan(0);
  for (const cell of negative.cells) {
    const amount = cell.text.replace(/^[\s¥￥$€£]+/, '');
    expect(amount, `符号なしのマイナス表示: ${cell.text}`).toMatch(/^[-−]|マイナス/);
    expect(cell.color, `色だけのマイナス表示: ${cell.text}`).toBe(cell.expected);
  }
});

test('prefers-reduced-motion で動きを止める', async ({ browser }: { browser: Browser }) => {
  const context = await browser.newContext({ reducedMotion: 'reduce' });
  const page = await context.newPage();
  await mockSession(page);
  await mockEmptyLists(page);
  await page.route(ROUTES.dividends, () => {});
  await page.setViewportSize(PC);
  await page.goto('/receipts');
  await page.waitForTimeout(800);
  const animation = await page.evaluate(() => {
    const el = document.querySelector('.animate-pulse, .animate-spin');
    if (!el) {
      return 'none found';
    }
    const style = getComputedStyle(el);
    return `${style.animationName}/${style.animationDuration}`;
  });
  expect(animation).toMatch(/^none\//);
  await context.close();
});
