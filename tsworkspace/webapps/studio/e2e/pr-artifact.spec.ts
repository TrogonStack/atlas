import { execFile } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { promisify } from 'node:util';
import { expect, test } from '@playwright/test';

const id = (slug: string) => ({ namespace: 'shop', slug, version: '1' });

function board(proposed: boolean) {
  const event = (slug: string, title: string) => ({ id: id(slug), title, swimlane: { id: id('orders') } });
  const extra = proposed ? event('paid', 'Payment received') : event('pending', 'Payment pending');
  return [
    {
      eventModel: {
        id: id('checkout'),
        title: 'Checkout',
        members: [{ kind: 'ENTITY_KIND_STORYBOARD', id: id('purchase') }],
      },
    },
    { storyboard: { id: id('purchase'), title: 'Purchase', slices: [{ id: id('place') }] } },
    { swimlane: { id: id('orders'), title: 'Orders' } },
    { command: { id: id('submit'), title: 'Submit order' } },
    {
      event: {
        ...event('placed', proposed ? 'Order placed' : 'Order submitted'),
        schema: { fields: [{ name: proposed ? 'order_id' : 'id' }] },
      },
    },
    { event: extra },
    {
      commandSlice: {
        id: id('place'),
        title: 'Place order',
        command: { command: { id: id('submit') } },
        emittedEvents: [{ event: { id: id('placed') } }, { event: { id: extra.id } }],
      },
    },
  ];
}

test('review a proposed board and inspect removals in an offline sandbox', async ({ page }, testInfo) => {
  const dir = testInfo.outputPath('runtime');
  await promisify(execFile)('pnpm', ['run', 'build:review', '--outDir', dir]);
  const js = await readFile(`${dir}/review.js`, 'utf8');
  const css = await readFile(`${dir}/review.css`, 'utf8');
  expect(js).not.toMatch(/<\/script|<!--/i);
  expect(css).not.toMatch(/<\/style|<!--/i);
  const review = {
    version: 1,
    domain: 'shop/sales@1',
    model: 'shop/checkout@1',
    base: 'a'.repeat(40),
    head: 'b'.repeat(40),
    before: board(false),
    after: board(true),
    changes: [
      { key: 'event:shop/placed@1', status: 'changed' },
      { key: 'event:shop/paid@1', status: 'added' },
      { key: 'event:shop/pending@1', status: 'deleted' },
    ],
  };
  const problems: string[] = [];
  page.on('pageerror', (e) => problems.push(e.message));
  page.on('console', (m) => {
    if (m.type() === 'error') problems.push(m.text());
  });
  await page.route(/^https?:/, (route) => {
    problems.push(route.request().url());
    return route.abort();
  });
  await page.setContent('<iframe sandbox="allow-scripts" style="width:100%;height:700px"></iframe>');
  await page.locator('iframe').evaluate(
    (frame, html) => {
      (frame as HTMLIFrameElement).srcdoc = html;
    },
    `<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'">
    <style>${css}</style><div id="root"></div>
    <script id="atlas-review" type="application/json">${JSON.stringify(review)}</script><script>${js}</script>`,
  );
  const frame = page.frameLocator('iframe');
  const canvas = frame.getByRole('region', { name: 'Event Model board' });
  const changes = frame.getByRole('navigation', { name: 'Changes' });
  const inspector = frame.getByRole('region', { name: 'Selection details' });
  const revision = frame.getByRole('group', { name: 'Revision' });
  const details = frame.getByRole('button', { name: 'Review details' });
  await expect(details).toHaveAttribute('aria-expanded', 'false');
  await expect(inspector).toHaveCount(0);
  await expect(revision.getByRole('button', { name: 'Proposed' })).toHaveAttribute('aria-pressed', 'true');
  await expect(canvas.getByText('changed', { exact: true })).toBeVisible();
  await expect(canvas.getByText('added', { exact: true })).toBeVisible();
  await canvas.getByText('Submit order', { exact: true }).click();
  await expect(inspector.getByRole('heading', { name: 'Submit order' })).toBeVisible();
  await changes.getByRole('button', { name: 'Changed · Order placed' }).click();
  await expect(inspector).toContainText('Baseline title · Order submitted');
  await expect(inspector.locator('ins')).toHaveText('+ order_id');
  await expect(inspector.locator('del')).toHaveText('− id');
  await changes.getByRole('button', { name: 'Deleted · Payment pending' }).click();
  await expect(revision.getByRole('button', { name: 'Baseline' })).toHaveAttribute('aria-pressed', 'true');
  await expect(canvas.getByText('deleted', { exact: true })).toBeVisible();
  await expect(inspector.getByRole('heading', { name: 'Payment pending' })).toBeVisible();
  await page.setViewportSize({ width: 390, height: 800 });
  await changes.getByRole('button', { name: 'Added · Payment received' }).click();
  await expect(inspector.getByRole('heading', { name: 'Payment received' })).toBeInViewport();
  await expect(canvas.getByText('Payment pending')).toHaveCount(0);
  await expect(canvas.getByText('Payment received', { exact: true })).toBeInViewport();
  const selectedHeight = await canvas.evaluate((element) => element.clientHeight);
  await inspector.getByRole('button', { name: 'Clear selection' }).click();
  await expect(inspector).toHaveCount(0);
  await expect(changes).toBeInViewport();
  expect(await canvas.evaluate((element) => element.clientHeight)).toBeGreaterThan(selectedHeight);
  await details.click();
  await expect(frame.getByRole('definition')).toHaveText([review.domain, review.model, review.base, review.head]);
  await expect(frame.getByText(review.head, { exact: true })).toBeInViewport({ ratio: 1 });
  await details.click();
  await expect(frame.getByRole('definition')).toHaveCount(0);
  expect(problems).toEqual([]);
});
