import { encodeEnvelope } from '@connectrpc/connect/protocol';
import { trailerFlag, trailerSerialize } from '@connectrpc/connect/protocol-grpc-web';
import { expect, type Locator, type Page, type Route, test } from '@playwright/test';

const pages = [
  { name: 'Overview', path: '/', empty: 'No event models yet' },
  { name: 'Glossary', path: '/glossary', empty: 'No bounded contexts available' },
  { name: 'Decision logs', path: '/decisions', empty: 'No decision logs visible in the checked scope' },
  { name: 'Namespaces', path: '/namespaces', empty: 'No namespaces yet' },
];

async function expectVerticalLinks(nav: Locator, names: string[]) {
  const links = nav.getByRole('link');
  await expect(links).toHaveCount(names.length);
  let bottom = 0;
  for (const [index, name] of names.entries()) {
    const link = links.nth(index);
    await expect(link).toHaveAccessibleName(name);
    await expect(link).toBeInViewport({ ratio: 1 });
    const row = await link.boundingBox();
    if (!row) throw new Error(`Missing link bounds for ${name}`);
    expect(row.y).toBeGreaterThanOrEqual(bottom);
    bottom = row.y + row.height;
  }
}

function emptyRpc(route: Route) {
  return route.fulfill({
    contentType: 'application/grpc-web+proto',
    body: Buffer.concat([
      encodeEnvelope(0, new Uint8Array()),
      encodeEnvelope(trailerFlag, trailerSerialize(new Headers({ 'grpc-status': '0' }))),
    ]),
  });
}

test('Studio shows a status before startup and keeps navigation usable through slow reads', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  const startup = Promise.withResolvers<void>();
  const overview = Promise.withResolvers<void>();
  const glossary = Promise.withResolvers<void>();
  await page.route('**/src/main.tsx*', async (route) => {
    await startup.promise;
    await route.continue();
  });
  await page.route('/api/overview**', async (route) => {
    await overview.promise;
    await route.fulfill({ json: { entities: [] } });
  });
  await page.route('**/src/components/GlossaryPage.tsx*', async (route) => {
    await glossary.promise;
    await route.continue();
  });
  await page.goto('/?branch=review', { waitUntil: 'commit' });
  const status = page.getByRole('status');
  await expect(status).toHaveText('Loading Atlas Studio…');
  await expect(status).toHaveCSS('justify-content', 'center');
  await expect(status.locator('span').first()).toBeInViewport();
  expect(await status.evaluate((node) => node.getAnimations({ subtree: true }).length)).toBe(0);
  startup.resolve();

  const nav = page.getByRole('navigation', { name: 'Studio navigation' });
  await expect(status).toHaveText('Loading overview…');
  await expect(page.locator('[data-slot="empty-state"]')).toHaveCount(0);
  const position = await nav.boundingBox();
  overview.resolve();
  await expect(page.getByText('No event models yet')).toBeVisible();
  await expect(status).toHaveCount(0);

  await nav.getByRole('link', { name: 'Glossary' }).click();
  await expect(status).toHaveText('Opening Glossary…');
  await expect(nav.getByRole('link', { name: 'Glossary' })).toHaveAttribute('aria-current', 'page');
  expect(await nav.boundingBox()).toEqual(position);
  await nav.getByRole('link', { name: 'Namespaces' }).click();
  await expect(page.getByRole('heading', { name: 'Namespaces', level: 1 })).toBeVisible();
  glossary.resolve();
  await page.goBack();
  await expect(page).toHaveURL('/glossary?branch=review');
  await expect(page.getByRole('heading', { name: 'Glossary', level: 1 })).toBeVisible();
  await page.goForward();
  await expect(page).toHaveURL('/namespaces?branch=review');
  await expect(page.getByRole('heading', { name: 'Namespaces', level: 1 })).toBeVisible();
});

