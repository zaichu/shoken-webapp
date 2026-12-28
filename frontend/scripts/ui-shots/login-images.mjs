import { writeFileSync } from 'node:fs';
import { chromium } from '@playwright/test';
import { prepareContext, THEMES } from './screens.mjs';

const browser = await chromium.launch();
try {
  for (const [device, width, height] of [['desktop', 1280, 796], ['mobile', 390, 700]]) {
    for (const theme of THEMES) {
      const context = await browser.newContext({
        viewport: { width, height: 844 },
        deviceScaleFactor: 2,
        colorScheme: theme,
        locale: 'ja-JP',
      });
      const unexpected = await prepareContext(context, { anonymous: false });
      const page = await context.newPage();
      await page.clock.setFixedTime(new Date('2026-12-28T03:00:00Z'));
      await page.goto(`http://127.0.0.1:${process.argv[2]}/`);
      await page.getByTestId('home-dividend-card').getByRole('slider').waitFor();
      await page.locator('.home-progress-fill').waitFor();
      await page.locator('main').evaluate((main) => { main.style.scrollbarGutter = 'auto'; });
      await page.evaluate(() => document.fonts.ready);
      if (unexpected.length) throw new Error(unexpected.join('\n'));
      const session = await context.newCDPSession(page);
      const { data } = await session.send('Page.captureScreenshot', {
        format: 'webp',
        quality: 80,
        clip: { x: 0, y: 0, width, height, scale: 2 },
      });
      const file = `public/images/login/home-${device}${theme === 'dark' ? '-dark' : ''}.webp`;
      writeFileSync(file, Buffer.from(data, 'base64'));
      console.log(file);
      await context.close();
    }
  }
} finally {
  await browser.close();
}
