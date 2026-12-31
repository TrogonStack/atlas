import { expect, test } from '@playwright/test';

// Fixture: one EventModel entity in the overview response.
const OVERVIEW_FIXTURE = {
  entities: [
    {
      eventModel: {
        id: { namespace: 'shop', slug: 'order-service', version: '1' },
        title: 'Order Service',
        doc: 'Core order lifecycle model.',
      },
    },
  ],
};

// Fixture: model entities for the EventModel page (empty members for simplicity).
const EVENT_MODEL_FIXTURE = {
  entities: [
    {
      eventModel: {
        id: { namespace: 'shop', slug: 'order-service', version: '1' },
        title: 'Order Service',
        doc: 'Core order lifecycle model.',
      },
    },
  ],
};

const INFO_FIXTURE = {
  schemaVersion: 'trogonatlas.api.v1alpha1',
  serverVersion: 'test',
  contractRevision: 35,
  minClientContractRevision: 35,
};
const MODEL_FIXTURE = { entities: [] };

test.describe('Overview to board flow', () => {
  test.beforeEach(async ({ page }) => {
    // Override the board views. Generated RPCs use the fixture Atlas server.
    await page.route('/api/info', (route) =>
      route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(INFO_FIXTURE) }),
    );
    await page.route('/api/overview', (route) =>
      route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(OVERVIEW_FIXTURE) }),
    );
    await page.route('/api/model**', (route) =>
      route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(MODEL_FIXTURE) }),
    );
    await page.route('/api/event-model/**', (route) =>
      route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(EVENT_MODEL_FIXTURE) }),
    );
    // Abort realtime / NATS requests (not needed for this flow).
    await page.route('/api/changes**', (route) => route.abort());
  });

  test('Overview renders the model list and navigating to a model shows the board', async ({ page }) => {
    // Step 1: load the Overview landing page.
    await page.goto('/');

    // The "Overview" heading must appear (the landing page title).
    await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible();

    // The event model card should render with its title.
    await expect(page.getByText('Order Service')).toBeVisible();

    // The namespace registry is store-wide, so the overview is where it is linked from.
    const registryLink = page.getByRole('link', { name: 'Namespaces' });
    await expect(registryLink).toHaveAttribute('href', '/namespaces');

    // Step 2: click the event model card to navigate to the board.
    await page.getByRole('link', { name: /order service/i }).click();

    // The TopBar heading confirms we are on the EventModel page.
    await expect(page.getByRole('heading', { name: 'Atlas', level: 1 })).toBeVisible();

    // The scoped title in the TopBar shows the model name.
    await expect(page.getByText('Order Service', { exact: true }).first()).toBeVisible();

    // A single model's top bar does not carry store-wide navigation.
    await expect(registryLink).toHaveCount(0);
  });

  test('Board and Sequence stay light when the system prefers dark mode', async ({ page }) => {
    await page.emulateMedia({ colorScheme: 'dark' });
    await page.goto('/em/shop/order-service');

    const canvas = page.locator('.react-flow__background');
    await expect(canvas).toHaveCSS('background-color', 'oklch(1 0 0)');
    await expect(page.locator('.react-flow__minimap')).toHaveCSS('background-color', 'rgb(255, 255, 255)');

    await page.getByRole('tab', { name: 'Sequence' }).click();
    await expect(page.getByText('Nothing to sequence yet')).toBeVisible();
    await expect(canvas).toHaveCSS('background-color', 'oklch(1 0 0)');
    const zoomButton = page.locator('.react-flow__controls-button').first();
    await expect(zoomButton).toHaveCSS('color-scheme', 'light');
    await expect(zoomButton).toHaveCSS('background-color', 'rgb(254, 254, 254)');
  });

  test('the scenario menu fits a narrow board and supports keyboard selection', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.emulateMedia({ colorScheme: 'dark' });
    const commandSlice = {
      id: { namespace: 'shop', slug: 'capture', version: '1' },
      title: 'Capture payment',
      scenarios: [{ id: 'declined', title: 'Payment declined due to insufficient funds' }],
    };
    await page.route('/api/event-model/**', (route) =>
      route.fulfill({ json: { entities: [...EVENT_MODEL_FIXTURE.entities, { commandSlice }] } }),
    );
    await page.goto('/em/shop/order-service');

    const trigger = page.getByRole('combobox', { name: 'Scenario overlay' });
    const menu = page.getByRole('listbox');
    await trigger.press('Enter');
    await expect(menu).toBeInViewport({ ratio: 1 });
    await expect(menu).toHaveCSS('background-color', 'oklch(1 0 0)');
    await page.keyboard.press('End');
    await page.keyboard.press('Enter');
    await expect(trigger).toContainText('Payment declined');

    await trigger.press('Enter');
    await expect(menu.getByRole('option', { name: /Payment declined/, selected: true })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(menu).toBeHidden();
    await expect(trigger).toBeFocused();
  });

  test('phone model controls keep the branch menu onscreen and preserve the view on desktop', async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 568 });
    await page.goto('/em/shop/order-service');
    const branch = page.getByRole('button', { name: 'Branch: baseline' });
    await expect(branch).toBeInViewport({ ratio: 1 });
    const title = page.getByRole('banner').getByText('Order Service', { exact: true });
    await expect(title).toBeVisible();
    await expect(page.locator('.react-flow__minimap')).toBeHidden();
    await expect(page.getByRole('combobox', { name: 'Scenario overlay' })).toHaveCount(0);
    expect(await title.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
    await branch.click();
    await expect(page.getByRole('button', { name: /^baseline/i })).toBeInViewport({ ratio: 1 });
    await page.keyboard.press('Escape');
    await expect(branch).toBeFocused();
    await expect(branch).toHaveAttribute('aria-expanded', 'false');

    const switcher = page.getByRole('combobox', { name: 'Model view' });
    await switcher.press('Enter');
    await page.getByRole('option', { name: 'Sequence' }).click();
    await expect(page.getByText('Nothing to sequence yet')).toBeVisible();
    await expect(switcher).toHaveText('Sequence');
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
    await switcher.click();
    await expect(page.getByRole('listbox', { name: 'Model view' })).toBeVisible();
    await page.setViewportSize({ width: 1440, height: 900 });
    await expect(page.getByRole('listbox', { name: 'Model view' })).toBeHidden();
    await expect(switcher).toBeHidden();
    await expect(page.getByRole('tab', { name: 'Sequence', selected: true })).toBeVisible();
  });

  test('a wrapped Slice toolbar keeps the board clear and preserves storyboard groups', async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 568 });
    const id = (slug: string) => ({ namespace: 'shop', slug, version: '1' });
    const entities = [
      ...EVENT_MODEL_FIXTURE.entities,
      ...['create', 'cancel'].map((slug) => ({ commandSlice: { id: id(slug), title: `${slug} customer order` } })),
      { storyboard: { id: id('checkout'), title: 'Checkout', slices: [{ id: id('create') }] } },
    ];
    await page.route('/api/event-model/**', (route) => route.fulfill({ json: { entities } }));
    await page.goto('/em/shop/order-service?view=slice');
    const picker = page.getByRole('combobox', { name: 'Slice', exact: true });
    await expect(picker).toBeInViewport({ ratio: 1 });
    const toolbar = await page.getByTestId('board-toolbar').boundingBox();
    const canvas = await page.getByTestId('slice-canvas').boundingBox();
    if (!toolbar || !canvas) throw new Error('Missing Slice view bounds');
    expect(canvas.y).toBeGreaterThanOrEqual(toolbar.y + toolbar.height);
    await picker.click();
    const menu = page.getByRole('listbox', { name: 'Slice' });
    await expect(menu).toBeInViewport({ ratio: 1 });
    await expect(menu.getByRole('group', { name: 'Checkout' })).toContainText('create customer order');
    await menu.getByRole('group', { name: 'In no storyboard' }).getByRole('option').click();
    await expect(picker).toContainText('cancel customer order');
    await expect.poll(() => new URL(page.url()).searchParams.get('slice')).toBe('shop/cancel');
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
  });

  test('the overview shows one view at a time, landing on the model list', async ({ page }) => {
    await page.goto('/');
    const model = page.getByRole('link', { name: /order service/i });
    const board = page.locator('.react-flow');

    await expect(model).toBeVisible();
    await expect(page.getByText(/^event models\s*\(/i)).toHaveCount(0);
    await expect(page.getByRole('tab', { name: 'Models', selected: true })).toBeVisible();
    await expect(board).toHaveCount(0);

    await page.getByRole('tab', { name: 'Domain chart' }).click();
    await expect(page).toHaveURL(/\?mode=chart$/);
    await expect(page.getByRole('heading', { name: 'No domains mapped yet', level: 2 })).toBeVisible();
    await expect(board).toHaveCount(0);
    await expect(model).toHaveCount(0);

    await page.getByRole('tab', { name: 'Contexts' }).click();
    await expect(page).toHaveURL(/\?mode=contexts$/);
    await expect(page.getByRole('heading', { name: 'No bounded contexts yet', level: 2 })).toBeVisible();
    await expect(board).toHaveCount(0);
    await expect(model).toHaveCount(0);

    await page.getByRole('tab', { name: 'Models' }).click();
    await expect(page).toHaveURL(/\/$/);
    await expect(model).toBeVisible();
    await expect(board).toHaveCount(0);
  });

  test('populated Overview boards fill the space beside the sidebar and below search', async ({ page }) => {
    const viewport = { width: 2000, height: 1184 };
    await page.setViewportSize(viewport);
    const boundedContext = { id: { namespace: 'shop', slug: 'orders', version: '1' }, title: 'Orders' };
    await page.route('/api/overview', (route) =>
      route.fulfill({ json: { entities: [...OVERVIEW_FIXTURE.entities, { boundedContext }] } }),
    );
    await page.goto('/?mode=chart');
    const search = page.getByRole('textbox', { name: 'Search models and entities' });
    const main = page.getByRole('main');
    const board = main.locator('.react-flow');
    const node = board.getByText('Orders', { exact: true });
    for (const [tab, legendText] of [
      ['Domain chart', /^realizes: /],
      ['Contexts', /^published events into subscription views$/],
    ] as const) {
      await page.getByRole('tab', { name: tab, exact: true }).click();
      await expect(node).toBeVisible();
      await expect(node).toBeInViewport({ ratio: 1 });
      await expect(board).toBeInViewport({ ratio: 1 });
      await expect(board.locator('.react-flow__controls')).toBeInViewport({ ratio: 1 });
      const legend = main.getByText(legendText);
      await expect(legend).toBeInViewport({ ratio: 1 });

      const sidebar = await page.getByRole('banner').boundingBox();
      const field = await search.boundingBox();
      const canvas = await board.boundingBox();
      const label = await node.boundingBox();
      const key = await legend.boundingBox();
      if (!sidebar || !field || !canvas || !label || !key) throw new Error(`Missing layout bounds for ${tab}`);
      expect(canvas).toEqual(await main.boundingBox());
      expect(canvas.x).toBe(sidebar.x + sidebar.width);
      expect(canvas.x + canvas.width).toBe(viewport.width);
      expect(canvas.y).toBeGreaterThan(field.y + field.height);
      expect(canvas.y + canvas.height).toBe(viewport.height);
      expect(canvas.height).toBeGreaterThan(viewport.height / 2);
      expect(key.y).toBeGreaterThan(label.y + label.height);
    }
  });
});
