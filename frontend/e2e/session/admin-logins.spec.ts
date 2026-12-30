import { expect, test, json, MOCK_USER } from '../support/test';
import type { Locator } from '@playwright/test';

const entries = Array.from({ length: 64 }, (_, index) => ({
  occurred_at: new Date(Date.UTC(2026, 9, 31, 0, 12) - index * 3600000).toISOString(),
  email: index === 0 ? 'long.email.for.administrator.login.history.display.check@example.com' : `user${index}@example.com`,
  result: index % 2 === 0 ? 'success' : 'failure',
  country: 'JP', region: index % 2 === 0 ? 'Tokyo' : 'Osaka', browser: 'chrome', os: 'linux',
}));

async function expectMatchCount(count: Locator, expected: number) {
  await expect(count).toHaveText(new RegExp(`^\\D*${expected}\\D*$`));
}

for (const permission of [undefined, false]) {
  test(`管理者権限が ${permission} のときメニューと画面を出さない`, async ({ page }) => {
    await page.route(/\/api\/v1\/session$/, (route) => route.fulfill(json({ ...MOCK_USER, is_admin: permission })));
    let calls = 0;
    await page.route(/\/api\/v1\/admin\/logins(?:\?.*)?$/, (route) => {
      calls += 1;
      return route.fulfill(json({}, 403));
    });
    await page.goto('/settings');
    await expect(page.getByRole('heading', { name: '設定', exact: true })).toBeVisible();
    await page.getByRole('button', { name: /のアカウントメニュー/ }).filter({ visible: true }).click();
    await expect(page.getByRole('menuitem', { name: 'ログイン一覧(管理者)' })).toHaveCount(0);
    await page.goto('/admin/logins');
    await expect(page.getByRole('heading', { name: 'ページが見つかりません', exact: true })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'ログイン一覧(管理者)' })).toHaveCount(0);
    expect(calls).toBe(0);
  });
}

test('管理者メニューから開き、検索・並べ替え・さらに表示を API に渡す', async ({ page }) => {
  let failMore = true;
  await page.route(/\/api\/v1\/session$/, (route) => route.fulfill(json({ ...MOCK_USER, is_admin: true })));
  await page.route(/\/api\/v1\/admin\/logins(?:\?.*)?$/, (route) => {
    const params = new URL(route.request().url()).searchParams;
    const number = Number(params.get('page'));
    if (number === 2 && failMore) return route.fulfill(json({}, 500));
    const data = params.get('q') ? [] : entries.slice((number - 1) * 50, number * 50);
    return route.fulfill(json({ data, page: number, per_page: 50, total: params.get('q') ? 0 : entries.length }));
  });
  await page.goto('/settings');
  await expect(page.getByRole('heading', { name: '設定', exact: true })).toBeVisible();
  await page.getByRole('button', { name: /のアカウントメニュー/ }).filter({ visible: true }).click();
  await page.getByRole('menuitem', { name: 'ログイン一覧(管理者)' }).click();
  const table = page.getByTestId('admin-login-table');
  await expect(table.locator('tbody tr')).toHaveCount(50);
  const pageTwo = page.waitForRequest((request) => request.url().includes('/admin/logins?') && new URL(request.url()).searchParams.get('page') === '2');
  await page.getByTestId('admin-login-more').click();
  await pageTwo;
  const error = page.getByTestId('list-load-error');
  await expect(error).toBeVisible();
  await expect(table.locator('tbody tr')).toHaveCount(50);
  const count = page.getByTestId('admin-login-search-count-pc');
  await expectMatchCount(count, entries.length);
  failMore = false;
  await error.getByRole('button').click();
  await expect(table.locator('tbody tr')).toHaveCount(64);
  await expectMatchCount(count, entries.length);
  await expect(page.getByTestId('admin-login-more')).toHaveCount(0);
  const sorted = page.waitForRequest((request) => {
    const url = new URL(request.url());
    return url.pathname.endsWith('/admin/logins') && url.searchParams.get('sort_by') === 'email' && url.searchParams.get('page') === '1';
  });
  const headers = table.locator('thead').getByRole('button');
  await headers.nth(1).press('Enter');
  await sorted;
  await expect(table.locator('tbody tr')).toHaveCount(50);
  await expect(headers.nth(1)).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(headers.nth(2)).toBeFocused();
  await page.getByRole('searchbox').fill('no-matching-login');
  await expect(page.getByTestId('empty-state')).toBeVisible();
  await page.getByTestId('filtered-empty-clear').click();
  await expect(table.locator('tbody tr')).toHaveCount(50);
});

