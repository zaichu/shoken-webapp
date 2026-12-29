import type { Page } from '@playwright/test';
import { expect, test, json, paginated, mockSession } from '../support/test';

test.use({ viewport: { width: 390, height: 844 } });

function dividendRow(index: number) {
  const day = String((index % 28) + 1).padStart(2, '0');
  return {
    id: `00000000-0000-0000-0000-00000000${String(index).padStart(4, '0')}`,
    settlement_date: `2024-03-${day}`,
    product: '特定口座',
    account: '架空証券',
    security_code: `99${String(10 + (index % 80))}`,
    security_name: `架空銘柄${index}`,
    unit_price: 30.0,
    shares: 100,
    dividends_before_tax: 3000,
    taxes: 609,
    net_amount_received: 2391,
    created_at: `2024-03-${day}T00:00:00Z`,
  };
}

async function mockLongList(page: Page) {
  await mockSession(page);
  const rows = Array.from({ length: 40 }, (_, index) => dividendRow(index));
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(rows))),
  );
  await page.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([]))),
  );
  await page.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([]))),
  );
}

async function appScrollTop(page: Page): Promise<number> {
  return page.evaluate(() => {
    const scroller = document.querySelector<HTMLElement>('.app-scroll');
    return scroller ? scroller.scrollTop : window.scrollY;
  });
}

async function scrolledToBottom(page: Page): Promise<void> {
  await page.evaluate(() => {
    const scroller = document.querySelector<HTMLElement>('.app-scroll');
    if (scroller) {
      scroller.scrollTop = scroller.scrollHeight;
    } else {
      window.scrollTo(0, document.body.scrollHeight);
    }
  });
  await expect
    .poll(async () => appScrollTop(page), { timeout: 5000 })
    .toBeGreaterThan(200);
}

async function dialogCenter(page: Page, testid: string) {
  const dialog = page.getByTestId(testid);
  await expect(dialog).toBeVisible();
  await expect(page.getByRole('dialog')).toBeVisible();
  const box = await dialog.boundingBox();
  expect(box).not.toBeNull();
  const viewport = page.viewportSize() ?? { width: 390, height: 844 };
  const centerX = box!.x + box!.width / 2;
  const centerY = box!.y + box!.height / 2;
  expect(Math.abs(centerX - viewport.width / 2)).toBeLessThan(60);
  expect(Math.abs(centerY - viewport.height / 2)).toBeLessThan(120);
  return dialog;
}

async function openReceiptsFromHome(page: Page) {
  await page.route('**/api/v1/**', (route) => route.fulfill(json(paginated([]))));
  await mockLongList(page);
  await page.goto('/');
  await page.getByRole('navigation').getByRole('link', { name: '取引明細' }).locator('visible=true').click();
  await expect(page.getByTestId('receipt-card')).toHaveCount(40);
}

async function openDetailAfterBack(page: Page) {
  await page.locator('nav a[href="/performance"]:visible').click();
  await expect(page).toHaveURL('/performance');
  await page.goBack();
  const row = page.getByTestId('receipt-row-button').first();
  await row.click();
  await expect(page.getByRole('dialog')).toBeVisible();
  return row;
}

test('戻った一覧で詳細を閉じても進む操作で損益に移れる', async ({ page }) => {
  await openReceiptsFromHome(page);
  await openDetailAfterBack(page);
  await page.getByTestId('detail-dialog-close').click();
  await expect(page.getByRole('dialog')).toBeHidden();
  await page.goForward();
  await expect(page).toHaveURL('/performance');
});

test('進む先があっても戻る1回で詳細だけを閉じ、次の戻るでホームへ移る', async ({ page }) => {
  await openReceiptsFromHome(page);
  const row = await openDetailAfterBack(page);
  await page.goBack();
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(row).toBeFocused();
  await expect(page).toHaveURL('/receipts');
  await page.goBack();
  await expect(page).toHaveURL('/');
  await page.goForward();
  await page.goForward();
  await expect(page).toHaveURL('/performance');
});

test('直前が別文書なら戻る1回で詳細を閉じ、次の戻るで別文書に戻る', async ({ page }) => {
  await mockLongList(page);
  await page.goto('/');
  await page.goto('/receipts');
  await openDetailAfterBack(page);
  await page.goBack();
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(page).toHaveURL('/receipts');
  await page.goBack();
  await expect(page).toHaveURL('/');
});

test('PCの条件の小窓も戻る1回で閉じる', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await openReceiptsFromHome(page);
  await page.getByRole('button', { name: '＋ 口座' }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.goBack();
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(page).toHaveURL('/receipts');
});

test('戻る1回で明細の詳細だけを閉じ、同じ行に戻る', async ({ page }) => {
  await openReceiptsFromHome(page);
  await page.getByRole('tab', { name: /国内株式/ }).click();
  await page.getByRole('tab', { name: /配当/ }).click();
  const row = page.getByTestId('receipt-row-button').nth(30);
  await row.scrollIntoViewIfNeeded();
  const before = await appScrollTop(page);
  expect(before).toBeGreaterThan(200);
  await row.click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.goBack();
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(page).toHaveURL('/receipts?tab=dividend');
  await expect(row).toBeFocused();
  expect(await appScrollTop(page)).toBe(before);
  await page.goBack();
  await expect(page).toHaveURL('/');
});

