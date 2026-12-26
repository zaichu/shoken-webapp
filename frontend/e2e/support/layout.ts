import type { Locator, Page } from '@playwright/test';
import { expect } from './test';

// 合計は PC の表の行とスマホの一覧の先頭の両方に描かれるため、見えている側だけを返す
export function listTotal(page: Page): Locator {
  return page.getByTestId('list-total').filter({ visible: true });
}

export async function expectAmountFits(amount: Locator) {
  await expect(amount).toBeVisible();
  const overflow = await amount.evaluate((el) => {
    const range = document.createRange();
    range.selectNodeContents(el);
    const text = range.getBoundingClientRect();
    let left = 0;
    let right = window.innerWidth;
    for (let parent = el.parentElement; parent; parent = parent.parentElement) {
      if (getComputedStyle(parent).display === 'contents') continue;
      const box = parent.getBoundingClientRect();
      left = Math.max(left, box.left);
      right = Math.min(right, box.right);
    }
    return Math.max(left - text.left, text.right - right);
  });
  expect(overflow, await amount.innerText()).toBeLessThanOrEqual(1);
}

// .app-scroll を最下端までスクロールしたとき、頁枠の本文末尾がフッターの上端を
// 越えないことを確かめる(頁枠が縮むと本文が枠の下へはみ出してフッターに重なる)
export async function expectFooterBelowContent(page: Page) {
  const info = await page.evaluate(() => {
    const scroller = document.querySelector<HTMLElement>('.app-scroll');
    const footer = scroller?.querySelector<HTMLElement>(':scope > footer');
    const frame = scroller?.querySelector<HTMLElement>('.page-frame');
    const body = frame?.lastElementChild as HTMLElement | null;
    if (!scroller || !footer || !frame || !body) return null;
    scroller.scrollTop = scroller.scrollHeight - scroller.clientHeight;
    return {
      footerTop: footer.getBoundingClientRect().top,
      bodyBottom: body.getBoundingClientRect().bottom,
      scrollHeight: scroller.scrollHeight,
      viewportHeight: scroller.clientHeight,
      frameScrollHeight: frame.scrollHeight,
    };
  });
  expect(info, '.app-scroll / footer / .page-frame が見つからない').not.toBeNull();
  expect(
    info!.footerTop,
    `フッターの上端(${info!.footerTop.toFixed(1)})が本文の末尾(${info!.bodyBottom.toFixed(1)})より上にあり、本文と重なっている`,
  ).toBeGreaterThanOrEqual(info!.bodyBottom);
}

// 表が横にはみ出さずに枠に収まることを確かめる(右端の列が切れないこと)
export async function expectTableFit(page: Page) {
  const table = page.getByRole('table');
  await expect(table).toBeVisible();
  await expect(table.locator('tbody tr').last()).toBeVisible();
  const metrics = await table.evaluate((element) => {
    const wrapper = element.parentElement!;
    const rect = element.getBoundingClientRect();
    const wrapperRect = wrapper.getBoundingClientRect();
    return {
      left: rect.left,
      right: rect.right,
      wrapperLeft: wrapperRect.left,
      wrapperRight: wrapperRect.right,
      scrollWidth: wrapper.scrollWidth,
      clientWidth: wrapper.clientWidth,
    };
  });
  expect(metrics.left).toBeGreaterThanOrEqual(metrics.wrapperLeft - 1);
  expect(metrics.right).toBeLessThanOrEqual(metrics.wrapperRight + 1);
  expect(metrics.scrollWidth).toBeLessThanOrEqual(metrics.clientWidth + 1);
}
