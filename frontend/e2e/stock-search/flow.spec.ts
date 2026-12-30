import type { Page } from '@playwright/test';
import { expect, test, mockSession, mockEmptyFundBalances } from '../support/test';

const MOCK_STOCK = {
  date: '2024-03-01',
  code: '9905',
  name: '架空ゲーム',
  market_category: 'プライム',
  industry_category_33: '情報・通信業',
  industry_category_17: '情報通信・サービスその他',
  size_category: 'TOPIX Large70',
  current_price: 2600,
  prev_close: 2550,
  price_as_of: '2026-10-20',
};

const ROUTES = {
  // query string を含む URL でも一致するよう path 部分のみでマッチ
  stock: /\/api\/v1\/stocks(?:\?.*)?$/,
  candidates: /\/api\/v1\/stocks\/search(?:\?.*)?$/,
};

async function setupAuthMocks(page: Page) {
  await mockSession(page);
  await page.route(ROUTES.stock, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_STOCK),
    }),
  );
}

test('検索ページの初期表示で検索フォームが表示される', async ({ page }) => {
  await setupAuthMocks(page);

  await page.goto('/search');
  await page.waitForLoadState('networkidle');

  await expect(page.getByRole('searchbox')).toBeVisible();
});

test('PC では検索フォームが本文の上部に1つだけ表示される', async ({ page }) => {
  await setupAuthMocks(page);
  await page.setViewportSize({ width: 1440, height: 900 });

  await page.goto('/search');
  await page.waitForLoadState('networkidle');

  // PC は下部操作帯を出さないため、見える検索領域は本文直上の1つだけ
  const search = page.getByRole('search', { name: '銘柄検索' });
  await expect(search).toHaveCount(1);
  await expect(search.getByRole('searchbox')).toBeVisible();
});

test('モバイルでも検索フォームが見える', async ({ page }) => {
  await setupAuthMocks(page);
  await page.setViewportSize({ width: 390, height: 844 });

  await page.goto('/search');
  await page.waitForLoadState('networkidle');

  const search = page.getByRole('search', { name: '銘柄検索' });
  await expect(search).toHaveCount(1);
  await expect(search.getByRole('searchbox')).toBeVisible();
});

test('検索フォームに文字を入力できる', async ({ page }) => {
  await setupAuthMocks(page);

  await page.goto('/search');
  await page.waitForLoadState('networkidle');

  const searchInput = page.getByRole('searchbox');
  await searchInput.fill('架空ゲーム');

  await expect(searchInput).toHaveValue('架空ゲーム');
});

test('検索の取得が失敗したとき再読み込みで再取得できる', async ({ page }) => {
  await mockSession(page);
  // 500 はクライアント側で1回リトライされるので、初回 dispatch は2リクエスト分を失敗させる
  let stockCalls = 0;
  await page.route(ROUTES.stock, (route) => {
    stockCalls += 1;
    if (stockCalls <= 2) {
      return route.fulfill({
        status: 500,
        contentType: 'application/json',
        body: JSON.stringify({ error: 'server error' }),
      });
    }
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_STOCK),
    });
  });

  await page.goto('/search?code=9905');

  const error = page.getByTestId('list-load-error');
  await expect(error).toBeVisible();
  await expect(error.getByRole('alert')).toContainText('エラー:');

  await page.getByRole('button', { name: '再読み込み' }).click();
  await expect(page.getByText('架空ゲーム')).toBeVisible();
  expect(stockCalls).toBe(3);
});

test('確定した検索の取得中だけ入力を止める', async ({ page }) => {
  await setupAuthMocks(page);
  let finish!: () => void;
  const pending = new Promise<void>((resolve) => { finish = resolve; });
  await page.route(ROUTES.stock, async (route) => {
    await pending;
    await route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_STOCK),
    });
  });

  await page.goto('/search?code=9905');
  const input = page.getByRole('searchbox');
  await expect(input).toBeDisabled();
  finish();
  await expect(input).toBeEnabled();
});

const ASSET_ROUTES = {
  assetBalances: /\/api\/v1\/asset-balances(?:\?.*)?$/,
  dividendBatch: /\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/,
};

function holdingRow(id: string, account: string | null, shares = 100) {
  return {
    id,
    created_at: '2026-01-01T00:00:00Z',
    security_code: '9905',
    security_name: '架空ゲーム',
    account,
    shares,
    average_purchase_price: 2500,
    total_purchase_amount: 2500 * shares,
    current_price: 2600,
    daily_change: 50,
    market_value: 2600 * shares,
    profit_loss_rate: 4.0,
  };
}

async function setupHoldingMocks(page: Page, rows: ReturnType<typeof holdingRow>[]) {
  await mockSession(page);
  await page.route(ROUTES.stock, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_STOCK),
    }),
  );
  await page.route(ASSET_ROUTES.assetBalances, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ data: rows, total: rows.length, page: 1, per_page: rows.length }),
    }),
  );
  await page.route(ASSET_ROUTES.dividendBatch, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ items: [] }),
    }),
  );
}

