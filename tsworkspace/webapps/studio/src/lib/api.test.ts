import { Code, ConnectError } from '@connectrpc/connect';
import { mockAtlas } from './rpc.fixture';
// Tests for api.ts: URL construction and fetch handling.
// Uses vi.stubGlobal to stub fetch and window (api.ts uses window.setTimeout/clearTimeout).

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api, exploreVocabularies, listGlossaryEntries } from './api';

// api.ts calls window.setTimeout / window.clearTimeout. In a Node test
// environment `window` is undefined. We install a minimal shim before each
// test and restore it after.
function makeWindowShim() {
  const timeoutIds = new Set<ReturnType<typeof globalThis.setTimeout>>();
  return {
    setTimeout: (fn: () => void, ms: number) => {
      const id = globalThis.setTimeout(fn, ms);
      timeoutIds.add(id);
      return id;
    },
    clearTimeout: (id: ReturnType<typeof globalThis.setTimeout>) => {
      timeoutIds.delete(id);
      globalThis.clearTimeout(id);
    },
  };
}

const makeOkResponse = (body: unknown) =>
  new Response(JSON.stringify(body), {
    status: 200,
    headers: { 'Content-Type': 'application/json' },
  });

const makeErrorResponse = (status: number, body: unknown) =>
  new Response(JSON.stringify(body), {
    status,
    statusText: 'Error',
    headers: { 'Content-Type': 'application/json' },
  });

describe('api.info', () => {
  let fetchSpy: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    fetchSpy = vi.fn();
    vi.stubGlobal('fetch', fetchSpy);
    vi.stubGlobal('window', makeWindowShim());
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('fetches /api/info and returns parsed JSON on success', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ schemaVersion: '1', serverVersion: '2' }));
    const result = await api.info();
    expect(fetchSpy).toHaveBeenCalledOnce();
    const [url] = fetchSpy.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/info');
    expect(result.schemaVersion).toBe('1');
    expect(result.serverVersion).toBe('2');
  });

  it('throws with the server error message when the response is not ok', async () => {
    fetchSpy.mockResolvedValueOnce(makeErrorResponse(404, { error: 'not found' }));
    await expect(api.info()).rejects.toThrow('not found');
  });

  it('throws with status/statusText when the error body has no error field', async () => {
    fetchSpy.mockResolvedValueOnce(makeErrorResponse(500, {}));
    await expect(api.info()).rejects.toThrow('500');
  });
});

describe('api.model URL construction', () => {
  let fetchSpy: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    fetchSpy = vi.fn();
    vi.stubGlobal('fetch', fetchSpy);
    vi.stubGlobal('window', makeWindowShim());
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('uses /api/model with no query when namespaces is empty', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ entities: [] }));
    await api.model([]);
    const [url] = fetchSpy.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/model');
  });

  it('uses /api/model with no query when namespaces is undefined', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ entities: [] }));
    await api.model(undefined);
    const [url] = fetchSpy.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/model');
  });

  it('appends comma-joined namespace param when namespaces are provided', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ entities: [] }));
    await api.model(['orders', 'payments']);
    const [url] = fetchSpy.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/model?namespace=orders%2Cpayments');
  });
});

describe('api branch threading', () => {
  let fetchSpy: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    fetchSpy = vi.fn();
    vi.stubGlobal('fetch', fetchSpy);
    vi.stubGlobal('window', makeWindowShim());
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('does not append ?branch= when opts.branch is unset (baseline, byte-identical)', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ schemaVersion: '1' }));
    await api.info();
    const [url] = fetchSpy.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/info');
  });

  it('appends &branch= to a URL that already has a query string', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ entities: [] }));
    await api.model(['orders'], { branch: 'my-branch' });
    const [url] = fetchSpy.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/model?namespace=orders&branch=my-branch');
  });

  it('threads branch through api.overview', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ entities: [] }));
    await api.overview({ branch: 'my-branch' });
    const [url] = fetchSpy.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/overview?branch=my-branch');
  });

  it('threads branch through api.eventModels', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ entities: [] }));
    await api.eventModels({ branch: 'my-branch' });
    const [url] = fetchSpy.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/event-models?branch=my-branch');
  });

  it('threads branch through api.eventModel', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ entities: [] }));
    await api.eventModel('ns', 'slug', { branch: 'my-branch' });
    const [url] = fetchSpy.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/event-model/ns/slug?branch=my-branch');
  });
});