test('詳細を開いたまま再読み込みしても一覧から1回でホームに戻れる', async ({ page }) => {
  await openReceiptsFromHome(page);
  await page.getByTestId('receipt-row-button').first().click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.reload();
  await expect(page.getByTestId('receipt-card')).toHaveCount(40);
  await expect(page.getByRole('dialog')).toBeHidden();
  await page.goBack();
  await expect(page).toHaveURL('/');
});

test('条件と並べ替えを繰り返し閉じても、次の戻る1回で元の画面へ移る', async ({ page }) => {
  await openReceiptsFromHome(page);
  const initial = await page.evaluate(() => history.length);
  for (const close of [
    () => page.goBack(),
    () => page.getByTestId('search-dialog-close').click(),
    () => page.getByTestId('search-dialog-backdrop').click({ position: { x: 4, y: 4 } }),
    () => page.keyboard.press('Escape'),
  ]) {
    await page.getByTestId('receipts-search-sheet-entry').click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await close();
    await expect(page.getByRole('dialog')).toBeHidden();
    await expect(page).toHaveURL('/receipts');
    expect(await page.evaluate(() => history.length)).toBeLessThanOrEqual(initial + 1);
  }
  await page.goBack();
  await expect(page).toHaveURL('/');
  await page.goForward();
  await expect(page).toHaveURL('/receipts');
  await expect(page.getByRole('dialog')).toBeHidden();
});

test('幅を往復しても明細の詳細と位置が残り、スマホからの印刷時は表になる', async ({ page }) => {
  await mockLongList(page);
  await page.goto('/receipts');
  const list = page.getByTestId('receipt-card-list');
  const table = page.getByTestId('receipt-table-card').locator('table');
  const row = list.getByTestId('receipt-row-button').nth(12);
  await row.click();
  const dialog = page.getByTestId('receipt-detail-dialog');
  await expect(dialog).toBeVisible();
  const name = await dialog.getByRole('heading').innerText();
  const top = await appScrollTop(page);
  expect(top).toBeGreaterThan(0);

  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(table).toBeVisible();
  await expect(dialog.getByRole('heading')).toHaveText(name);
  await expect.poll(() => appScrollTop(page)).toBe(top);
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(list).toBeVisible();
  await expect(dialog.getByRole('heading')).toHaveText(name);
  await expect.poll(() => appScrollTop(page)).toBe(top);
  await dialog.getByTestId('detail-dialog-close').click();
  await expect(dialog).toBeHidden();
  await expect(table).toHaveCount(0);

  await page.emulateMedia({ media: 'print' });
  await expect(table).toBeVisible();
  await expect(table).toContainText(name);
  await expect(list).toBeHidden();
  await page.emulateMedia({ media: 'screen' });
  await expect(table).toHaveCount(0);
  await expect(list).toBeVisible();
});

test('スマホ: 一覧の下端で詳細ダイアログを開いても中央に出て後ろは動かない', async ({
  page,
}) => {
  await mockLongList(page);
  await page.goto('/receipts');
  await expect(page.getByTestId('receipt-card')).toHaveCount(40);

  await scrolledToBottom(page);
  const before = await appScrollTop(page);

  const lastCard = page.getByTestId('receipt-card').last();
  await lastCard.getByTestId('receipt-row-button').click();
  const dialog = await dialogCenter(page, 'receipt-detail-dialog');

  await page.mouse.move(8, 8);
  await page.mouse.wheel(0, 800);
  await expect.poll(async () => appScrollTop(page)).toBe(before);

  await dialog.getByTestId('detail-dialog-close').click();
  await expect(dialog).toBeHidden();
  expect(await appScrollTop(page)).toBe(before);
});

test('スマホ: 検索ダイアログは中央に出て後ろは動かない', async ({ page }) => {
  await mockLongList(page);
  await page.goto('/receipts');
  await expect(page.getByTestId('receipt-card')).toHaveCount(40);

  await scrolledToBottom(page);
  const before = await appScrollTop(page);

  // 入口を押すとき指は画面を動かさない。click は要素まで寄せるため
  // 開く操作自体はスクロールなしの発行で行う
  await page.evaluate(() => {
    document
      .querySelector('[data-testid="receipts-search-sheet-entry"]')
      ?.dispatchEvent(new MouseEvent('click', { bubbles: true }));
  });
  const dialog = await dialogCenter(page, 'receipts-search-sheet');

  await page.mouse.move(8, 8);
  await page.mouse.wheel(0, 800);
  await expect.poll(async () => appScrollTop(page)).toBe(before);

  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  expect(await appScrollTop(page)).toBe(before);
});