test('スマホは検索・並べ替えの入口とダイアログを使い、さらに表示で増やす', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.route(/\/api\/v1\/session$/, (route) => route.fulfill(json({ ...MOCK_USER, is_admin: true })));
  await page.route(/\/api\/v1\/admin\/logins(?:\?.*)?$/, (route) => {
    const params = new URL(route.request().url()).searchParams;
    const number = Number(params.get('page'));
    const matches = entries.filter(entry => entry.email.includes(params.get('email') ?? '')
      && entry.region.includes(params.get('place') ?? '')
      && `${entry.email} ${entry.region}`.includes(params.get('q') ?? ''));
    const data = matches.slice((number - 1) * 50, number * 50);
    return route.fulfill(json({ data, page: number, per_page: 50, total: matches.length }));
  });
  await page.goto('/admin/logins');
  const list = page.getByTestId('admin-login-list');
  await expect(list.locator('li')).toHaveCount(50);
  await expect(page.getByTestId('admin-login-search-entry')).toBeVisible();
  await expect(page.getByTestId('admin-login-table')).toBeHidden();
  const sorted = page.waitForRequest((request) => {
    const url = new URL(request.url());
    return url.pathname.endsWith('/admin/logins') && url.searchParams.get('sort_by') === 'email' && url.searchParams.get('sort_order') === 'asc' && url.searchParams.get('page') === '1';
  });
  await page.getByTestId('admin-login-search-entry').click();
  const dialog = page.getByTestId('admin-login-search-sheet');
  await expect(dialog).toBeVisible();
  // 昇順を選んでから対象を変えても、順序の選択は保たれる
  await dialog.getByTestId('admin-login-dialog-sort-order').selectOption('asc');
  await dialog.getByTestId('admin-login-dialog-sort-target').selectOption('email');
  await expect(dialog.getByTestId('admin-login-dialog-sort-order')).toHaveValue('asc');
  await dialog.getByTestId('search-dialog-search').click();
  await sorted;
  await expect(dialog).toBeHidden();
  await expectMatchCount(page.getByTestId('admin-login-search-count'), entries.length);
  const pageTwo = page.waitForRequest((request) => request.url().includes('/admin/logins?') && new URL(request.url()).searchParams.get('page') === '2');
  await page.getByTestId('admin-login-more').click();
  await pageTwo;
  await expect(list.locator('li')).toHaveCount(64);
  await expect(page.getByTestId('admin-login-more')).toHaveCount(0);

  const open = page.getByTestId('admin-login-search-entry');
  const email = dialog.getByRole('searchbox', { name: /メール/ });
  const place = dialog.getByRole('searchbox', { name: /場所/ });
  await open.click();
  await email.fill('user2@');
  await place.fill('Tokyo');
  await page.keyboard.press('Escape');
  await expect(open).toBeFocused();
  await expect(list.locator('li')).toHaveCount(entries.length);
  await open.click();
  await expect(email).toHaveValue('');
  await expect(place).toHaveValue('');
  await email.fill('user2@');
  await place.fill('Tokyo');
  const filtered = page.waitForRequest(request => {
    const url = new URL(request.url());
    return url.pathname.endsWith('/admin/logins') && url.searchParams.get('email') === 'user2@'
      && url.searchParams.get('place') === 'Tokyo' && url.searchParams.get('page') === '1';
  });
  await dialog.getByTestId('search-dialog-search').click();
  await filtered;
  await expect(list.locator('li')).toHaveCount(1);
  await expect(list.locator('li')).toContainText(entries[2].email);
  await expectMatchCount(page.getByTestId('admin-login-search-count'), 1);
  await open.click();
  await expect(email).toHaveValue('user2@');
  await expect(place).toHaveValue('Tokyo');
  await dialog.getByTestId('search-dialog-clear').click();
  await expect(list.locator('li')).toHaveCount(1);
  await dialog.getByTestId('search-dialog-search').click();
  await expect(list.locator('li')).toHaveCount(50);

  const input = page.getByTestId('admin-login-search-input');
  await input.fill('no-match');
  await expect(page.getByTestId('filtered-empty-clear')).toBeVisible();
  await page.getByTestId('admin-login-search-entry').click();
  await dialog.getByTestId('search-dialog-clear').click();
  await expect(input).toHaveValue('no-match');
  await dialog.getByTestId('search-dialog-search').click();
  await expect(input).toHaveValue('');
  await expect(list.locator('li')).toHaveCount(50);
});