describe('api.eventModel URL construction', () => {
  let fetchSpy: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    fetchSpy = vi.fn();
    vi.stubGlobal('fetch', fetchSpy);
    vi.stubGlobal('window', makeWindowShim());
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('encodes namespace and slug in the path', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ entities: [] }));
    await api.eventModel('my ns', 'my slug');
    const [url] = fetchSpy.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/event-model/my%20ns/my%20slug');
  });

  it('adds ?asOf= for a past changeset', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ entities: [] }));
    await api.eventModel('acme', 'checkout', { asOf: '0192f000-0000-7000-8000-000000000003' });
    const [url, init] = fetchSpy.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/event-model/acme/checkout?asOf=0192f000-0000-7000-8000-000000000003');
    expect(init.headers).not.toHaveProperty('x-trogon-atlas-branch');
  });
});

describe('BUG: timeout and error parsing', () => {
  beforeEach(() => {
    vi.stubGlobal('window', makeWindowShim());
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('rejects with Error("request timed out") instead of AbortError so callers do not swallow timeouts', async () => {
    vi.stubGlobal('fetch', (_url: string, init?: RequestInit) => {
      return new Promise((_resolve, reject) => {
        const signal = init?.signal;
        if (!signal) return;
        const onAbort = () => reject(new DOMException('The operation was aborted.', 'AbortError'));
        if (signal.aborted) onAbort();
        else signal.addEventListener('abort', onAbort, { once: true });
      });
    });

    try {
      await api.info({ timeoutMs: 20 });
      expect.unreachable('should reject');
    } catch (e) {
      const err = e as Error;
      expect(err.name).not.toBe('AbortError');
      expect(err.message).toMatch(/timed out/i);
    }
  });

  it('surfaces body.message when the error envelope uses message instead of error', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValueOnce(
        new Response(JSON.stringify({ message: 'upstream refused' }), {
          status: 503,
          statusText: 'Service Unavailable',
          headers: { 'Content-Type': 'application/json' },
        }),
      ),
    );
    await expect(api.info()).rejects.toThrow('upstream refused');
  });

  it('surfaces plain-text error bodies when JSON parsing fails', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValueOnce(
        new Response('gateway exploded', {
          status: 502,
          statusText: 'Bad Gateway',
          headers: { 'Content-Type': 'text/plain' },
        }),
      ),
    );
    await expect(api.info()).rejects.toThrow('gateway exploded');
  });
});

describe('BUG: branch forwarded as x-trogon-atlas-branch request header', () => {
  let fetchSpy: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    fetchSpy = vi.fn();
    vi.stubGlobal('fetch', fetchSpy);
    vi.stubGlobal('window', makeWindowShim());
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('sets x-trogon-atlas-branch header when opts.branch is set (in addition to ?branch=)', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ entities: [] }));
    await api.model(['orders'], { branch: 'alex/retention-rework' });
    const [, init] = fetchSpy.mock.calls[0] as [string, RequestInit];
    const headers = new Headers(init.headers);
    expect(headers.get('x-trogon-atlas-branch')).toBe('alex/retention-rework');
  });

  it('omits x-trogon-atlas-branch header on baseline (no branch)', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ schemaVersion: '1' }));
    await api.info();
    const [, init] = fetchSpy.mock.calls[0] as [string, RequestInit];
    const headers = new Headers(init?.headers);
    expect(headers.get('x-trogon-atlas-branch')).toBeNull();
  });
});

