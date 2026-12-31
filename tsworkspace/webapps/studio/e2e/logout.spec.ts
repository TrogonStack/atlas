import { expect, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  // Vite serves the development shell. Reproduce the meta tag and policy Axum adds for OIDC.
  await page.route('/', async (route) => {
    const response = await route.fetch();
    const body = (await response.text()).replace('</head>', '<meta name="atlas-auth-mode" content="oidc"></head>');
    await route.fulfill({ response, body, headers: { ...response.headers(), 'referrer-policy': 'no-referrer' } });
  });
  await page.route('/auth/session', (route) =>
    route.fulfill({ json: { name: 'Ada Viewer', username: 'ada', email: null, avatar_url: null } }),
  );
});

test('signed-in users open Feature Preview from Account and return to it with Escape', async ({ page }) => {
  await page.goto('/');
  const account = page.getByRole('button', { name: 'Account: Ada Viewer' });
  await expect(account).toBeVisible();
  await expect(page.getByRole('button', { name: 'Studio menu' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Feature Preview', exact: true })).toHaveCount(0);
  await account.press('Enter');
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem', { name: 'Sign out' })).toBeVisible();
  await menu.getByRole('menuitem', { name: 'Feature Preview' }).press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Feature Preview' });
  await expect(dialog.getByRole('button', { name: 'Close Feature Preview' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(menu).toBeHidden();
  await expect(account).toBeFocused();
});

test('OIDC sign out sends the Studio origin under the shipped no-referrer policy', async ({ page }) => {
  await page.route('/auth/logout', async (route) => {
    const request = route.request();
    const origin = await request.headerValue('origin');
    const accepted = request.method() === 'POST' && origin === new URL(request.url()).origin;
    await route.fulfill({ status: accepted ? 204 : 403 });
  });

  await page.goto('/');
  const logout = page.waitForRequest('/auth/logout');
  await page.getByRole('button', { name: 'Account: Ada Viewer' }).click();
  await page.getByRole('menuitem', { name: 'Sign out' }).click();
  const request = await logout;
  expect(request.method()).toBe('POST');
  expect(await request.headerValue('referer')).toBeNull();
  expect(await request.headerValue('origin')).toBe(new URL(page.url()).origin);
  await expect(page.getByRole('heading', { name: 'Signed out of Studio' })).toBeVisible();
});
