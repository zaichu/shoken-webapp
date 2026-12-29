import type { Locator, Page } from '@playwright/test';
import { expect, json, mockSession, paginated, test } from '../support/test';

const STOCKS = Array.from({ length: 60 }, (_, index) => ({
  id: `asset-${index}`,
  created_at: '2026-01-01T00:00:00Z',
  security_code: String(9901 + index),
  security_name: `架空銘柄${index}`,
  shares: 100,
  average_purchase_price: 1000,
  total_purchase_amount: 100_000,
  current_price: 1100 - index,
  daily_change: 50,
}));

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/**', (route) => route.fulfill(json(paginated([]))));
  await mockSession(page);
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(STOCKS))));
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })));
  await page.route(/\/api\/v1\/stocks(?:\?.*)?$/, (route) => {
    const code = new URL(route.request().url()).searchParams.get('query');
    const row = STOCKS.find((stock) => stock.security_code === code);
    return route.fulfill(json({ code, name: row?.security_name, date: '2026-01-01', market_category: 'プライム' }));
  });
});

const scrollTop = (page: Page) => page.locator('#main-content').evaluate((main) => main.scrollTop);
const back = (page: Page) => page.locator('.page-back-link');

for (const [name, width] of [['PC', 1280], ['スマホ', 390]] as const) {
  test(`資産管理の一覧の途中から銘柄を開いて戻ると、同じタブの同じ位置に戻る(${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.goto('/assetbalance');
    await page.getByRole('tab', { name: /国内株式/ }).click();
    const target = page.getByText(/架空銘柄40$/).locator('visible=true');
    await target.scrollIntoViewIfNeeded();
    const before = await scrollTop(page);
    expect(before).toBeGreaterThan(500);
    await target.click();
    if (width === 390) {
      await page.getByRole('dialog').getByRole('link').click();
    }
    await expect(page).toHaveURL('/search?code=9941');

    await expect(back(page)).toHaveText('資産管理に戻る');
    await expect(back(page)).toBeInViewport();
    expect(await scrollTop(page)).toBe(0);
    await back(page).click();
    await expect(page).toHaveURL('/assetbalance?tab=stock');
    await expect.poll(() => scrollTop(page)).toBe(before);

    await page.goForward();
    await expect(page).toHaveURL('/search?code=9941');
    await expect.poll(() => scrollTop(page)).toBe(0);
    // 詳細で読み込み直しても、来た画面と位置を覚えている
    await page.reload();
    await expect(back(page)).toHaveText('資産管理に戻る');
    await page.goBack();
    await expect.poll(() => scrollTop(page)).toBe(before);
  });
}

test('左の一覧で銘柄を切り替えても開いたページに戻れる', async ({ page }) => {
  await page.goto('/assetbalance?tab=stock');
  await page.getByRole('link', { name: '9901' }).click();
  const side = page.getByRole('complementary');
  for (const code of ['9902', '9903']) {
    await side.getByRole('link').filter({ hasText: code }).click();
    await expect(page.getByTestId('stock-search-result-heading')).toContainText(code);
    await expect(back(page)).toBeVisible();
  }
  await back(page).click();
  await expect(page).toHaveURL('/assetbalance?tab=stock');
});

test('ホームから開いた銘柄はホームに戻る', async ({ page }) => {
  await page.goto('/');
  await page.getByTestId('home-pnl-card').getByRole('link', { name: /架空銘柄0/ }).click();
  await expect(back(page)).toHaveText('ホームに戻る');
  await back(page).click();
  await expect(page).toHaveURL('/');
});

test('構成比のURLを直接開くと資産管理に戻り、ナビで開いた銘柄検索には戻るリンクがない', async ({ page }) => {
  await page.goto('/assetbalance/composition');
  await expect(back(page)).toHaveText('資産管理に戻る');
  await back(page).click();
  await expect(page).toHaveURL('/assetbalance');

  await page.getByRole('navigation').getByRole('link', { name: '銘柄検索' }).locator('visible=true').click();
  await expect(page).toHaveURL('/search');
  await expect(back(page)).toHaveCount(0);
});

for (const [name, open] of [
  ['銘柄名', (row: Locator) => row.getByRole('link').click()],
  ['行', (row: Locator) => row.locator('td').first().click()],
] as const) {
  test(`候補を増やして${name}から開いて戻ると、応答が遅くても同じ件数・同じ位置に戻る`, async ({ page }) => {
    let delay = 0;
    await page.route(/\/api\/v1\/stocks\/search/, async (route) => {
      const limit = Number(new URL(route.request().url()).searchParams.get('limit'));
      await new Promise((resolve) => setTimeout(resolve, delay));
      const items = STOCKS.slice(0, limit).map((stock) => ({ code: stock.security_code, name: stock.security_name, date: '2026-01-01', market_category: 'プライム' }));
      await route.fulfill(json({ items, total: STOCKS.length, truncated: limit < STOCKS.length }));
    });
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto('/search');
    await page.getByRole('searchbox').fill('架空');
    await page.getByRole('button', { name: 'さらに表示' }).click();
    const rows = page.getByTestId('stock-candidate-row').filter({ visible: true });
    await expect(rows).toHaveCount(40);
    const row = rows.nth(35);
    await row.scrollIntoViewIfNeeded();
    const before = await scrollTop(page);
    expect(before).toBeGreaterThan(500);
    await open(row);
    await expect(page).toHaveURL('/search?code=9936&query=' + encodeURIComponent('架空') + '&limit=40');
    await expect(back(page)).toHaveCount(0);
    await expect(page.getByTestId('stock-search-result-heading')).toBeVisible();
    expect(await scrollTop(page)).toBe(0);
    await expect(page.getByRole('complementary').locator('[aria-current]')).toBeInViewport();

    delay = 2000;
    await page.goBack();
    await expect(rows).toHaveCount(40);
    await expect.poll(() => scrollTop(page)).toBe(before);
  });
}

test('スマホでは保有一覧から開いた銘柄に戻るリンクを残す', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/search');
  await page.getByTestId('stock-candidates-list').getByRole('link').first().click();
  await expect(page.getByTestId('stock-search-result-heading')).toBeVisible();
  await expect(page.getByRole('complementary')).toHaveCount(0);
  await back(page).click();
  await expect(page).toHaveURL('/search');
});

test('保有銘柄を選び直しても一覧を取得し直さず、応答中も前の詳細を残す', async ({ page }) => {
  let balances = 0;
  page.on('request', request => {
    if (request.url().includes('/asset-balances?')) balances++;
  });
  const pending = Promise.withResolvers<void>();
  await page.route('**/stocks?query=9932', async route => {
    await pending.promise;
    await route.fallback();
  });
  await page.goto('/search?code=9931');
  const side = page.getByRole('complementary');
  const current = side.locator('[aria-current=true]');
  const heading = page.getByTestId('stock-search-result-heading');
  await expect(heading).toContainText('9931');
  await expect(current).toBeInViewport();
  const original = await side.elementHandle();
  await side.getByRole('link').filter({ hasText: '9932' }).click();
  await expect(current).toContainText('9932');
  await expect(heading).toContainText('9931');
  pending.resolve();
  await expect(heading).toContainText('9932');
  await expect(page.getByRole('searchbox')).toHaveValue('9932');
  await page.goBack();
  await expect(current).toContainText('9931');
  await expect(heading).toContainText('9931');
  await page.goForward();
  await expect(current).toContainText('9932');
  await expect(heading).toContainText('9932');
  expect(await original.evaluate(el => el.isConnected)).toBe(true);
  expect(balances).toBe(1);
});