describe('api credential forwarding', () => {
  let fetchSpy: ReturnType<typeof vi.fn>;

  beforeEach(async () => {
    fetchSpy = vi.fn();
    const storage = new Map<string, string>();
    vi.stubGlobal('fetch', fetchSpy);
    vi.stubGlobal('window', {
      ...makeWindowShim(),
      sessionStorage: {
        getItem: (k: string) => storage.get(k) ?? null,
        setItem: (k: string, v: string) => void storage.set(k, v),
        removeItem: (k: string) => void storage.delete(k),
      },
    });
    const credential = await import('./credential');
    credential.resetCredentialCacheForTests();
  });

  afterEach(async () => {
    const credential = await import('./credential');
    credential.resetCredentialCacheForTests();
    vi.unstubAllGlobals();
  });

  it('sends no Authorization header when the browser has no credential', async () => {
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ schemaVersion: '1', serverVersion: '2' }));
    await api.info();
    const [, init] = fetchSpy.mock.calls[0] as [string, RequestInit];
    expect(init.headers).not.toHaveProperty('Authorization');
  });

  it('attaches the browser credential to reads', async () => {
    const { setCredential } = await import('./credential');
    setCredential('alice-key');
    fetchSpy.mockResolvedValueOnce(makeOkResponse({ schemaVersion: '1', serverVersion: '2' }));
    await api.info();
    const [, init] = fetchSpy.mock.calls[0] as [string, RequestInit];
    expect(init.headers).toMatchObject({ Authorization: 'Bearer alice-key' });
  });

  it('keeps the branch header alongside the credential rather than replacing it', async () => {
    const { setCredential } = await import('./credential');
    setCredential('alice-key');
    const calls = mockAtlas({ listNamespaces: () => ({}) });
    await api.namespaces({ branch: 'alex/retention-rework' });
    expect(calls[0].headers.get('authorization')).toBe('Bearer alice-key');
    expect(calls[0].headers.get('x-trogon-atlas-branch')).toBe('alex/retention-rework');
  });

  it('forgets a credential the bridge rejected and tells subscribers once', async () => {
    const { setCredential, getCredential } = await import('./credential');
    const { subscribeUnauthenticated } = await import('./api');
    setCredential('stale-key');
    const seen: string[] = [];
    const unsubscribe = subscribeUnauthenticated((message) => seen.push(message));
    fetchSpy.mockResolvedValueOnce(makeErrorResponse(401, { error: 'unauthenticated' }));
    await expect(api.info()).rejects.toThrow('unauthenticated');
    unsubscribe();
    expect(seen).toEqual(['unauthenticated']);
    // A rejected key left in storage would make every later request fail the
    // same way with nothing on screen to explain it.
    expect(getCredential()).toBeNull();
  });

  it('does not treat a 403 as a bad credential', async () => {
    const { setCredential, getCredential } = await import('./credential');
    setCredential('reader-key');
    fetchSpy.mockResolvedValueOnce(makeErrorResponse(403, { error: 'permission denied' }));
    await expect(api.info()).rejects.toThrow('permission denied');
    // The key is real; it just does not reach this namespace. Dropping it
    // would log the reader out for asking one question too many.
    expect(getCredential()).toBe('reader-key');
  });
});