test('銘柄を直接開くと保有情報が届いても検索欄が動かず戻るリンクは出ない', async ({ page }) => {
  await setupHoldingMocks(page, [holdingRow('holding-1', '特定')]);
  const balances = Promise.withResolvers<void>();
  await page.route(ASSET_ROUTES.assetBalances, async route => {
    await balances.promise;
    await route.fallback();
  });

  await page.goto('/search?code=9905');
  await expect(page.getByRole('heading', { name: /架空ゲーム/ })).toBeVisible();
  const input = page.getByRole('searchbox');
  const top = () => input.evaluate(el => el.getBoundingClientRect().top);
  const before = await top();
  balances.resolve();

  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();
  expect(await top()).toBe(before);
  await expect(page.getByRole('link', { name: '資産管理に戻る' })).toHaveCount(0);
  const section = page.getByLabel('保有情報', { exact: true });
  await expect(section.locator('[data-testid="holding-rows"] dt', { hasText: '評価額' }).first()).toBeVisible();
  await expect(section.locator('[data-testid="holding-rows"] dt', { hasText: '評価損益' }).first()).toBeVisible();
  await expect(section.getByText('取得単価')).toBeVisible();
});

test('持っていない銘柄は保有情報が出ない', async ({ page }) => {
  await setupHoldingMocks(page, []);

  await page.goto('/search?code=9905');
  await expect(page.getByText('架空ゲーム')).toBeVisible();

  await expect(page.getByRole('heading', { name: '保有情報' })).toHaveCount(0);
  await expect(page.getByRole('link', { name: '資産管理に戻る' })).toHaveCount(0);
});

test('口座が複数の銘柄は合計と口座ごとの保有情報が出る', async ({ page }) => {
  await setupHoldingMocks(page, [
    holdingRow('holding-1', '特定'),
    holdingRow('holding-2', 'NISA成長', 50),
  ]);

  await page.goto('/search?code=9905');
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();

  await expect(page.getByText('合計')).toBeVisible();
  const section = page.getByLabel('保有情報', { exact: true });
  await expect(section.getByText('150株')).toBeVisible();
  await expect(section.getByText('口座ごと(2)')).toBeVisible();
  const toggles = section.getByTestId('holding-account-toggle');
  await expect(toggles).toHaveCount(2);
  await expect(toggles.first()).toHaveAttribute('aria-expanded', 'false');
  await expect(section.getByTestId('holding-rows').first().getByText('取得単価')).toBeVisible();
  const accountPrice = section.getByTestId('holding-account-details').first().getByText('取得単価');
  await expect(accountPrice).not.toBeVisible();
  await toggles.first().click();
  await expect(toggles.first()).toHaveAttribute('aria-expanded', 'true');
  await expect(accountPrice).toBeVisible();
});

test('外部サイト全件に新しいタブで開くことを伝える名前がある', async ({ page }) => {
  await setupAuthMocks(page);
  await page.goto('/search?code=9905');
  const links = page.getByTestId('stock-links').getByRole('link');
  await expect(links).toHaveCount(12);
  for (const link of await links.all()) {
    await expect(link).toBeVisible();
    await expect(link).toHaveAccessibleName(`${await link.innerText()}（新しいタブで開く）`);
    await expect(link).toHaveAttribute('target', '_blank');
    await expect(link).toHaveAttribute('rel', /noopener/);
  }
});

test('文字拡大時も外部リンクの名前が枠内に収まりTabで順に移れる', async ({ page }) => {
  await setupAuthMocks(page);
  await page.setViewportSize({ width: 390, height: 844 });
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });

  await page.goto('/search?code=9905');
  const links = page.getByTestId('stock-links').getByRole('link');
  await expect(links).toHaveCount(12);
  const overflow = await links.evaluateAll((items) =>
    items.filter((item) => item.scrollWidth > item.clientWidth).map((item) => item.textContent),
  );
  expect(overflow).toEqual([]);
  await expect(page.getByTestId('stock-search-result-heading')).toBeFocused();
  await page.getByRole('searchbox').focus();
  const prices = page.getByTestId('stock-price').getByRole('button', { name: /円をコピー$/ });
  await expect(prices).toHaveCount(2);
  for (const target of [...await prices.all(), ...await links.all()]) {
    await page.keyboard.press('Tab');
    await expect(target).toBeFocused();
  }
});

test('無配の銘柄では無配が1つだけ出る', async ({ page }) => {
  await mockSession(page);
  await page.route(ROUTES.stock, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_STOCK),
    }),
  );
  await page.route(ASSET_ROUTES.assetBalances, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        data: [holdingRow('holding-1', '特定')],
        total: 1,
        page: 1,
        per_page: 1,
      }),
    }),
  );
  await page.route(ASSET_ROUTES.dividendBatch, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        items: [{ security_code: '9905', dividend_per_share: 0, status: 'zero' }],
      }),
    }),
  );

  await page.goto('/search?code=9905');
  const section = page.getByLabel('保有情報', { exact: true });
  await expect(section.locator('[data-testid="holding-rows"] dt', { hasText: '評価額' }).first()).toBeVisible();
  await expect(section.getByText('無配', { exact: true })).toHaveCount(1);
  await expect(section.getByText('1株配当')).toHaveCount(0);
  await expect(section.getByText('取得額利回り')).toHaveCount(0);
});

