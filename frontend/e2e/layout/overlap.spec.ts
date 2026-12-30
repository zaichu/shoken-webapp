import type { Page } from '@playwright/test';
import { csvRow } from '../support/csv-page';
import { expect, test, json, paginated, mockSession } from '../support/test';
import { expectFooterBelowContent, listTotal } from '../support/layout';

test.use({ viewport: { width: 390, height: 844 } });

const SYN_GAME = {
  id: 'asset-balance-1',
  created_at: '2026-01-01T00:00:00Z',
  security_code: '9905',
  security_name: '架空ゲーム株式会社',
  shares: 1000,
  average_purchase_price: 5000,
  total_purchase_amount: 5000000,
  current_price: 8458,
  daily_change: 30,
};

// 画面より高い内容にするため30件超の保有・複数月の配当を用意する
const BALANCES = Array.from({ length: 32 }, (_, i) => ({
  id: `asset-balance-${i + 1}`,
  created_at: '2026-01-01T00:00:00Z',
  security_code: String(9930 + i),
  security_name: `架空ホールディングス${i + 1}号長期運用ファンド`,
  shares: 100 + i * 37,
  average_purchase_price: 1000 + i * 123.45,
  total_purchase_amount: (100 + i * 37) * (1000 + i * 123.45),
  current_price: 1100 + i * 111.11,
  daily_change: i % 3 === 0 ? -i : i,
}));

const DIVIDENDS = Array.from({ length: 30 }, (_, i) => ({
  id: `00000000-0000-0000-0000-${String(i + 1).padStart(12, '0')}`,
  settlement_date: i < 10 ? '2026-09-15' : i < 20 ? '2026-06-15' : '2026-03-15',
  product: '特定口座',
  account: i % 2 === 0 ? 'SBI証券' : '楽天証券',
  security_code: String(9930 + i),
  security_name: `架空銘柄${i + 1}`,
  unit_price: 30.0,
  shares: 100 + i,
  dividends_before_tax: 3000 + i * 100,
  taxes: 609 + i * 20,
  net_amount_received: 2391 + i * 80,
  created_at: '2026-03-01T00:00:00Z',
}));

async function mockBase(page: Page) {
  await page.route(/\/api\/v1\//, (route) => route.fulfill(json(paginated([]))));
  await mockSession(page);
}

async function mockAssetBalances(page: Page, rows: unknown[]) {
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(rows, { per_page: 1000 }))),
  );
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })),
  );
}

async function mockReceipts(page: Page) {
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(DIVIDENDS))),
  );
}

test('旧保有銘柄詳細は銘柄画面に置き換わる: 最下端でも本文がフッターに重ならない', async ({ page }) => {
  await mockBase(page);
  await mockAssetBalances(page, [SYN_GAME]);
  await page.route(/\/api\/v1\/stocks(?:\?.*)?$/, (route) =>
    route.fulfill(
      json({
        code: '9905',
        name: '架空ゲーム株式会社',
        date: '2026-10-16',
        market_category: 'プライム',
        industry_category_33: '情報・通信業',
      }),
    ),
  );
  await page.goto('/assetbalance/holdings/asset-balance-1');
  await expect(page).toHaveURL('/search?code=9905');
  await expect(page.getByRole('heading', { name: '架空ゲーム株式会社' })).toBeVisible();

  // 前提: 本文が画面より高いこと(低いと検査が空振りする)
  const tall = await page.evaluate(() => {
    const frame = document.querySelector<HTMLElement>('.page-frame')!;
    const scroller = document.querySelector<HTMLElement>('.app-scroll')!;
    return frame.scrollHeight > scroller.clientHeight;
  });
  expect(tall, 'モックの本文が画面より高くない').toBe(true);

  await expectFooterBelowContent(page);
});

