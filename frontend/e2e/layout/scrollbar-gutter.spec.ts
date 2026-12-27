import { expect, test, json, paginated, mockSession } from '../support/test';

// 国内株式(32件で縦スクロールが出る)と投資信託(1件で出ない)を行き来しても、
// 本文の左端が動かない。中央寄せの本文幅がスクロールバーの有無で変わると
// 見出し・タブ・帯・表が左右にずれるため、.app-scroll に scrollbar-gutter: stable を置く。
// 縦にスクロールするのは .app-scroll だけにする。行内の sr-only(absolute配置)が
// 窓のスクロール領域を延ばして右端に2本目の帯を出さないよう、.app-scroll を
// relative にして基準を main に留め、body は clip する。

const STOCKS = Array.from({ length: 32 }, (_, i) => ({
  id: `asset-balance-${i + 1}`,
  created_at: '2026-01-01T00:00:00Z',
  security_code: String(9900 + i),
  security_name: `架空ホールディングス${i + 1}号長期運用ファンド`,
  shares: 100 + i * 37,
  average_purchase_price: 1000 + i * 123.45,
  total_purchase_amount: (100 + i * 37) * (1000 + i * 123.45),
  current_price: 1100 + i * 111.11,
  daily_change: i % 3 === 0 ? -i : i,
}));

const FUNDS = [
  {
    id: 'fund-1',
    created_at: '2026-01-01T00:00:00Z',
    fund_name: '架空インデックス 全世界株式（オール・ワールド）投信ファンド第3号',
    account: '特定',
    dividends_course: '再投資型',
    shares: 10000,
    average_purchase_price: 10000,
    total_purchase_amount: 100000,
    base_price: 11000,
    base_price_day_change: 50,
    base_price_month_change: 120,
    market_value: 110000,
    profit_loss: 10000,
    profit_loss_rate: 10.0,
    total_return: 10000,
    price_as_of: '2026-01-05',
    price_source: 'api',
    nav_is_latest: true,
    expected_nav_date: null,
  },
];

test('スクロールバーの有無で行が違っても本文の左端が動かない', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await mockSession(page);
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(STOCKS, { per_page: 1000 }))),
  );
  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(FUNDS, { per_page: 1000 }))),
  );
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })),
  );

  await page.goto('/assetbalance?tab=stock');
  await expect(page.getByTestId('asset-holdings-table')).toBeVisible();

  const gutter = await page.evaluate(() => {
    const scroller = document.querySelector<HTMLElement>('.app-scroll')!;
    return getComputedStyle(scroller).scrollbarGutter;
  });
  expect(gutter, '.app-scroll はスクロールバーの幅を常に確保する').toBe('stable');

  // 右端のスクロールバー(とガター)は1か所だけにする。窓(html・body)側には置かず、
  // 画面では窓自体をスクロールさせない(本文 main(.app-scroll) の1か所だけで流す)
  const rootGutter = await page.evaluate(
    () => getComputedStyle(document.documentElement).scrollbarGutter,
  );
  expect(rootGutter, '窓側にガターを取らない').toBe('auto');

  // html の縦を hidden・clip にすると、スマホの引っ張って更新が効かなくなる
  const rootOverflow = await page.evaluate(
    () => getComputedStyle(document.documentElement).overflowY,
  );
  expect(rootOverflow, '引っ張って更新を止めない').toBe('auto');

  // 窓のスクロール領域は画面に収まる。プログラムから動かしても窓は動かない
  const windowStill = await page.evaluate(() => {
    window.scrollTo(0, 1000);
    const top = window.scrollY;
    window.scrollTo(0, 0);
    return {
      top,
      overflow:
        document.scrollingElement!.scrollHeight <= window.innerHeight + 1,
    };
  });
  expect(windowStill.top, '窓を動かしても窓は動かない').toBe(0);
  expect(windowStill.overflow, '窓のスクロール領域は画面に収まる').toBe(true);

  // 縦にスクロールするのは .app-scroll だけ。奥の要素へ飛んでも窓は動かない
  // (設定の目次リンクなどの scrollIntoView と同じ動き)
  const intoView = await page.evaluate(() => {
    const scroller = document.querySelector<HTMLElement>('.app-scroll')!;
    document.querySelector<HTMLElement>('.app-scroll > footer')!.scrollIntoView();
    const windowTop = window.scrollY;
    const scrollerTop = scroller.scrollTop;
    scroller.scrollTop = 0;
    return { windowTop, scrollerTop };
  });
  expect(intoView.windowTop, '奥へ飛んでも窓は動かない').toBe(0);
  expect(intoView.scrollerTop, '奥へ飛ぶと .app-scroll が流れる').toBeGreaterThan(0);

  // 縦にスクロールするのは .app-scroll だけ
  const scrolled = async () =>
    page.evaluate(() => {
      const scroller = document.querySelector<HTMLElement>('.app-scroll')!;
      const frame = document.querySelector<HTMLElement>('.page-frame')!;
      const over = (element: HTMLElement) =>
        element.scrollHeight > element.clientHeight + 1;
      return {
        tall: frame.scrollHeight > scroller.clientHeight,
        appScroll: over(scroller),
      };
    });
  const long = await scrolled();
  expect(long.tall, '国内株式の本文は画面より高い').toBe(true);
  expect(long.appScroll, '長いページは .app-scroll がスクロールする').toBe(true);

  const heading = page.getByRole('heading', { name: '資産管理' });
  const before = await heading.boundingBox();
  expect(before).not.toBeNull();

  await page.getByTestId('asset-kind-tab-fund').first().click();
  await expect(page.getByTestId('asset-fund-table')).toBeVisible();

  const short = await page.evaluate(() => {
    const scroller = document.querySelector<HTMLElement>('.app-scroll')!;
    const frame = document.querySelector<HTMLElement>('.page-frame')!;
    return frame.scrollHeight <= scroller.clientHeight + 1;
  });
  expect(short, '投資信託の本文は画面に収まる').toBe(true);

  // 短いページはフッター分だけしかはみ出さない。本文の幅は変わらない
  const shortRange = await page.evaluate(() => {
    const scroller = document.querySelector<HTMLElement>('.app-scroll')!;
    const footer = document.querySelector<HTMLElement>('.app-scroll > footer')!;
    return scroller.scrollHeight - scroller.clientHeight - footer.offsetHeight;
  });
  expect(
    shortRange,
    '短いページのはみ出しはフッター分だけ(本文の幅は変わらない)',
  ).toBeLessThanOrEqual(1);

  const after = await heading.boundingBox();
  expect(after).not.toBeNull();
  expect(
    Math.abs(after!.x - before!.x),
    '行の長さが違っても本文の左端が動かない',
  ).toBeLessThanOrEqual(1);
});