test('資産管理の行から銘柄画面を開ける', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await setupHoldingMocks(page, [holdingRow('holding-1', '特定')]);

  await mockEmptyFundBalances(page);
  await page.goto('/assetbalance?tab=stock');
  await expect(page.getByTestId('asset-holdings-table')).toBeVisible();
  await page.getByTestId('asset-holdings-table').getByText('架空ゲーム').click();

  await expect(page).toHaveURL('/search?code=9905');
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();
});

test('旧保有詳細URLは同じ銘柄の銘柄画面を開く', async ({ page }) => {
  await setupHoldingMocks(page, [holdingRow('holding-1', '特定')]);

  await page.goto('/assetbalance/holdings/holding-1');
  await expect(page).toHaveURL('/search?code=9905');
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();
});

test('銘柄名の一部で検索し、複数候補から詳細を開いて一覧へ戻れる', async ({ page }) => {
  await setupHoldingMocks(page, [holdingRow('holding-1', '特定')]);
  await page.route(ROUTES.candidates, (route) => {
    expect(new URL(route.request().url()).searchParams.get('query')).toBe('架空');
    return route.fulfill({
      json: { items: [MOCK_STOCK, MOCK_STOCK_2], total: 25, truncated: true },
    });
  });

  await page.goto('/search');
  await page.getByRole('searchbox').fill('架空');
  await page.keyboard.press('Enter');

  await expect(page.getByTestId('stock-candidates-count')).toHaveText('25件');
  const rows = page.getByTestId('stock-candidate-row').filter({ visible: true });
  await expect(rows).toHaveCount(2);
  await expect(rows.filter({ hasText: '9905' })).toBeVisible();
  await expect(rows.filter({ hasText: '9906' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'さらに表示' })).toBeVisible();
  const first = page.getByRole('link', { name: /架空ゲーム/ }).first();
  await expect(first).toBeVisible();
  await first.click();
  await expect(page).toHaveURL('/search?code=9905&query=' + encodeURIComponent('架空'));
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();
  await page.goBack();
  await expect(page.getByTestId('stock-candidates-count')).toHaveText('25件');
});