test('文字拡大時も設定の書き出しを横スクロールせず順に選べる', async ({ page }) => {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
  await mockBase(page);
  await page.goto('/settings');
  const first = page.getByTestId('export-dividends');
  await expect(first).toBeVisible();
  for (let i = 0; i < 40 && !(await first.evaluate((el) => el === document.activeElement)); i++) {
    await page.keyboard.press('Tab');
  }
  await expect(first).toBeFocused();
  for (const id of ['export-asset-balances', 'export-transactions']) {
    await page.keyboard.press('Tab');
    await expect(page.getByTestId(id)).toBeFocused();
  }
  expect(await page.getByRole('main').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
});

test('文字拡大時もメニューの各操作を画面内で識別して閉じられる', async ({ page }) => {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
  await mockBase(page);
  await page.goto('/receipts');
  for (const width of [360, 390]) {
    await page.setViewportSize({ width, height: 844 });
    await page.getByRole('button', { name: /メニュー/ }).click();
    const menu = page.getByRole('menu');
    await expect(menu.getByTestId('logout')).toBeVisible();
    for (const item of await menu.getByRole('menuitem').all()) {
      await item.scrollIntoViewIfNeeded();
      await expect(item).toBeInViewport({ ratio: 1 });
    }
    await menu.getByTestId('user-menu-close').click();
    await expect(menu).toBeHidden();
  }
});

test('文字拡大時もログインボタンが画面内に収まる', async ({ page }) => {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
  await mockSession(page, {}, 401);
  for (const path of ['/login', '/']) {
    await page.goto(path);
    const button = page.getByRole('button', { name: /Google/ });
    for (const width of [360, 390]) {
      await page.setViewportSize({ width, height: 844 });
      await button.scrollIntoViewIfNeeded();
      await expect(button).toBeInViewport({ ratio: 1 });
      expect(await page.getByRole('main').evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    }
  }
});

test('文字拡大時も長いページ名が横にはみ出さない', async ({ page }) => {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
  await mockSession(page);
  await page.goto('/unknown');
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  expect(await page.getByRole('main').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
});

test('構成比: 最下端でも本文がフッターに重ならない', async ({ page }) => {
  await mockBase(page);
  await mockAssetBalances(page, BALANCES);
  await page.goto('/assetbalance/composition');
  await expect(page.locator('.page-frame')).toBeVisible();
  await expectFooterBelowContent(page);
});

test('資産管理: 最下端でも本文がフッターに重ならない', async ({ page }) => {
  await mockBase(page);
  await mockAssetBalances(page, BALANCES);
  await page.goto('/assetbalance');
  await expect(page.getByTestId('asset-compact-row').first()).toBeVisible();
  await expectFooterBelowContent(page);
});

test('取引明細: 最下端でも本文がフッターに重ならない', async ({ page }) => {
  await mockBase(page);
  await mockReceipts(page);
  await page.goto('/receipts');
  await expect(page.getByTestId('receipt-card').first()).toBeVisible();
  await expectFooterBelowContent(page);
});

test('CSV管理: 最下端でも本文がフッターに重ならない', async ({ page }) => {
  await mockBase(page);
  await mockReceipts(page);
  await page.goto('/csv?kind=dividend');
  await expect(csvRow(page, 'dividend')).toBeVisible();
  await expectFooterBelowContent(page);
});

test('銘柄検索: 最下端でも本文がフッターに重ならない', async ({ page }) => {
  await mockBase(page);
  await page.route(/\/api\/v1\/stocks(?:\?.*)?$/, (route) =>
    route.fulfill(
      json({
        code: '9905',
        name: '架空ゲーム株式会社',
        date: '2026-10-16',
        market_category: 'プライム',
        industry_category_33: '情報・通信業',
      }),
    ),
  );
  await page.goto('/search?code=9905');
  await expect(page.getByText('架空ゲーム株式会社')).toBeVisible();
  await expectFooterBelowContent(page);
});

test('合計の行はページと一緒に流れ、張り付かない', async ({ page }) => {
  await mockBase(page);
  await mockReceipts(page);
  await page.goto('/receipts');
  const band = listTotal(page);
  await expect(band).toBeVisible();

  const sticky = await band.evaluate((element) => getComputedStyle(element).position);
  expect(sticky, '合計は sticky で張り付かない').not.toBe('sticky');

  // 本文に内側スクロールは作らず、ページ全体(main)で流す
  const inner = await page.evaluate(() => {
    const ws = document.querySelector<HTMLElement>('[data-testid="receipts-workspace"]')!;
    const style = getComputedStyle(ws);
    return {
      overflowY: style.overflowY,
      scrollable: ws.scrollHeight - ws.clientHeight,
    };
  });
  expect(inner.scrollable, '内側スクロールは作らない').toBeLessThanOrEqual(1);

  const topBefore = await band.evaluate((element) => element.getBoundingClientRect().top);
  await page.evaluate(() => {
    document.querySelector<HTMLElement>('#main-content')!.scrollTop = 10000;
  });
  const topAfter = await band.evaluate((element) => element.getBoundingClientRect().top);
  expect(topAfter, '合計はスクロールで流れる').toBeLessThan(topBefore);
});
