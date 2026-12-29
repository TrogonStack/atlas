import { rpc, studio } from './studio-fixture.mjs';
import request from 'supertest';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';

const fixture = vi.hoisted(() => ({ calls: [], result: {}, failure: null }));
let app;
beforeAll(async () => {
  const handlers = { getServerInfo: (_req, _meta, _opts, cb) => cb(null, { contractRevision: 35 }) };
  for (const [, method] of reads) {
    handlers[method] = (input, metadata, _opts, callback) => {
      fixture.calls.push({
        method,
        input,
        branch: metadata.get('x-trogon-atlas-branch')[0],
        authorization: metadata.get('authorization')[0],
      });
      callback(fixture.failure, fixture.result);
    };
  }
  ({ app } = await studio(handlers, { TROGON_ATLAS_AUTH_PASSTHROUGH: 'true' }));
}, 60000);
beforeEach(() => {
  fixture.calls.length = 0;
  fixture.result = { incomplete: true, snapshotRevision: 'checked-snapshot' };
  fixture.failure = null;
});

const id = { namespace: 'sales', slug: 'order', version: '9007199254740993' };
const selection = { namespaces: ['sales'], audience: 'customer', includeUnreviewed: true };
const reads = [
  ['entries', 'listGlossaryEntries', { selection, pageSize: 1, pageToken: 'opaque' }],
  ['entries', 'listGlossaryEntries', { selection, exactLabel: 'Purchase order' }],
  ['term', 'getGlossaryTerm', { term: { id } }],
  ['sources', 'inspectGlossarySources', { documents: [{ id }] }],
  ['compare', 'compareGlossaries', { left: selection, right: { namespaces: ['shipping'] } }],
  ['refresh', 'inspectGlossaryRefresh', { selection, documents: [{ id }], generationRevision: 'extract-v1' }],
  ['usage', 'getEntity', { kind: 'ENTITY_KIND_COMMAND', id }],
];

describe('read-only glossary gateway', () => {
  it.each(reads)('forwards %s with exact request, caller and branch', async (query, method, input) => {
    if (query === 'term') fixture.result = { incomplete: true };
    if (query === 'usage') fixture.result = { entity: { command: { id } } };
    const result = await rpc(app, method, input, { branch: 'review', authorization: 'Bearer fixture-reader' });
    expect(result).toEqual(fixture.result);
    expect(fixture.calls).toEqual([{ method, input, branch: 'review', authorization: 'Bearer fixture-reader' }]);
  });

  it('rejects historical query parameters on a binary read', async () => {
    const result = await request(app)
      .post('/api/rpc/trogonatlas.api.v1alpha1.AtlasService/ListGlossaryEntries?asOf=past')
      .set('Content-Type', 'application/grpc-web+proto')
      .set('Authorization', 'Bearer fixture-reader');
    expect(result.status).toBe(400);
    expect(fixture.calls).toEqual([]);
  });

  it('preserves upstream failure rather than serving an empty catalog', async () => {
    fixture.failure = Object.assign(new Error('snapshot unavailable'), { code: 14 });
    await expect(
      rpc(app, 'listGlossaryEntries', { selection }, { authorization: 'Bearer fixture-reader' }),
    ).rejects.toMatchObject({ code: 14, rawMessage: 'snapshot unavailable' });
  });
});
