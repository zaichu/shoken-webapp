import type { Page } from '@playwright/test';
import { expect, json, mockSession, paginated, test } from '../support/test';

async function mockAnonymous(page: Page) {
  await page.route(/\/api\/v1\/session$/, (route) => route.fulfill(json({}, 401)));
}

test('未ログインのホームにログイン操作が1つ表示される', async ({ page }) => {
  await mockAnonymous(page);

  await page.goto('/');

  await expect(page.getByRole('heading', { name: '資産と損益を、ひと目で。' })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'ホーム', exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'ログイン', exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Googleでログイン' })).toHaveCount(1);
});

for (const [width, variant, theme, colorScheme] of [
  [1280, 'desktop', 'system', 'dark'],
  [390, 'mobile', 'system', 'dark'],
  [1280, 'desktop', 'dark', 'light'],
  [390, 'mobile', 'dark', 'light'],
  [1280, 'desktop', 'light', 'dark'],
  [390, 'mobile', 'light', 'dark'],
] as const) {
  test(`紹介画像がアプリのテーマに従う (${variant}, ${theme}, OS ${colorScheme})`, async ({ page }) => {
    await page.setViewportSize({ width, height: width === 1280 ? 800 : 844 });
    await page.emulateMedia({ colorScheme });
    await page.addInitScript((theme) => localStorage.setItem('setting_theme', theme), theme);
    await mockAnonymous(page);
    await page.goto('/');

    const image = page.locator('picture img');
    const resolvedTheme = theme === 'system' ? colorScheme : theme;
    const suffix = resolvedTheme === 'dark' ? '-dark' : '';
    await expect(page.locator('html')).toHaveAttribute('data-theme', resolvedTheme);
    await expect.poll(() => image.evaluate((element: HTMLImageElement) =>
      element.naturalWidth > 0 ? new URL(element.currentSrc).pathname : '',
    )).toBe(`/images/login/home-${variant}${suffix}.webp`);
  });
}

for (const path of ['/', '/login']) {
  test(`${path} で低い画面でもログインと規約リンクにスクロールなしで届く`, async ({ page }) => {
    await mockAnonymous(page);
    await page.goto(path);
    const button = page.getByRole('button', { name: 'Googleでログイン' });
    const links = page.locator('footer a');
    await expect(links).toHaveCount(3);
    for (const width of [320, 390, 411, 768, 1024, 1280, 1920]) {
      await page.setViewportSize({ width, height: 640 });
      await expect(button).toBeInViewport({ ratio: 1 });
      for (const link of await links.all()) {
        await expect(link).toBeInViewport({ ratio: 1 });
      }
    }
  });
}

test('ホームのGoogleログイン操作でOAuth認証を開始する', async ({ page }) => {
  await mockAnonymous(page);
  await page.route(/\/api\/v1\/oauth\/google\/authorize$/, (route) =>
    route.fulfill({ status: 200, contentType: 'text/plain', body: '' }),
  );

  await page.goto('/');

  const authorization = page.waitForRequest(/\/api\/v1\/oauth\/google\/authorize$/);
  await page.getByRole('button', { name: 'Googleでログイン' }).click();
  await expect(await authorization).toBeTruthy();
});

test('ログイン済みのホームでは従来のダッシュボードを表示する', async ({ page }) => {
  await page.route(/\/api\/v1\//, (route) => route.fulfill(json(paginated([]))));
  await mockSession(page);

  await page.goto('/');

  await expect(page.getByTestId('home-overview')).toBeVisible();
  await expect(page.getByRole('heading', { name: '資産と損益を、ひと目で。' })).toHaveCount(0);
});

test('/loginで共通のログイン案内が表示され、Google認証へ進める', async ({ page }) => {
  await mockAnonymous(page);
  await page.route(/\/api\/v1\/oauth\/google\/authorize$/, (route) =>
    route.fulfill({ status: 200, contentType: 'text/plain', body: '' }),
  );

  await page.goto('/login');

  const login = page.getByTestId('login-prompt');
  await expect(login).toBeVisible();
  await expect(login.getByRole('button', { name: 'Googleでログイン' })).toBeVisible();
  const authorization = page.waitForRequest(/\/api\/v1\/oauth\/google\/authorize$/);
  await login.getByRole('button', { name: 'Googleでログイン' }).click();
  await expect(await authorization).toBeTruthy();
});

test('保護ページからログインへ進むと共通のログイン案内が表示される', async ({ page }) => {
  await mockAnonymous(page);

  await page.goto('/assetbalance');

  await expect(page).toHaveURL(/\/login$/);
  await expect(page.getByTestId('login-prompt')).toBeVisible();
});
