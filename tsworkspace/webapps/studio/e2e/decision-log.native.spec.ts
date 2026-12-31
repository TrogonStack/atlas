import { buildStudio } from './fixtures/build-studio.mjs';
import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdir, mkdtemp, realpath, writeFile } from 'node:fs/promises';
import { createServer as netServer } from 'node:net';
import path from 'node:path';
import { expect, test } from '@playwright/test';
import { createServer } from 'vite';

const NAMESPACE = 'adr';
const LOG = 'platform';
const OPTION_ID = '0198c0de-0000-7000-8000-000000000001';
const DECISION_API_VERSION = 'decision.atlas.trogonstack.com/v1alpha1';
const EVENTMODEL_API_VERSION = 'eventmodel.atlas.trogonstack.com/v1alpha1';
const SOURCE_TEXT = [
  '# Source heading',
  '',
  'Plain paragraph with <script>window.__sourcePwned = 1</script> inline.',
  '',
  '- first source item',
  '- second source item',
  '',
].join('\n');

async function freePort() {
  const server = netServer();
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Missing loopback address');
  await new Promise<void>((resolve, reject) => server.close((error) => (error ? reject(error) : resolve())));
  return address.port;
}

async function stopChild(child: ChildProcess) {
  if (child.exitCode !== null || child.signalCode !== null || child.pid === undefined) return;
  const exited = new Promise<void>((resolve) => child.once('exit', () => resolve()));
  for (const signal of ['SIGINT', 'SIGTERM', 'SIGKILL'] as const) {
    if (child.exitCode !== null || child.signalCode !== null) return;
    try {
      process.kill(-child.pid, signal);
    } catch {
      return;
    }
    await Promise.race([exited, new Promise<void>((resolve) => setTimeout(resolve, 3000).unref())]);
  }
  if (child.exitCode === null && child.signalCode === null) throw new Error('Owned test child did not exit');
}

const ref = (slug: string) => ({ id: { namespace: NAMESPACE, slug, version: '1' } });

function record(slug: string, recordId: string, status: string, extra: Record<string, unknown>, annotation = {}) {
  return {
    apiVersion: DECISION_API_VERSION,
    kind: 'Decision',
    metadata: { namespace: NAMESPACE, name: slug },
    spec: {
      title: { value: `Choice ${recordId}` },
      subjects: [{ subject: { entity: { kind: 'event', id: 'receipt' } } }],
      status,
      context: { value: `Context for ${recordId} with **bold context** and a list:\n\n- alpha\n- beta` },
      rationale: { value: `Rationale for ${recordId}` },
      options: [{ optionId: { value: OPTION_ID }, title: { value: 'Only' }, description: { value: 'The option' } }],
      consequences: [{ kind: 'KIND_RISK', text: { value: `Consequence for ${recordId}` } }],
      metadata: [
        {
          '@type': 'type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation',
          log: { value: LOG },
          recordId: { value: recordId },
          ...annotation,
        },
      ],
      ...extra,
    },
  };
}

function manifests() {
  const digest = createHash('sha256').update(SOURCE_TEXT).digest('hex');
  return [
    {
      apiVersion: EVENTMODEL_API_VERSION,
      kind: 'Event',
      metadata: { namespace: NAMESPACE, name: 'receipt' },
      spec: { title: 'Receipt' },
    },
    {
      apiVersion: DECISION_API_VERSION,
      kind: 'Document',
      metadata: { namespace: NAMESPACE, name: 'source-0007' },
      spec: {
        title: { value: 'Source 0007' },
        subjects: [{ subject: { entity: { kind: 'event', id: 'receipt' } } }],
        retained: { mediaType: { value: 'text/markdown' }, content: SOURCE_TEXT, digest: { sha256: digest } },
      },
    },
    {
      apiVersion: DECISION_API_VERSION,
      kind: 'Document',
      metadata: { namespace: NAMESPACE, name: 'support-0007' },
      spec: {
        title: { value: 'Support 0007' },
        subjects: [{ subject: { entity: { kind: 'event', id: 'receipt' } } }],
        retained: {
          mediaType: { value: 'text/markdown' },
          content: 'support',
          digest: { sha256: createHash('sha256').update('support').digest('hex') },
        },
      },
    },
    record(
      'platform-0007',
      '0007',
      'DECISION_STATUS_ACCEPTED',
      {
        selectedOption: { value: OPTION_ID },
        documents: [{ document: { document: ref('source-0007') } }, { document: { document: ref('support-0007') } }],
      },
      { source: { document: ref('source-0007'), digest: { value: digest } } },
    ),
    record('platform-0008', '0008', 'DECISION_STATUS_PROPOSED', {}),
    {
      apiVersion: EVENTMODEL_API_VERSION,
      kind: 'EventModel',
      metadata: { namespace: NAMESPACE, name: 'platform' },
      spec: {
        title: 'Platform',
        members: [
          { kind: 'event', id: 'receipt' },
          { kind: 'decision', id: 'platform-0007' },
          { kind: 'decision', id: 'platform-0008' },
          { kind: 'document', id: 'source-0007' },
          { kind: 'document', id: 'support-0007' },
        ],
      },
    },
  ];
}