describe('generated Atlas reads', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('keeps registry identity separate from display labels and qualifies duplicate names', async () => {
    const calls = mockAtlas({
      listNamespaces: () => ({
        namespaces: [
          { id: 'two', name: 'Orders', parent: 'West' },
          { id: 'one', name: 'Orders', parent: 'East' },
          { name: 'unregistered' },
        ],
      }),
    });
    expect(await api.namespaces({ branch: 'preview' })).toEqual({
      namespaces: ['one', 'two', 'unregistered'],
      labels: { one: 'Orders (East)', two: 'Orders (West)', unregistered: 'unregistered' },
    });
    const registry = await api.namespaceRegistry({ branch: 'preview' });
    expect(registry.namespaces.find((n) => n.name === 'unregistered')).toEqual({
      name: 'unregistered',
      parent: '',
      id: '',
      entityCount: 0,
      registered: false,
    });
    expect(calls[0].headers.get('x-trogon-atlas-branch')).toBe('preview');
    expect(calls[1].headers.has('x-trogon-atlas-branch')).toBe(false);
    expect(api).not.toHaveProperty('registerNamespace');
    expect(api).not.toHaveProperty('deleteEntities');
  });

  it('sends opaque search and change cursors with branch metadata', async () => {
    const calls = mockAtlas({ searchEntities: () => ({}), listChanges: () => ({ nextToken: 'next' }) });
    await api.search('x & y', ['orders', 'shop'], { branch: 'alice/test' });
    expect(await api.changes('tok/special=value', { pageSize: 25, branch: 'alice/test' })).toEqual({
      nextToken: 'next',
    });
    expect(calls.map((c) => c.input)).toEqual([
      { query: 'x & y', namespaces: ['orders', 'shop'], limit: 25 },
      { sinceToken: 'tok/special=value', pageSize: 25 },
    ]);
    for (const c of calls) expect(c.headers.get('x-trogon-atlas-branch')).toBe('alice/test');
  });

  it('preserves baseline reads and supplies empty branch collections', async () => {
    const calls = mockAtlas({ listBranches: () => ({}), diffBranch: () => ({}) });
    expect(await api.branches()).toEqual({ branches: [] });
    expect(await api.branchDiff('alex/retention-rework')).toEqual({ entries: [] });
    expect(calls[1].input).toEqual({ name: 'alex/retention-rework' });
    for (const c of calls) expect(c.headers.has('x-trogon-atlas-branch')).toBe(false);
  });

  it('preserves pinned uint64 versions, validation scopes and preview context', async () => {
    const calls = mockAtlas({
      validateEventModel: () => ({}),
      validateProject: () => ({}),
      getEntityHistory: () => ({}),
    });
    const id = { namespace: 'shop', slug: 'orders', version: '9007199254740993' };
    await api.validate(id);
    await api.validateProject(
      { projectNamespace: id.namespace, projectSlug: id.slug, projectVersion: id.version },
      { branch: 'preview' },
    );
    await api.validateProject({ domainNamespace: 'shop', domainSlug: 'shipping' });
    await api.validateProject({ namespace: 'accounts' });
    await api.entityHistory({ kind: 'readModel', ...id }, 'cursor');
    expect(calls.map((c) => c.input)).toEqual([
      { eventModelId: id },
      { projectId: id },
      { domainId: { namespace: 'shop', slug: 'shipping', version: '1' } },
      { namespace: 'accounts' },
      { ref: { kind: 'ENTITY_KIND_READ_MODEL', id }, pageToken: 'cursor' },
    ]);
    expect(calls[1].headers.get('x-trogon-atlas-branch')).toBe('preview');
  });

  it('surfaces upstream cancellation when the caller is still waiting', async () => {
    mockAtlas({
      listBranches: () => {
        throw new ConnectError('upstream canceled', Code.Canceled);
      },
    });
    const controller = new AbortController();
    await expect(api.branches({ signal: controller.signal })).rejects.toMatchObject({
      name: 'ApiStatusError',
      message: 'upstream canceled',
    });
    expect(controller.signal.aborted).toBe(false);
  });

  it('keeps provider outages distinct from ended sessions', async () => {
    mockAtlas({
      listBranches: () => {
        throw new ConnectError('offline', Code.Unavailable);
      },
    });
    await expect(api.branches()).rejects.toMatchObject({ status: 503, message: 'offline' });
  });
});

it('refuses unsupported queries before a server can silently ignore the requested filter', async () => {
  const calls = mockAtlas({ getServerInfo: () => ({ contractRevision: 29 }) });
  try {
    await expect(
      listGlossaryEntries({ selection: { namespaces: ['shop'] }, exactLabel: 'Item' }),
    ).rejects.toMatchObject({ status: 409 });
    await expect(exploreVocabularies({})).rejects.toMatchObject({ status: 501 });
    expect(calls.map((c) => c.method)).toEqual(['getServerInfo', 'getServerInfo']);
  } finally {
    vi.unstubAllGlobals();
  }
});
