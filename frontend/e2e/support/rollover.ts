import type { Page } from '@playwright/test';
import { test } from './test';

export function rolloverTests(define: (yearEnd: boolean) => void) {
  for (const timezoneId of ['Asia/Tokyo', 'America/Los_Angeles', 'Pacific/Auckland']) {
    for (const yearEnd of [true, false]) {
      test.describe(`日本時間の${yearEnd ? '年越し' : '月越し'} ${timezoneId}`, () => {
        test.use({ timezoneId });
        test.beforeEach(async ({ page }) => {
          const day = yearEnd ? '2026-12-31' : '2027-01-31';
          await page.clock.install({ time: new Date(day + 'T23:59:00+09:00') });
        });
        define(yearEnd);
      });
    }
  }
}

export async function crossMidnight(page: Page) {
  await page.clock.fastForward(60_000);
}