test('候補の詳細で左の一覧を保ち、戻る・進む・再読み込みで選択と位置が戻る', async ({ page }) => {
  const items = Array.from({ length: 100 }, (_, index) => ({
    code: String(9900 + index),
    name: `架空銘柄${index}`,
    date: '2026-01-01',
    market_category: 'プライム',
  }));
  let searches = 0;
  let details = 0;
  page.on('request', request => {
    if (/\/api\/v1\/stocks\?/.test(request.url())) details++;
  });
  await page.route(/\/api\/v1\/stocks\/search/, route => {
    searches++;
    return route.fulfill(json({ items, total: 120, truncated: true }));
  });
  const input = page.getByRole('searchbox');
  await page.goto('/search?query=架空&limit=100');
  await page.getByRole('row').filter({ hasText: '9931' }).getByRole('link').click();
  const side = page.getByRole('complementary', { name: '検索結果' });
  const list = side.getByRole('list');
  const current = side.locator('[aria-current=true]');
  const heading = page.getByTestId('stock-search-result-heading');
  const position = () => list.evaluate(el => el.scrollTop);
  await expect(current).toContainText('9931');
  await expect(current).toBeInViewport();
  await expect(heading).toContainText('9931');
  await expect(input).toHaveValue('架空');
  const original = await list.elementHandle();
  const first = await position();
  expect(first).toBeGreaterThan(0);
  await side.getByRole('link').filter({ hasText: '9930' }).press('Enter');
  await expect(heading).toContainText('9930');
  await expect(input).toHaveValue('架空');
  await expect(current).toBeFocused();
  expect(await position()).toBe(first);
  await list.evaluate(el => { el.scrollTop -= el.clientHeight / 2; });
  await expect.poll(position).toBeLessThan(first);
  const second = await position();
  await page.goBack();
  await expect(heading).toContainText('9931');
  await expect(input).toHaveValue('架空');
  await expect(current).toContainText('9931');
  await expect.poll(position).toBe(first);
  await page.goForward();
  await expect(heading).toContainText('9930');
  await expect(input).toHaveValue('架空');
  await expect(current).toContainText('9930');
  await expect.poll(position).toBe(second);
  expect(await original.evaluate(el => el.isConnected)).toBe(true);
  expect(searches).toBe(1);
  await page.reload();
  await expect(current).toContainText('9930');
  await expect(input).toHaveValue('架空');
  await expect.poll(position).toBe(second);
  expect(details).toBe(0);
});