for (const mobile of [false, true]) {
  test(`記録がないときは解除操作がなく、絞り込んだ後だけ解除できる (${mobile ? 'スマホ' : 'PC'})`, async ({ page }) => {
    if (mobile) await page.setViewportSize({ width: 390, height: 844 });
    await page.route(/\/api\/v1\/session$/, route => route.fulfill(json({ ...MOCK_USER, is_admin: true })));
    await page.route(/\/api\/v1\/admin\/logins\?/, route => route.fulfill(json({ data: [], page: 1, per_page: 50, total: 0 })));
    await page.goto('/admin/logins');
    const clear = page.getByTestId('filtered-empty-clear');
    const search = page.getByRole('searchbox');
    await expect(page.getByTestId('empty-state')).toBeVisible();
    await expect(clear).toHaveCount(0);
    if (mobile) {
      await page.getByTestId('admin-login-search-entry').click();
      await expect(page.getByTestId('search-dialog-clear')).toBeHidden();
      await page.keyboard.press('Escape');
    }
    await search.fill('Tokyo');
    await clear.click();
    await expect(search).toHaveValue('');
    await expect(page.getByTestId('empty-state')).toBeVisible();
    await expect(clear).toHaveCount(0);
  });

  test(`検索待ちと失敗時は前の件数を消し、再読み込みで現在の件数を出す (${mobile ? 'スマホ' : 'PC'})`, async ({ page }) => {
    if (mobile) await page.setViewportSize({ width: 390, height: 844 });
    await page.route(/\/api\/v1\/session$/, route => route.fulfill(json({ ...MOCK_USER, is_admin: true })));
    const tokyo = Promise.withResolvers<void>();
    let failOsaka = true;
    let failures = 0;
    await page.route(/\/api\/v1\/admin\/logins\?/, async route => {
      const q = new URL(route.request().url()).searchParams.get('q');
      if (q === 'Tokyo') await tokyo.promise;
      if (q === 'Osaka' && failOsaka) {
        failures += 1;
        return route.fulfill(json({}, 500));
      }
      const matches = entries.filter(entry => !q || entry.region === q);
      return route.fulfill(json({ data: matches.slice(0, 50), page: 1, per_page: 50, total: matches.length }));
    });
    const search = (keyword: string) => page.getByRole('searchbox').fill(keyword);
    await page.goto('/admin/logins');
    const rows = mobile ? page.getByTestId('admin-login-list').locator('li')
      : page.getByTestId('admin-login-table').locator('tbody tr');
    const count = page.getByTestId(mobile ? 'admin-login-search-count' : 'admin-login-search-count-pc');
    const counts = page.getByTestId(/^admin-login-search-count/);
    await expect(rows).toHaveCount(50);
    await expectMatchCount(count, entries.length);

    const pending = page.waitForRequest(/q=Tokyo/);
    await search('Tokyo');
    await pending;
    await expect(counts).toHaveCount(0);
    const osaka = page.waitForRequest(/q=Osaka/);
    await search('Osaka');
    await osaka;
    await expect(counts).toHaveCount(0);
    const error = page.getByTestId('list-load-error');
    await expect(error).toBeVisible();
    expect(failures).toBeGreaterThan(1);
    await expect(counts).toHaveCount(0);

    const late = page.waitForResponse(/q=Tokyo/);
    tokyo.resolve();
    await (await late).finished();
    await expect(error).toBeVisible();
    await expect(counts).toHaveCount(0);

    failOsaka = false;
    await error.getByRole('button').click();
    await expect(rows).toHaveCount(32);
    await expect(rows.first()).toContainText(entries[1].email);
    await expectMatchCount(count, entries.filter(entry => entry.region === 'Osaka').length);
    await search('no-match');
    await expect(page.getByTestId('empty-state')).toBeVisible();
    await expectMatchCount(count, 0);
  });
}

test('一覧 API が 403 を返したら管理画面と管理者メニューを閉じる', async ({ page }) => {
  await page.route(/\/api\/v1\/session$/, (route) => route.fulfill(json({ ...MOCK_USER, is_admin: true })));
  await page.route(/\/api\/v1\/admin\/logins(?:\?.*)?$/, (route) => route.fulfill(json({ error: { code: 'FORBIDDEN', message: '管理者権限が必要です' } }, 403)));
  await page.goto('/admin/logins');
  await expect(page.getByRole('heading', { name: 'ページが見つかりません', exact: true })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'ログイン一覧(管理者)' })).toHaveCount(0);
});