for (const width of [1280, 390]) {
  test(`入力中の候補をEnterで開いても検索語が残る（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await setupHoldingMocks(page, [holdingRow('holding-1', '特定')]);
    await page.route(ROUTES.candidates, (route) => {
      expect(new URL(route.request().url()).searchParams.get('query')).toBe('架空');
      return route.fulfill({
        json: { items: [MOCK_STOCK, MOCK_STOCK_2], total: 2, truncated: false },
      });
    });

    await page.goto('/search');
    await page.getByRole('searchbox').fill('架空');

    await expect(page.getByTestId('stock-candidates-count')).toHaveText('2件');
    await expect(page.getByRole('searchbox')).toBeFocused();
    const rows = page.getByTestId('stock-candidate-row').filter({ visible: true });
    await expect(rows).toHaveCount(2);
    await expect(page.getByRole('button', { name: 'さらに表示' })).toHaveCount(0);

    await page.keyboard.press('Enter');
    await expect(page).toHaveURL('/search?code=9905&query=' + encodeURIComponent('架空'));
    await expect(page.getByRole('heading', { name: /架空ゲーム/ })).toBeVisible();
    await expect(page.getByRole('searchbox')).toHaveValue('架空');
  });
}

for (const target of ['名前のリンク', 'コードの列'] as const) {
  test(`入力中の候補を${target}から開いて戻ると同じ候補に戻る`, async ({ page }) => {
    const holdings = [holdingRow('holding-1', '特定')];
    await setupHoldingMocks(page, holdings);
    await page.route(ROUTES.candidates, (route) =>
      route.fulfill({
        json: { items: [MOCK_STOCK, MOCK_STOCK_2], total: 2, truncated: false },
      }),
    );
    const searchbox = page.getByRole('searchbox');

    await page.goto('/search');
    await searchbox.fill('架空');
    await expect(page.getByTestId('stock-candidates-count')).toHaveText('2件');
    const candidate = page.getByRole('row').filter({ hasText: '9905' });
    await expect(candidate).toContainText('保有銘柄');
    await (target === '名前のリンク'
      ? page.getByRole('link', { name: /架空ゲーム/ }).first()
      : page.getByRole('cell', { name: '9905', exact: true })
    ).click();
    await expect(page).toHaveURL('/search?code=9905&query=' + encodeURIComponent('架空'));
    await expect(page.getByTestId('stock-search-result-heading')).toBeVisible();
    holdings.length = 0;
    await page.goBack();
    await expect(page.getByTestId('stock-candidates-count')).toHaveText('2件');
    await expect(searchbox).toHaveValue('架空');
    await expect(candidate).not.toContainText('保有銘柄');
    await expect(candidate.getByRole('link')).toBeFocused();
  });
}

test('詳細から戻ると再取得中も候補と選択位置が残り、同じ応答では行を作り直さない', async ({ page }) => {
  await setupHoldingMocks(page, [holdingRow('holding-1', '特定')]);
  const items = Array.from({ length: 20 }, (_, i) => ({
    ...MOCK_STOCK,
    code: String(9920 + i),
    name: `架空工業${i}`,
  }));
  items.push(MOCK_STOCK);
  const refresh = Promise.withResolvers<void>();
  let calls = 0;
  await page.route(ROUTES.candidates, async route => {
    if (++calls > 1) await refresh.promise;
    await route.fulfill({ json: { items, total: items.length, truncated: false } });
  });

  await page.goto('/search?query=架空&limit=40');
  const link = page.getByRole('link', { name: /架空ゲーム/ });
  await link.scrollIntoViewIfNeeded();
  const scroll = () => page.getByRole('main').evaluate(el => el.scrollTop);
  const position = await scroll();
  expect(position).toBeGreaterThan(0);
  await link.click();
  await expect(page.getByTestId('stock-search-result-heading')).toBeVisible();
  await page.goBack();
  await expect(page.getByRole('searchbox')).toBeDisabled();
  await expect(link).toBeFocused();
  await expect.poll(scroll).toBe(position);
  const original = await link.elementHandle();
  refresh.resolve();
  await expect(page.getByRole('searchbox')).toBeEnabled();
  expect(await original.evaluate(el => el.isConnected)).toBe(true);
  await expect(link).toBeFocused();
  expect(await scroll()).toBe(position);
});

test('入力直後に戻っても待機中の検索は破棄した画面を参照しない', async ({ page }) => {
  await setupHoldingMocks(page, []);
  await page.clock.install();
  await page.goto('/receipts');
  await page.locator('a[href="/search"]:visible').first().click();
  await page.getByRole('searchbox').fill('9905');
  await page.goBack();
  await expect(page).toHaveURL('/receipts');
  await page.clock.fastForward(500);
  expect(await page.pageErrors()).toEqual([]);
});

async function startDelayedSearch(page: Page, query: string) {
  await setupHoldingMocks(page, []);
  const first = Promise.withResolvers<void>();
  await page.route(ROUTES.candidates, (route) =>
    route.fulfill({ json: { items: [MOCK_STOCK_2], total: 1, truncated: false } }),
  );
  await page.route(ROUTES.candidates, async (route) => {
    await first.promise;
    await route.fulfill({ json: { items: [MOCK_STOCK], total: 1, truncated: false } });
  }, { times: 1 });
  await page.goto('/search');
  const input = page.getByRole('searchbox');
  const sent = page.waitForRequest(ROUTES.candidates);
  await input.fill(query);
  const request = await sent;
  const finishFirst = async () => {
    first.resolve();
    await (await request.response())!.finished();
  };
  const rows = page.getByTestId('stock-candidate-row').filter({ visible: true });
  return { input, rows, finishFirst };
}

test('古い検索の応答が最後に届いてもEnterで最新の候補を開く', async ({ page }) => {
  const { input, rows, finishFirst } = await startDelayedSearch(page, '9905');
  await page.route(ROUTES.stock, (route) => route.fulfill({ json: MOCK_STOCK_2 }));
  await input.fill('9906');
  await expect(rows).toContainText('9906');
  await finishFirst();
  await input.press('Enter');
  await expect(page).toHaveURL('/search?code=9906');
});

for (const remaining of ['', '架']) {
  test(`入力を${remaining.length}文字まで消すと遅れて届いた候補を捨て、同じ語で再検索できる`, async ({ page }) => {
    const { input, rows, finishFirst } = await startDelayedSearch(page, '架空');
    await input.fill(remaining);
    await finishFirst();
    await expect(rows).toHaveCount(0);
    await input.fill('架空');
    await expect(rows).toContainText('9906');
  });
}

test('変換中は候補を保ち、1文字で変換を終えると消え、Enterで確定検索できる', async ({ page }) => {
  await setupHoldingMocks(page, []);
  await page.route(ROUTES.candidates, (route) =>
    route.fulfill({ json: { items: [MOCK_STOCK, MOCK_STOCK_2], total: 3, truncated: true } }),
  );
  await page.goto('/search');
  const input = page.getByRole('searchbox');
  const more = page.getByTestId('stock-candidates-show-more');
  await input.fill('架空');
  await expect(more).toBeVisible();
  await input.dispatchEvent('compositionstart');
  await input.fill('架');
  await input.dispatchEvent('keydown', { key: 'Enter', isComposing: true });
  await expect(input).toBeFocused();
  await expect(more).toBeVisible();
  await input.dispatchEvent('compositionend');
  await expect(more).toBeHidden();
  await input.press('Enter');
  await expect(page).toHaveURL('/search?query=' + encodeURIComponent('架'));
  await expect(more).toBeVisible();
  await page.reload();
  await expect(more).toBeVisible();
});

for (const width of [411, 1280]) {
  test(`入力変更後は新しい応答が届くまで前の候補を開けない（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 890 });
    await setupHoldingMocks(page, []);
    const bank = { ...MOCK_STOCK_3, name: '架空銀行' };
    const response = Promise.withResolvers<void>();
    await page.route(ROUTES.candidates, async route => {
      const query = new URL(route.request().url()).searchParams.get('query');
      if (query === '銀行') await response.promise;
      const items = query === '銀行' ? [bank] : [MOCK_STOCK, bank];
      await route.fulfill({ json: { items, total: items.length, truncated: false } });
    });
    await page.clock.install();
    await page.goto('/search');
    const input = page.getByRole('searchbox');
    await input.fill('架空');
    const link = page.getByRole('link', { name: /架空ゲーム/ });
    await expect(link).toBeVisible();
    const box = (await link.boundingBox())!;
    await page.clock.pauseAt(new Date(Date.now() + 1000));
    const sent = page.waitForRequest(ROUTES.candidates);
    await input.fill('銀行');
    await page.clock.fastForward(533);
    await sent;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await expect(input).toHaveValue('銀行');
    await expect(link).toHaveCount(0);
    await expect(page.getByTestId('stock-search-status')).toBeEmpty();
    response.resolve();
    await expect(page.getByRole('link', { name: /架空銀行/ })).toBeVisible();
    await expect(page.getByTestId('stock-candidate-row').filter({ visible: true })).toHaveCount(1);
  });
}