test('構成比は、選んだ区分と基準のまま戻る', async ({ page }) => {
  await page.goto('/assetbalance/composition');
  await page.getByTestId('comp-tab-product').click();
  await page.getByTestId('comp-basis').getByText('年間予想配当').click();
  await page.getByRole('navigation').getByRole('link', { name: '銘柄検索' }).locator('visible=true').click();
  await page.goBack();
  await expect(page.getByTestId('comp-tab-product')).toHaveAttribute('aria-selected', 'true');
  await expect(page).toHaveURL('/assetbalance/composition?group=product&basis=dividend');
});

test('本文へのスキップを使っても、1回で来た画面に戻る', async ({ page }) => {
  await page.goto('/');
  await page.getByTestId('home-composition-card').getByRole('link').click();
  await expect(back(page)).toBeVisible();
  await page.locator('a[href="#main-content"]').focus();
  await page.keyboard.press('Enter');
  await page.keyboard.press('Tab');
  await expect(back(page)).toBeFocused();
  const label = await back(page).textContent();
  await back(page).click();
  await expect(page).toHaveURL('/');
  expect(label).toBe('ホームに戻る');
});

test('検索をやめて保有一覧から開いた銘柄は、保有一覧に戻る', async ({ page }) => {
  await page.route(/\/api\/v1\/stocks\/search/, (route) => {
    const items = STOCKS.slice(0, 2).map((stock) => ({ code: stock.security_code, name: stock.security_name, date: '2026-01-01', market_category: 'プライム' }));
    return route.fulfill(json({ items, total: 2, truncated: false }));
  });
  await page.goto('/search');
  await page.getByRole('searchbox').fill('架空');
  await expect(page).toHaveURL(/query=/);
  await page.getByRole('searchbox').fill('');
  await expect(page).toHaveURL('/search');
  await page.getByText('架空銘柄30', { exact: true }).locator('visible=true').click();
  await expect(page).toHaveURL('/search?code=9931');
  await page.goBack();
  await expect(page).toHaveURL('/search');
  await expect(page.getByRole('searchbox')).toHaveValue('');
});

test('銘柄の検索欄を消して保有一覧から開いた銘柄は、保有一覧に戻る', async ({ page }) => {
  await page.goto('/search?code=9905');
  await expect(page.getByRole('searchbox')).toHaveValue('9905');
  await page.getByRole('searchbox').fill('');
  await page.getByText('架空銘柄30', { exact: true }).locator('visible=true').click();
  await expect(page).toHaveURL('/search?code=9931');
  await page.goBack();
  await expect(page).toHaveURL('/search');
  await expect(page.getByRole('searchbox')).toHaveValue('');
  await expect(page.getByText('架空銘柄30', { exact: true }).locator('visible=true')).toBeVisible();
});

test('銘柄の検索欄を1文字ずつ打ち替えて検索しても、ブラウザで元の銘柄に戻れる', async ({ page }) => {
  await page.goto('/search?code=9905');
  const input = page.getByRole('searchbox');
  await expect(input).toHaveValue('9905');
  await expect(page.getByTestId('stock-search-result-heading')).toBeFocused();
  await input.selectText();
  await input.pressSequentially('9906');
  await input.press('Enter');
  await expect(page).toHaveURL('/search?code=9906');
  await page.goBack();
  await expect(page).toHaveURL('/search?code=9905');
});
