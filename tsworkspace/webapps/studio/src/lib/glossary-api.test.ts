import { Code, ConnectError } from '@connectrpc/connect';
import { mockAtlas } from './rpc.fixture';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  compareGlossaries,
  getGlossaryTerm,
  getGlossaryUsage,
  inspectGlossaryRefresh,
  inspectGlossarySources,
  listGlossaryEntries,
} from './api';

const id = { namespace: 'sales', slug: 'order', version: '9007199254740993' };
const selection = { namespaces: ['sales'], audience: 'customer', includeUnreviewed: true };

afterEach(() => vi.unstubAllGlobals());

describe('glossary read-only RPCs', () => {
  it('preserves exact selection, version, paging and backend incomplete state', async () => {
    const result = { incomplete: true, snapshotRevision: 'checked', nextPageToken: 'opaque' };
    const calls = mockAtlas({
      listGlossaryEntries: () => result,
      getGlossaryTerm: () => ({ incomplete: true }),
      inspectGlossarySources: () => result,
      compareGlossaries: () => result,
      inspectGlossaryRefresh: () => result,
      getEntity: () => ({ etag: 'checked' }),
    });
    const options = { branch: 'review' };
    const requests = [
      ['listGlossaryEntries', { selection, pageSize: 100, pageToken: 'page' }],
      ['getGlossaryTerm', { term: { id } }],
      ['inspectGlossarySources', { documents: [{ id }] }],
      ['compareGlossaries', { left: selection, right: { namespaces: ['shipping'] } }],
      ['inspectGlossaryRefresh', { selection, documents: [{ id }], generationRevision: 'extract-v1' }],
      ['getEntity', { kind: 'ENTITY_KIND_COMMAND', id }],
    ] as const;
    await expect(listGlossaryEntries(requests[0][1], options)).resolves.toEqual(result);
    await expect(getGlossaryTerm(requests[1][1], options)).resolves.toEqual({ incomplete: true });
    await expect(inspectGlossarySources(requests[2][1], options)).resolves.toMatchObject({
      incomplete: true,
      snapshotRevision: 'checked',
    });
    await expect(compareGlossaries(requests[3][1], options)).resolves.toMatchObject({
      incomplete: true,
      snapshotRevision: 'checked',
    });
    await expect(inspectGlossaryRefresh(requests[4][1], options)).resolves.toMatchObject({
      incomplete: true,
      snapshotRevision: 'checked',
    });
    await expect(getGlossaryUsage(requests[5][1], options)).resolves.toEqual({ etag: 'checked' });
    expect(calls.map(({ method, input }) => [method, input])).toEqual(requests);
    for (const call of calls) expect(call.headers.get('x-trogon-atlas-branch')).toBe('review');
  });

  it('refuses exact label searches when the upstream revision would ignore the label', async () => {
    const calls = mockAtlas({ getServerInfo: () => ({ contractRevision: 29 }) });
    await expect(listGlossaryEntries({ selection, exactLabel: 'Order' })).rejects.toMatchObject({ status: 409 });
    expect(calls.map((call) => call.method)).toEqual(['getServerInfo']);
  });

  it('sends exact label searches to supported revisions', async () => {
    const calls = mockAtlas({
      getServerInfo: () => ({ contractRevision: 30 }),
      listGlossaryEntries: () => ({}),
    });
    await listGlossaryEntries({ selection, exactLabel: 'Order' });
    expect(calls[1]).toMatchObject({ method: 'listGlossaryEntries', input: { selection, exactLabel: 'Order' } });
  });

  it('retains failed inspection rather than manufacturing empty results', async () => {
    mockAtlas({
      getGlossaryTerm: () => {
        throw new ConnectError('source unavailable', Code.Unavailable);
      },
    });
    await expect(getGlossaryTerm({ term: { id } })).rejects.toThrow('source unavailable');
  });
});