test('入力直後は古い候補を読み上げず上下キーとEnterで新しい検索を確定する', async ({ page }) => {
  await setupHoldingMocks(page, []);
  await page.route(ROUTES.candidates, route => {
    const query = new URL(route.request().url()).searchParams.get('query');
    const items = query === '架空' ? [MOCK_STOCK, MOCK_STOCK_2] : [MOCK_STOCK_3];
    return route.fulfill({ json: { items, total: items.length, truncated: false } });
  });
  await page.clock.install();
  await page.goto('/search?query=架空');
  const link = page.getByRole('link', { name: /架空ゲーム/ });
  await expect(link).toBeVisible();
  await page.clock.pauseAt(new Date(Date.now() + 1000));
  const input = page.getByRole('searchbox');
  await input.fill('精密');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowUp');
  await expect(input).toBeFocused();
  await expect(link).toHaveCount(0);
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/search?code=9907');
});

test('入力を変えた直後のさらに表示は検索語を戻さず新しい検索を妨げない', async ({ page }) => {
  await setupHoldingMocks(page, []);
  await page.route(ROUTES.candidates, (route) => {
    const query = new URL(route.request().url()).searchParams.get('query');
    const json = query === '架空'
      ? { items: [MOCK_STOCK, MOCK_STOCK_2], total: 3, truncated: true }
      : { items: [MOCK_STOCK_3], total: 1, truncated: false };
    return route.fulfill({ json });
  });
  await page.clock.install();
  await page.goto('/search?query=' + encodeURIComponent('架空'));
  const more = page.getByTestId('stock-candidates-show-more');
  await expect(more).toBeVisible();
  const box = (await more.boundingBox())!;
  await page.clock.pauseAt(new Date(Date.now() + 1000));
  const input = page.getByRole('searchbox');
  await input.fill('精密');
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect(input).toHaveValue('精密');
  await page.clock.fastForward(500);
  await expect(page.getByTestId('stock-candidate-row').filter({ visible: true })).toHaveText([/9907/]);
});

test('続きはさらに表示で足せて件数はN件の形で出る', async ({ page }) => {
  await setupHoldingMocks(page, [holdingRow('holding-1', '特定')]);
  await page.route(ROUTES.candidates, (route) => {
    const url = new URL(route.request().url());
    expect(url.searchParams.get('query')).toBe('架空');
    const limit = url.searchParams.get('limit');
    expect(['20', '40'].includes(limit ?? '')).toBe(true);
    if (limit === '40') {
      return route.fulfill({
        json: { items: [MOCK_STOCK, MOCK_STOCK_2, MOCK_STOCK_3], total: 3, truncated: false },
      });
    }
    return route.fulfill({
      json: { items: [MOCK_STOCK, MOCK_STOCK_2], total: 3, truncated: true },
    });
  });

  await page.goto('/search');
  await page.getByRole('searchbox').fill('架空');
  await page.keyboard.press('Enter');

  await expect(page.getByTestId('stock-candidates-count')).toHaveText('3件');
  await expect(page.getByTestId('stock-candidate-row').filter({ visible: true })).toHaveCount(2);
  await page.getByRole('button', { name: 'さらに表示' }).click();
  await expect(page.getByTestId('stock-candidate-row').filter({ visible: true })).toHaveCount(3);
  await expect(page.getByTestId('stock-candidates-count')).toHaveText('3件');
  await expect(page.getByRole('button', { name: 'さらに表示' })).toHaveCount(0);
});