test('decision log browsing renders Markdown and the retained source in both modes against a real server', async ({
  page,
  request,
}) => {
  const root = execFileSync('git', ['rev-parse', '--show-toplevel'], { encoding: 'utf8' }).trim();
  const directory = process.env.ATLAS_NATIVE_EVIDENCE_DIR;
  if (!directory) throw new Error('Native evidence directory is required');
  const evidence = path.resolve(directory);
  await mkdir(evidence, { recursive: true });
  if (!(await realpath(evidence)).startsWith(`${await realpath(root)}/.trogonai/`))
    throw new Error('Native evidence must remain under .trogonai');
  const scratch = await mkdtemp(path.join(evidence, 'decision-log-'));
  const studio = buildStudio();
  const children: ChildProcess[] = [];
  const logs: string[] = [];
  const errors: string[] = [];
  let vite: Awaited<ReturnType<typeof createServer>> | undefined;
  const child = (command: string, args: string[], env: NodeJS.ProcessEnv) => {
    const running = spawn(command, args, { cwd: root, env, detached: true, stdio: ['ignore', 'pipe', 'pipe'] });
    children.push(running);
    running.stdout?.on('data', (value) => logs.push(String(value)));
    running.stderr?.on('data', (value) => logs.push(String(value)));
    return running;
  };
  const cargo = (args: string[]) => [
    'exec',
    '--',
    'cargo',
    'run',
    '-q',
    '--manifest-path',
    'rsworkspace/Cargo.toml',
    ...args,
  ];
  page.setDefaultTimeout(15_000);
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(message.text());
  });
  try {
    const natsPort = await freePort();
    const grpcPort = await freePort();
    const store = path.join(scratch, 'jetstream');
    await mkdir(store, { recursive: true });
    const natsConfig = path.join(scratch, 'nats.conf');
    await writeFile(
      natsConfig,
      `listen: 127.0.0.1:${natsPort}\nmax_payload: 8388608\njetstream { store_dir: "${store}" }\n`,
    );
    child('nats-server', ['-c', natsConfig], process.env);
    const server = child('mise', cargo(['-p', 'trogon-atlas-server', '--bin', 'trogon-atlas-server']), {
      ...process.env,
      TROGON_ATLAS_INSECURE_ALLOW_ANONYMOUS: 'true',
      TROGON_ATLAS_LISTEN: `127.0.0.1:${grpcPort}`,
      TROGON_ATLAS_NATS_URL: `nats://127.0.0.1:${natsPort}`,
    });
    const endpoint = `http://127.0.0.1:${grpcPort}`;
    const manifestPath = path.join(scratch, 'decision-log.yaml');
    await writeFile(
      manifestPath,
      manifests()
        .map((document) => JSON.stringify(document))
        .join('\n---\n'),
    );
    let applied = false;
    await expect
      .poll(
        async () => {
          if (server.exitCode !== null) throw new Error(`Server exited before readiness: ${logs.join('')}`);
          if (applied) return true;
          try {
            execFileSync(
              'mise',
              cargo([
                '-p',
                'trogon-atlas-cli',
                '--bin',
                'trogon-atlas',
                '--',
                '--endpoint',
                endpoint,
                'apply',
                '-f',
                manifestPath,
              ]),
              {
                cwd: root,
                stdio: 'pipe',
              },
            );
            applied = true;
          } catch (error) {
            const stderr = String((error as { stderr?: Buffer }).stderr ?? error);
            logs.push(stderr);
            if (!/transport error|connection refused/i.test(stderr))
              throw new Error(`Manifest apply failed: ${stderr}`);
          }
          return applied;
        },
        { timeout: 480_000, intervals: [2000] },
      )
      .toBe(true);

    const bridgePort = await freePort();
    child(studio, [], {
      ...process.env,
      TROGON_ATLAS_GRPC: endpoint,
      PORT: String(bridgePort),
      HOST: '127.0.0.1',
    });
    await expect
      .poll(async () =>
        request
          .get(`http://127.0.0.1:${bridgePort}/api/info`)
          .then((response) => response.status())
          .catch(() => 0),
      )
      .toBe(200);
    vite = await createServer({
      server: { host: '127.0.0.1', port: 0, proxy: { '/api': `http://127.0.0.1:${bridgePort}` } },
    });
    await vite.listen();
    const address = vite.httpServer?.address();
    if (!address || typeof address === 'string') throw new Error('Missing Vite address');
    const origin = `http://127.0.0.1:${address.port}`;

    await page.goto(`${origin}/decisions`);
    const logLink = page.getByRole('link', { name: LOG, exact: true });
    await expect(logLink).toBeVisible();
    await logLink.click();
    await expect(page).toHaveURL(new RegExp(`/decisions/${NAMESPACE}/${LOG}`));
    await expect(page.getByRole('link', { name: 'Choice 0007' }).first()).toBeVisible();
    await expect(page.getByRole('link', { name: 'Choice 0008' }).first()).toBeVisible();

    const status = page.getByRole('combobox', { name: 'Native status' });
    await status.click();
    await page.getByRole('option', { name: 'Accepted', exact: true }).click();
    await expect(status).toHaveText('Accepted');
    await expect(page).toHaveURL(/status=DECISION_STATUS_ACCEPTED/);
    await expect(page.getByRole('link', { name: 'Choice 0007' }).first()).toBeVisible();
    await expect(page.getByRole('link', { name: 'Choice 0008' })).toHaveCount(0);

    await page.getByRole('link', { name: 'Choice 0007' }).first().click();
    await expect(page).toHaveURL(new RegExp(`/decisions/${NAMESPACE}/${LOG}/0007`));
    const structured = page.getByRole('heading', { name: 'Structured Decision' }).locator('xpath=ancestor::section[1]');
    await expect(structured.locator('strong', { hasText: 'bold context' })).toBeVisible();
    await expect(structured.getByRole('listitem').filter({ hasText: 'alpha' })).toBeVisible();

    const raw = page.getByLabel('Retained source text');
    await expect(raw).toBeVisible();
    await expect(raw).toContainText('<script>window.__sourcePwned = 1</script>');
    await expect(page.getByRole('button', { name: 'Raw' })).toHaveAttribute('aria-pressed', 'true');
    expect(await page.locator('script', { hasText: '__sourcePwned' }).count()).toBe(0);

    await page.getByRole('button', { name: 'Rendered' }).click();
    await expect(page).toHaveURL(/source=rendered/);
    const rendered = page.getByRole('region', { name: 'Rendered retained source' });
    await expect(rendered.getByRole('heading', { name: 'Source heading' })).toBeVisible();
    await expect(rendered.getByRole('listitem')).toHaveCount(2);
    await expect(rendered.locator('script, img, iframe')).toHaveCount(0);
    expect(await page.evaluate(() => (window as unknown as { __sourcePwned?: number }).__sourcePwned)).toBeUndefined();

    await page.getByRole('button', { name: 'Raw' }).click();
    await expect(page).not.toHaveURL(/source=/);
    await expect(raw).toBeVisible();

    const boardLinks = page.getByRole('list', { name: 'Board links' });
    await expect(boardLinks.getByRole('link').first()).toHaveAttribute(
      'href',
      new RegExp(`^/em/${NAMESPACE}/platform\\?focus=decision%3A${NAMESPACE}%2Fplatform-0007`),
    );
    await expect(
      page
        .getByRole('list', { name: 'Supporting Documents' })
        .locator(`a[href*="focus=document%3A${NAMESPACE}%2Fsupport-0007"]`),
    ).toHaveCount(1);

    expect(errors).toEqual([]);
  } finally {
    await page.close();
    await vite?.close();
    for (const running of children.reverse()) await stopChild(running);
    await writeFile(path.join(scratch, 'run.internal.trogonai.md'), JSON.stringify({ errors, logs }, null, 2));
  }
});