async function expectCenteredEmptyState(main: Locator, title: string) {
  const state = main.locator('[data-slot="empty-state"]');
  await expect(state.getByRole('heading', { name: title, level: 2, exact: true })).toBeVisible();
  await expect(state).toBeInViewport({ ratio: 1 });
  const area = await main.boundingBox();
  const box = await state.boundingBox();
  if (!area || !box) throw new Error(`Missing bounds for ${title}`);
  expect(box.width).toBeLessThanOrEqual(area.width);
  expect(box.height).toBeLessThanOrEqual(area.height);
  expect(Math.abs(box.x + box.width / 2 - (area.x + area.width / 2))).toBeLessThan(1);
  expect(Math.abs(box.y + box.height / 2 - (area.y + area.height / 2))).toBeLessThan(1);
  return { state, box, area };
}

test('empty Overview tabs center unframed instructions without controls or legends', async ({ page }) => {
  await page.route('/api/overview**', (route) => route.fulfill({ json: { entities: [] } }));
  await page.goto('/');
  const main = page.getByRole('main');
  const views = [
    { name: 'Models', title: 'No event models yet', manifest: 'EventModel' },
    { name: 'Domain chart', title: 'No domains mapped yet', manifest: 'Domain' },
    { name: 'Contexts', title: 'No bounded contexts yet', manifest: 'BoundedContext' },
  ];
  for (const viewport of [
    { width: 320, height: 568 },
    { width: 1440, height: 844 },
    { width: 2000, height: 1184 },
  ]) {
    await page.setViewportSize(viewport);
    const sidebar = viewport.width >= 1024 ? await page.getByRole('banner').evaluate((el) => el.offsetWidth) : 0;
    const available = viewport.width - sidebar;
    const widths = new Set<number>();
    for (const { name, title, manifest } of views) {
      await page.getByRole('tab', { name, exact: true }).click();
      const { state, box, area } = await expectCenteredEmptyState(main, title);
      widths.add(box.width);
      await expect(state).toHaveCSS('border-top-width', '0px');
      await expect(state).toHaveCSS('box-shadow', 'none');
      const instructions = state.locator('p').filter({ hasText: 'trogon-atlas apply' });
      await expect(instructions).toBeInViewport({ ratio: 1 });
      await expect(instructions).toHaveCSS('font-size', '14px');
      await expect(instructions).toHaveCSS('border-top-width', '0px');
      expect(await instructions.locator('code').allTextContents()).toEqual(
        expect.arrayContaining([manifest, 'trogon-atlas apply']),
      );
      expect(await instructions.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
      await expect(main.locator('.react-flow')).toHaveCount(0);
      await expect(main.locator('.react-flow__controls')).toHaveCount(0);
      await expect(main.getByText(/^(realizes: |published events into)/)).toHaveCount(0);
      await expect(main.getByText(/^event models\s*\(/i)).toHaveCount(0);
      const expectedWidth = name === 'Models' ? Math.min(1280, available) : available;
      expect(area.width).toBe(expectedWidth);
      expect(area.x).toBe(sidebar + (available - expectedWidth) / 2);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(viewport.width);
    }
    expect(widths.size).toBe(1);
  }
});

test('Overview boards toggle the right inspector and clear it when switching views', async ({ page }) => {
  const entities = [
    { boundedContext: { id: { namespace: 'shop', slug: 'orders', version: '1' }, title: 'Orders' } },
    { boundedContext: { id: { namespace: 'delivery', slug: 'shipping', version: '1' }, title: 'Shipping' } },
  ];
  await page.route('/api/overview**', (route) => route.fulfill({ json: { entities } }));
  await page.setViewportSize({ width: 1440, height: 844 });
  await page.goto('/?mode=contexts');
  const board = page.locator('.react-flow');
  const orders = board.getByRole('button', { name: 'Orders', exact: true });
  const close = page.getByRole('button', { name: 'Close inspector' });
  const inspector = page.locator('aside').filter({ has: close });
  const heading = inspector.getByRole('heading', { level: 2 });

  for (const nextView of ['Domain chart', 'Contexts']) {
    await orders.click();
    await expect(heading).toHaveText('Orders');
    const canvas = await board.boundingBox();
    const panel = await inspector.boundingBox();
    if (!canvas || !panel) throw new Error('Missing canvas or inspector bounds');
    expect(panel.x).toBe(canvas.x + canvas.width);
    expect(panel.x + panel.width).toBe(1440);

    await orders.click();
    await expect(close).toBeHidden();
    await expect(orders).toHaveAttribute('aria-pressed', 'false');
    await orders.press('Enter');
    await expect(heading).toHaveText('Orders');
    await expect(orders).toHaveAttribute('aria-pressed', 'true');
    await board.getByText('Shipping', { exact: true }).click();
    await expect(heading).toHaveText('Shipping');
    await page.keyboard.press('Escape');
    await expect(close).toBeHidden();

    await orders.press('Space');
    await expect(heading).toHaveText('Orders');
    await page.getByRole('tab', { name: nextView, exact: true }).click();
    await expect(close).toBeHidden();
  }
});

test('a context connection toggles subscription details and links to both endpoints', async ({ page }) => {
  const entities = [
    { boundedContext: { id: { namespace: 'shop', slug: 'orders', version: '1' }, title: 'Orders' } },
    { boundedContext: { id: { namespace: 'delivery', slug: 'shipping', version: '1' }, title: 'Shipping' } },
    {
      readModel: {
        id: { namespace: 'delivery', slug: 'dispatch', version: '1' },
        title: 'Ready for dispatch',
        sourceEvents: [{ id: { namespace: 'shop', slug: 'order.paid', version: '1' } }],
      },
    },
  ];
  await page.route('/api/overview**', (route) => route.fulfill({ json: { entities } }));
  await page.goto('/?mode=contexts');
  const board = page.locator('.react-flow');
  const connection = board.getByRole('button', { name: 'Orders publishes to Shipping' });
  await connection.click();
  const panel = page.locator('aside').filter({ has: page.getByRole('button', { name: 'Close inspector' }) });
  await expect(panel.getByText('order.paid')).toBeVisible();
  await expect(panel.getByText('Ready for dispatch')).toBeVisible();
  await connection.click();
  await expect(panel).toBeHidden();
  await expect(connection).toHaveAttribute('aria-pressed', 'false');
  await connection.press('Space');
  await expect(panel.getByText('order.paid')).toBeVisible();
  await panel.getByRole('button', { name: /Shipping/ }).click();
  await expect(panel.getByRole('heading', { name: 'Shipping' })).toBeVisible();
  await expect(board.getByRole('button', { name: 'Shipping', pressed: true })).toBeVisible();
  await board.locator('.react-flow__pane').click({ position: { x: 10, y: 10 } });
  await expect(panel).toBeHidden();
  await connection.press('Enter');
  await expect(panel.getByText('Ready for dispatch')).toBeVisible();
  const orders = board.getByRole('button', { name: 'Orders', exact: true });
  await expect(orders).toBeVisible();
  await orders.press('Enter');
  await expect(panel.getByRole('heading', { name: 'Orders' })).toBeVisible();
  await orders.press('Space');
  await expect(panel).toBeHidden();
});

test('both boards keep an unmapped context and its inspector usable on a phone', async ({ page }) => {
  const boundedContext = { id: { namespace: 'shop', slug: 'orders', version: '1' }, title: 'Orders' };
  await page.route('/api/overview**', (route) => route.fulfill({ json: { entities: [{ boundedContext }] } }));
  await page.goto('/?mode=chart');
  for (const tab of ['Domain chart', 'Contexts']) {
    await page.setViewportSize({ width: 1440, height: 844 });
    await page.getByRole('tab', { name: tab, exact: true }).click();
    const board = page.locator('.react-flow');
    const context = board.getByText('Orders', { exact: true });
    await expect(context).toBeVisible();
    // React Flow scales the label, which introduces subpixel rounding in IntersectionObserver.
    await expect(context).toBeInViewport({ ratio: 0.999 });
    await page.setViewportSize({ width: 390, height: 844 });
    await expect(context).toBeInViewport({ ratio: 0.999 });
    await expect(page.locator('[data-slot="empty-state"]')).toHaveCount(0);
    const zoom = board.locator('.react-flow__controls');
    const key = page.getByText(/^(realizes: |published events into)/);
    await expect(zoom).toBeInViewport({ ratio: 1 });
    await expect(key).toBeInViewport({ ratio: 1 });
    const controls = await zoom.boundingBox();
    const legend = await key.boundingBox();
    if (!controls || !legend) throw new Error(`Missing controls or legend for ${tab}`);
    expect(legend.x).toBeGreaterThan(controls.x + controls.width);

    await context.click();
    const close = page.getByRole('button', { name: 'Close inspector' });
    await expect(page.getByRole('heading', { level: 2, name: 'Orders', exact: true })).toBeInViewport({ ratio: 1 });
    await expect(close).toBeInViewport({ ratio: 1 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
    await close.click();
    await expect(close).toBeHidden();
    await expect(context).toBeInViewport({ ratio: 0.999 });
  }
});

test('Glossary context menus fit a narrow page and return keyboard focus to the field', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.route('**/ListGlossaryEntries', emptyRpc);
  await page.goto('/glossary?branch=review');
  const context = page.getByRole('combobox', { name: 'Bounded context' });
  const menu = page.getByRole('listbox');
  await context.press('Enter');
  await expect(menu).toBeInViewport({ ratio: 1 });
  await expect(menu.getByRole('option', { name: 'Choose a bounded context' })).toBeFocused();
  await page.keyboard.press('End');
  await expect(menu.getByRole('option', { name: 'shop' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(context).toHaveText('shop');
  await expect(page).toHaveURL('/glossary?branch=review&namespace=shop');
  await expect(page.getByText('No glossary entries')).toBeVisible();

  const candidates = page.getByRole('checkbox', { name: 'Include unreviewed candidates' });
  await candidates.press('Space');
  await expect(candidates).not.toBeChecked();
  await page.getByText('Include unreviewed candidates').click();
  await expect(candidates).toBeChecked();

  const compare = page.getByRole('combobox', { name: 'Compare with context' });
  await compare.click();
  await expect(menu).toBeInViewport({ ratio: 1 });
  await menu.getByRole('option', { name: 'legacy' }).click();
  await expect(compare).toHaveText('legacy');
  await compare.press('Enter');
  await expect(menu.getByRole('option', { name: 'legacy', selected: true })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await expect(compare).toBeFocused();
  await expect(context).toHaveText('shop');
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
});

test('offers a reload if the Feature Preview dialog cannot load after an update', async ({ page }) => {
  await page.route('**/src/components/FeaturePreviewDialog.tsx*', (route) => route.abort());
  await page.goto('/');
  await page.getByRole('button', { name: 'Studio menu' }).click();
  await page.getByRole('menuitem', { name: 'Feature Preview' }).click();
  await expect(page.getByRole('button', { name: 'Reload' })).toBeVisible();
});

async function openStudioPreview(page: Page) {
  const trigger = page.getByRole('button', { name: 'Studio menu' });
  await expect(trigger).toBeInViewport({ ratio: 1 });
  await expect(page.getByRole('button', { name: 'Feature Preview', exact: true })).toHaveCount(0);
  await trigger.click();
  const menu = page.getByRole('menu');
  await expect(menu).toBeInViewport({ ratio: 1 });
  await expect(menu.getByRole('menuitem', { name: 'Sign out' })).toHaveCount(0);
  await menu.getByRole('menuitem', { name: 'Feature Preview' }).click();
  const dialog = page.getByRole('dialog', { name: 'Feature Preview' });
  await expect(dialog).toBeVisible();
  await expect(menu).toBeHidden();
  return { trigger, dialog };
}

test('the mobile drawer fits the opt-in explorer and closes when the sidebar takes over', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 568 });
  await page.goto('/namespaces?branch=review');
  const open = page.getByRole('button', { name: 'Open navigation' });
  const drawer = page.getByRole('dialog', { name: 'Studio navigation' });
  const nav = page.getByRole('navigation', { name: 'Studio navigation' });
  await expect(open).toBeInViewport({ ratio: 1 });
  await expect(nav).toBeHidden();
  const { trigger, dialog } = await openStudioPreview(page);
  await dialog.getByRole('tab', { name: 'Vocabulary explorer' }).click();
  await dialog.getByRole('switch', { name: 'Enable Vocabulary explorer' }).click();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(trigger).toBeFocused();

  const names = ['Overview', 'Glossary', 'Vocabulary explorer', 'Decision logs', 'Namespaces'];
  await open.press('Enter');
  await expect(drawer).toBeInViewport({ ratio: 1 });
  await expect(drawer.getByRole('button', { name: 'Close navigation' })).toBeInViewport({ ratio: 1 });
  await expectVerticalLinks(nav, names);
  await expect(nav.getByRole('link', { name: 'Vocabulary explorer' })).toHaveAttribute(
    'href',
    '/vocabularies?branch=review',
  );
  await expect(nav.getByRole('link', { name: 'Namespaces' })).toHaveAttribute('aria-current', 'page');
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
  await page.keyboard.press('Escape');
  await expect(drawer).toBeHidden();
  await expect(open).toBeFocused();

  await page.setViewportSize({ width: 1023, height: 844 });
  await open.click();
  await expect(drawer).toBeVisible();
  await page.setViewportSize({ width: 1024, height: 844 });
  await expect(drawer).toBeHidden();
  await expect(open).toBeHidden();
  await expectVerticalLinks(nav, names);
  await page.setViewportSize({ width: 320, height: 568 });
  await expect(open).toBeVisible();
  await expect(drawer).toBeHidden();
  await expect(nav).toBeHidden();
});

test('collapsing the desktop sidebar gives the page more room and keeps every destination accessible', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1024, height: 844 });
  await page.goto('/namespaces?branch=review');
  const nav = page.getByRole('navigation', { name: 'Studio navigation' });
  const main = page.getByRole('main');
  const width = () => main.evaluate((el) => el.clientWidth);
  const collapse = page.getByRole('button', { name: 'Collapse sidebar' });
  const expand = page.getByRole('button', { name: 'Expand sidebar' });
  await expect(page.getByRole('heading', { name: 'Namespaces', level: 1 })).toBeVisible();
  const original = await width();
  await collapse.click();
  await expect(expand).toBeVisible();
  await expect.poll(width).toBeGreaterThan(original);
  await expectVerticalLinks(
    nav,
    pages.map(({ name }) => name),
  );
  await expect(nav.getByRole('link', { name: 'Namespaces' })).toHaveAttribute('aria-current', 'page');
  const { trigger, dialog } = await openStudioPreview(page);
  await expect(dialog.getByRole('button', { name: 'Close Feature Preview' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(trigger).toBeFocused();
  await trigger.press('Enter');
  await expect(page.getByRole('menuitem', { name: 'Feature Preview' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toBeHidden();
  await expect(trigger).toBeFocused();
  const glossary = nav.getByRole('link', { name: 'Glossary' });
  await expand.press('Tab');
  await page.keyboard.press('Tab');
  await expect(glossary).toBeFocused();
  await expect(page.getByRole('tooltip', { name: 'Glossary' })).toBeVisible();
  await expect(page.getByRole('tooltip', { name: 'Overview' })).toBeHidden();
  await glossary.click();
  await expect(page).toHaveURL('/glossary?branch=review');
  await expect(nav.getByRole('link', { name: 'Glossary' })).toHaveAttribute('aria-current', 'page');
  await expand.click();
  await expect(collapse).toBeVisible();
  await expect.poll(width).toBe(original);
});

for (const reducedMotion of ['no-preference', 'reduce'] as const) {
  test(`the sidebar ${reducedMotion === 'reduce' ? 'jumps' : 'slides'} to its new width with ${reducedMotion}`, async ({
    page,
  }) => {
    await page.emulateMedia({ reducedMotion });
    await page.setViewportSize({ width: 1440, height: 844 });
    await page.goto('/namespaces');
    const banner = page.getByRole('banner');
    const label = page.getByRole('link', { name: 'Glossary' }).getByText('Glossary');
    for (const toggle of ['Collapse sidebar', 'Expand sidebar']) {
      const moving = await page.getByRole('button', { name: toggle }).evaluate(async (button: HTMLButtonElement) => {
        button.click();
        await new Promise(requestAnimationFrame);
        const running = (element: Element | null | undefined) => element?.getAnimations().length ?? 0;
        const glossary = [...document.querySelectorAll('nav a')].find((link) => link.textContent === 'Glossary');
        return { edge: running(button.closest('header')), label: running(glossary?.querySelector('span')) };
      });
      expect(moving.edge > 0).toBe(reducedMotion === 'no-preference');
      expect(moving.label > 0).toBe(reducedMotion === 'no-preference');
      const collapsed = toggle === 'Collapse sidebar';
      await expect(banner).toHaveCSS('width', collapsed ? '64px' : '240px');
      await expect(label).toHaveCSS('opacity', collapsed ? '0' : '1');
    }
  });
}

test('Overview search sits in the middle and never meets the view tabs', async ({ page }) => {
  await page.goto('/');
  const search = page.getByRole('textbox', { name: 'Search models and entities' });
  const tabs = page.getByRole('tablist', { name: 'Overview view' });
  for (const width of [1024, 1200, 1300, 2000]) {
    await page.setViewportSize({ width, height: 844 });
    const column = await page.getByRole('main').boundingBox();
    const field = await search.boundingBox();
    const views = await tabs.boundingBox();
    if (!column || !field || !views) throw new Error(`Missing header bounds at ${width}px`);
    expect(field.x + field.width).toBeLessThan(views.x);
    if (width >= 1200) {
      expect(Math.abs(field.x + field.width / 2 - (column.x + column.width / 2))).toBeLessThanOrEqual(1);
    }
  }
});

for (const width of [320, 390, 1440]) {
  test(`Studio navigation stays in place and empty states center in the available space at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 844 });
    await page.route('/api/overview**', (route) => route.fulfill({ json: { entities: [] } }));
    await page.route('**/ListNamespaces', emptyRpc);
    await page.goto('/?branch=review');
    const mobile = width < 1024;
    const banner = page.getByRole('banner');
    const open = banner.getByRole('button', { name: 'Open navigation' });
    const drawer = page.getByRole('dialog', { name: 'Studio navigation' });
    const nav = page.getByRole('navigation', { name: 'Studio navigation' });
    await expect(banner).toBeVisible();
    const initialPosition = await banner.boundingBox();
    for (const [index, { name, path, empty }] of pages.entries()) {
      await expect(page).toHaveURL(`${path}?branch=review`);
      await expect(drawer).toBeHidden();
      await expect(page.getByRole('heading', { level: 1, name, exact: true })).toBeVisible();
      expect(await banner.boundingBox()).toEqual(initialPosition);
      await expectCenteredEmptyState(page.getByRole('main'), empty);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width);
      if (mobile) {
        await expect(nav).toBeHidden();
        await open.click();
        await expect(drawer).toBeVisible();
      }
      await expectVerticalLinks(
        nav,
        pages.map((section) => section.name),
      );
      await expect(nav.getByRole('link', { name, exact: true })).toHaveAttribute('aria-current', 'page');
      await expect(nav.getByRole('link', { name: 'Overview' })).toHaveAttribute('href', '/?branch=review');
      const next = pages[index + 1];
      if (next) await nav.getByRole('link', { name: next.name, exact: true }).click();
      else if (mobile) {
        await drawer.getByRole('button', { name: 'Close navigation' }).click();
        await expect(drawer).toBeHidden();
      }
    }
  });
}