for (const width of [1280, 390]) {
  test(`さらに表示で追加分の先頭に移り、Tabで候補をたどれる（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 600 });
    await setupHoldingMocks(page, []);
    const items = Array.from({ length: 36 }, (_, i) => ({
      ...MOCK_STOCK, code: String(9901 + i), name: `架空工業${i + 1}`,
    }));
    await page.route(ROUTES.candidates, route => {
      const limit = Number(new URL(route.request().url()).searchParams.get('limit'));
      return route.fulfill({ json: {
        items: items.slice(0, limit), total: items.length, truncated: limit < items.length,
      } });
    });
    await page.goto('/search');
    await page.getByRole('searchbox').fill('架空');
    const more = page.getByRole('button', { name: 'さらに表示' });
    await more.press('Enter');
    const rows = page.getByTestId('stock-candidate-row').filter({ visible: true });
    await expect(rows).toHaveCount(items.length);
    const first = rows.nth(20);
    await expect(width === 390 ? first.getByRole('link') : first).toBeFocused();
    await expect(first).toBeInViewport();
    await page.keyboard.press('Tab');
    const index = width === 390 ? 21 : 20;
    const link = rows.nth(index).getByRole('link');
    await expect(link).toBeFocused();
    await link.press('Enter');
    const heading = page.getByTestId('stock-search-result-heading');
    await expect(heading).toBeVisible();
    await expect(heading).toContainText(items[index].code);
    await expect(heading).toContainText(items[index].name);
    await expect(page.getByRole('searchbox')).toHaveValue('架空');
  });
}

test('存在しないコードの自由入力は候補検索に切り替わる', async ({ page }) => {
  await mockSession(page);
  await page.route(ROUTES.stock, (route) => {
    if (route.request().url().includes('query=9990')) {
      return route.fulfill({
        status: 404,
        contentType: 'application/json',
        body: JSON.stringify({ error: 'not found' }),
      });
    }
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_STOCK),
    });
  });
  await page.route(ROUTES.candidates, (route) =>
    route.fulfill({
      json: { items: [MOCK_STOCK, MOCK_STOCK_2], total: 2, truncated: false },
    }),
  );
  await page.route(ASSET_ROUTES.assetBalances, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ data: [], total: 0, page: 1, per_page: 0 }),
    }),
  );
  await page.route(ASSET_ROUTES.dividendBatch, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ items: [] }),
    }),
  );

  await page.goto('/search');
  await page.getByRole('searchbox').fill('9990');
  await page.keyboard.press('Enter');
  // 単数APIの404から候補検索へ切り替わり、一覧が出る
  const first = page.getByRole('link', { name: /架空ゲーム/ }).first();
  await expect(first).toBeVisible();
  await first.click();
  await expect(page).toHaveURL('/search?code=9905&query=9990');
  await expect(page.getByRole('heading', { name: /架空ゲーム/ })).toBeVisible();
});

test('保有一覧の取得失敗は再試行できる', async ({ page }) => {
  await mockSession(page);
  await page.route(ROUTES.stock, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_STOCK),
    }),
  );
  let listCalls = 0;
  await page.route(ASSET_ROUTES.assetBalances, (route) => {
    listCalls += 1;
    // 500 はクライアント側で1回リトライされるので、初回表示は2リクエスト分を失敗させる
    if (listCalls <= 2) {
      return route.fulfill({
        status: 500,
        contentType: 'application/json',
        body: JSON.stringify({ error: 'server error' }),
      });
    }
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        data: [holdingRow('holding-1', '特定')],
        total: 1,
        page: 1,
        per_page: 1,
      }),
    });
  });
  await page.route(ASSET_ROUTES.dividendBatch, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ items: [] }),
    }),
  );

  await page.goto('/search?code=9905');
  await expect(page.getByText('架空ゲーム')).toBeVisible();
  await expect(page.getByRole('heading', { name: '保有情報' })).toHaveCount(0);

  await page.getByRole('button', { name: '再読み込み' }).click();
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();
});

test('銘柄マスタに無い保有銘柄も保有情報が出る', async ({ page }) => {
  const holding = holdingRow('holding-1', '特定');
  await mockSession(page);
  await page.route(ROUTES.stock, (route) =>
    route.fulfill({
      status: 404,
      contentType: 'application/json',
      body: JSON.stringify({ error: 'not found' }),
    }),
  );
  // ?code= の404後は候補検索に切り替わる。未収録のため空で返る
  await page.route(ROUTES.candidates, (route) =>
    route.fulfill({ json: { items: [], total: 0, truncated: false } }),
  );
  await page.route(ASSET_ROUTES.assetBalances, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        data: [holding],
        total: 1,
        page: 1,
        per_page: 1,
      }),
    }),
  );
  await page.route(ASSET_ROUTES.dividendBatch, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ items: [] }),
    }),
  );

  await page.goto('/search?code=9905');
  const heading = page.getByTestId('stock-search-result-heading');
  await expect(heading).toContainText(holding.security_code);
  await expect(heading).toContainText(holding.security_name);
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();
  await expect(page.getByTestId('holding-rows').getByText('¥2,600')).toBeVisible();
  await expect(page.getByText('該当する銘柄が見つかりませんでした')).toBeVisible();

  await page.goto('/search?code=9905&query=架空');
  await expect(page.getByTestId('stock-search-result-heading')).toBeVisible();
  await expect(page.getByTestId('holding-rows').first()).toBeVisible();
});

test('複数候補を残して保有一覧の取得失敗を表示し、再試行で価格が戻る', async ({ page }) => {
  await setupHoldingMocks(page, [holdingRow('holding-1', '特定')]);
  await mockEmptyFundBalances(page);
  await page.route(ASSET_ROUTES.assetBalances, route => route.fulfill({ status: 400, json: {} }), { times: 1 });
  await page.route(ROUTES.candidates, route =>
    route.fulfill({ json: { items: [MOCK_STOCK, MOCK_STOCK_2], total: 2, truncated: false } }),
  );

  await page.goto('/search?query=架空');
  const rows = page.getByTestId('stock-candidate-row').filter({ visible: true });
  await expect(rows).toHaveCount(2);
  const error = page.getByTestId('list-load-error');
  await expect(error.getByRole('alert')).toBeVisible();
  await error.getByRole('button').click();
  await expect(rows.filter({ hasText: MOCK_STOCK.code })).toContainText(/2,?600/);
  await expect(rows).toHaveCount(2);
  await expect(error).toHaveCount(0);
});

test('候補が空でも保有一覧の取得失敗は再試行できる', async ({ page }) => {
  await mockSession(page);
  await page.route(ROUTES.stock, (route) =>
    route.fulfill({
      status: 404,
      contentType: 'application/json',
      body: JSON.stringify({ error: 'not found' }),
    }),
  );
  await page.route(ROUTES.candidates, (route) =>
    route.fulfill({ json: { items: [], total: 0, truncated: false } }),
  );
  let listCalls = 0;
  await page.route(ASSET_ROUTES.assetBalances, (route) => {
    listCalls += 1;
    // 500 はクライアント側で1回リトライされるので、初回表示は2リクエスト分を失敗させる
    if (listCalls <= 2) {
      return route.fulfill({
        status: 500,
        contentType: 'application/json',
        body: JSON.stringify({ error: 'server error' }),
      });
    }
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        data: [holdingRow('holding-1', '特定')],
        total: 1,
        page: 1,
        per_page: 1,
      }),
    });
  });
  await page.route(ASSET_ROUTES.dividendBatch, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ items: [] }),
    }),
  );

  await page.goto('/search?code=9905');
  await expect(page.getByRole('button', { name: '再読み込み' })).toBeVisible();
  await page.getByRole('button', { name: '再読み込み' }).click();
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();
});

const MOCK_STOCK_2 = {
  date: '2024-03-01',
  code: '9906',
  name: '架空エレクトロニクス',
  market_category: 'プライム',
  industry_category_33: '電気機器',
  industry_category_17: '情報通信・サービスその他',
  size_category: 'TOPIX Large70',
  current_price: 1980.5,
  prev_close: 2000,
  price_as_of: '2026-10-20',
};

const MOCK_STOCK_3 = {
  date: '2024-03-01',
  code: '9907',
  name: '架空精密機器',
  market_category: 'プライム',
  industry_category_33: '精密機器',
  industry_category_17: '情報通信・サービスその他',
  size_category: 'TOPIX Large70',
};

async function setupTwoStockMocks(page: Page) {
  await mockSession(page);
  await page.route(ROUTES.stock, (route) => {
    const url = route.request().url();
    const body = url.includes('query=9905') ? MOCK_STOCK : MOCK_STOCK_2;
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(body),
    });
  });
  await page.route(ROUTES.candidates, (route) =>
    route.fulfill({ json: { items: [MOCK_STOCK_2], total: 1, truncated: false } }),
  );
  await page.route(ASSET_ROUTES.assetBalances, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        data: [holdingRow('holding-1', '特定')],
        total: 1,
        page: 1,
        per_page: 1,
      }),
    }),
  );
  await page.route(ASSET_ROUTES.dividendBatch, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ items: [] }),
    }),
  );
}

test('存在しない銘柄名の検索失敗では前の銘柄の保有情報を出さない', async ({ page }) => {
  await mockSession(page);
  await page.route(ROUTES.candidates, (route) =>
    route.fulfill({ json: { items: [], total: 0, truncated: false } }),
  );
  await page.route(ROUTES.stock, (route) => {
    if (route.request().url().includes('query=9905')) {
      return route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify(MOCK_STOCK),
      });
    }
    return route.fulfill({
      status: 404,
      contentType: 'application/json',
      body: JSON.stringify({ error: 'not found' }),
    });
  });
  await page.route(ASSET_ROUTES.assetBalances, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        data: [holdingRow('holding-1', '特定')],
        total: 1,
        page: 1,
        per_page: 1,
      }),
    }),
  );
  await page.route(ASSET_ROUTES.dividendBatch, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ items: [] }),
    }),
  );

  await page.goto('/search?code=9905');
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();

  await page.getByRole('searchbox').fill('存在しない架空の名前');
  await page.keyboard.press('Enter');
  await expect(page.getByText('該当する銘柄が見つかりませんでした')).toBeVisible();
  await expect(page.getByRole('heading', { name: '保有情報' })).toHaveCount(0);
});

test('銘柄名検索の成功後は戻るで前の銘柄に戻れる', async ({ page }) => {
  await setupTwoStockMocks(page);

  await page.goto('/search?code=9905');
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();

  await page.getByRole('searchbox').fill('架空エレクトロニクス');
  await page.keyboard.press('Enter');
  // 候補が1件だけなら一覧を飛ばして結果を出す
  await expect(page).toHaveURL('/search?code=9906');
  await expect(page.getByText('架空エレクトロニクス')).toBeVisible();

  await page.goBack();
  await expect(page).toHaveURL('/search?code=9905');
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();
});

test('候補が1件だけの名前検索は一覧を飛ばして結果を出し戻るで検索前に戻れる', async ({ page }) => {
  await setupTwoStockMocks(page);

  await page.goto('/search');
  await page.getByRole('searchbox').fill('架空エレクトロニクス');
  const detailRequests: string[] = [];
  page.on('request', (request) => {
    if (ROUTES.stock.test(request.url())) detailRequests.push(request.url());
  });
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/search?code=9906');
  await expect(page.getByText('架空エレクトロニクス')).toBeVisible();
  expect(detailRequests).toEqual([]);
  await expect(page.getByRole('link', { name: /架空エレクトロニクス.*9906/ })).toHaveCount(0);

  await page.goBack();
  await expect(page).toHaveURL('/search');
  await expect(page.getByRole('searchbox')).toBeVisible();
  await expect(page.getByText('架空エレクトロニクス')).toHaveCount(0);
});

test('候補が1件だけのクエリURLを直接開くと結果に置き換わる', async ({ page }) => {
  await setupTwoStockMocks(page);

  await page.goto('/search?query=%E6%9E%B6%E7%A9%BA%E3%82%A8%E3%83%AC%E3%82%AF%E3%83%88%E3%83%AD%E3%83%8B%E3%82%AF%E3%82%B9');
  await expect(page).toHaveURL('/search?code=9906');
  await expect(page.getByText('架空エレクトロニクス')).toBeVisible();
});

test('持っていない銘柄でも見出しに株価と前日比が出る', async ({ page }) => {
  await setupHoldingMocks(page, []);

  await page.goto('/search?code=9905');
  await expect(page.getByText('架空ゲーム')).toBeVisible();

  const price = page.getByTestId('stock-price');
  await expect(price).toContainText('¥2,600');
  await expect(price).toContainText('¥50');
  await expect(price.getByText('2026/10/20')).toBeVisible();
  await expect(price.getByText('(')).toHaveCount(0);
  await expect(price.getByText('時点')).toHaveCount(0);
  await expect(price.getByText('株価').and(page.locator(':not(.sr-only)'))).toHaveCount(0);
  await expect(price.getByText('—')).toHaveCount(0);
});

test('持っている銘柄の株価は見出しだけに出て保有情報が外部サイトの前にある', async ({ page }) => {
  await setupHoldingMocks(page, [holdingRow('holding-1', '特定')]);

  await page.goto('/search?code=9905');
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();

  const price = page.getByTestId('stock-price');
  await expect(price).toContainText('¥2,600');
  const section = page.getByLabel('保有情報', { exact: true });
  await expect(section.getByText('株価')).toHaveCount(0);
  const links = page.getByTestId('stock-links');
  expect((await section.boundingBox())!.y).toBeLessThan((await links.boundingBox())!.y);
});

for (const held of [false, true]) {
  test(`共有株価がないときは${held ? '保有情報にCSVの株価を残す' : '株価の行を省く'}`, async ({ page }) => {
    const rows = held ? [holdingRow('holding-1', '特定')] : [];
    await setupHoldingMocks(page, rows);
    await page.route(ROUTES.stock, (route) =>
      route.fulfill({
        json: { ...MOCK_STOCK, current_price: null, prev_close: null, price_as_of: null },
      }),
    );
    await page.goto('/search?code=9905');
    await expect(page.getByRole('heading', { name: /9905.*架空ゲーム/ })).toBeVisible();
    await expect(page.getByTestId('stock-price')).toHaveCount(0);
    if (held) {
      await expect(page.getByTestId('holding-rows').getByText('¥2,600')).toBeVisible();
    }
  });
}

test('口座ごとは折りたたまれ開くと行の形で出る', async ({ page }) => {
  await setupHoldingMocks(page, [
    holdingRow('holding-1', '特定'),
    holdingRow('holding-2', 'NISA成長', 50),
  ]);

  await page.goto('/search?code=9905');
  const section = page.getByLabel('保有情報', { exact: true });
  const toggles = section.getByTestId('holding-account-toggle');
  await expect(toggles).toHaveCount(2);
  await expect(section.getByTestId('holding-account-details').first()).not.toBeVisible();
  await toggles.first().click();
  await expect(toggles.first()).toHaveAttribute('aria-expanded', 'true');
  await expect(section.getByTestId('holding-account-details').first()).toBeVisible();
  await expect(section.getByTestId('holding-account-details').first().getByText('取得単価')).toBeVisible();
});

test('口座ごとの折りたたみはキーボードで開く', async ({ page }) => {
  await setupHoldingMocks(page, [
    holdingRow('holding-1', '特定'),
    holdingRow('holding-2', 'NISA成長', 50),
  ]);

  await page.goto('/search?code=9905');
  const section = page.getByLabel('保有情報', { exact: true });
  const toggle = section.getByTestId('holding-account-toggle').first();
  await toggle.focus();
  await expect(toggle).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  await expect(section.getByTestId('holding-account-details').first()).toBeVisible();
});

test('保有情報の配当と単価は緑にならない', async ({ page }) => {
  await setupHoldingMocks(page, [holdingRow('holding-1', '特定')]);

  await page.goto('/search?code=9905');
  const section = page.getByLabel('保有情報', { exact: true });
  const rows = section.getByTestId('holding-rows').first();
  for (const label of ['数量', '取得単価', '取得総額', '年間予想配当(税引前)']) {
    const row = rows.locator('.summary-item', { hasText: label });
    await expect(row.locator('.text-positive')).toHaveCount(0);
  }
});
