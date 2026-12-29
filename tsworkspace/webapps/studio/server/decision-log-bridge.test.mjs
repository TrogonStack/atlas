import { rpc, studio } from './studio-fixture.mjs';
import request from 'supertest';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';

const fixture = vi.hoisted(() => ({ calls: [], result: {}, failure: null }));
let app;
beforeAll(async () => {
  const handlers = {
    getServerInfo: (_req, _meta, _opts, cb) => cb(null, { contractRevision: fixture.contractRevision ?? 35 }),
  };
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
  fixture.result = { incomplete: true };
  fixture.failure = null;
});

const log = { value: 'platform' };
const reads = [
  ['logs', 'listDecisionLogs', { namespaces: ['platform-decisions'] }],
  ['logs', 'listDecisionLogs', {}],
  [
    'records',
    'listDecisionRecords',
    {
      namespace: 'platform-decisions',
      log,
      status: 'DECISION_STATUS_ACCEPTED',
      decidedFrom: { value: '2026-01-01' },
      decidedTo: { value: '2026-12-31' },
      sourceState: 'SOURCE_STATE_STALE',
      pageSize: 50,
      pageToken: 'opaque',
    },
  ],
  ['record', 'getDecisionRecord', { namespace: 'platform-decisions', log, recordId: { value: '0007' } }],
];

const authorization = 'Bearer fixture-reader';
const service = '/api/rpc/trogonatlas.api.adr.v1alpha1.DecisionLogService';
describe('decision log reads over gRPC-Web', () => {
  it.each(reads)('forwards %s with exact request, caller and branch', async (_query, method, input) => {
    const result = await rpc(app, method, input, { authorization, branch: 'review' });
    expect(result).toEqual(fixture.result);
    expect(fixture.calls).toEqual([{ method, input, branch: 'review', authorization }]);
  });

  it('forwards no branch header on baseline', async () => {
    await rpc(app, 'listDecisionLogs', {}, { authorization });
    expect(fixture.calls[0].branch).toBeUndefined();
  });

  it('rejects a call with no caller credential in passthrough mode', async () => {
    await expect(rpc(app, 'listDecisionLogs')).rejects.toMatchObject({ code: 16 });
    expect(fixture.calls).toEqual([]);
  });

  it('accepts a record id with spaces, unicode and a slash', async () => {
    const input = { namespace: 'platform', log: { value: 'Decisions 2026' }, recordId: { value: 'ADR/7 é' } };
    await rpc(app, 'getDecisionRecord', input, { authorization });
    expect(fixture.calls[0].input).toEqual(input);
  });

  it.each(['ListDecisionRevisions', 'PutEntity', 'ListNamespaces', 'listDecisionLogs'])(
    'rejects unapproved method %s',
    async (method) => {
      const result = await request(app)
        .post(service + '/' + method)
        .set('Authorization', authorization)
        .set('Content-Type', 'application/grpc-web+proto');
      expect(result.status).toBe(403);
      expect(fixture.calls).toEqual([]);
    },
  );

  it.each([12, 5])('preserves gRPC error %s from the decision service', async (code) => {
    fixture.failure = Object.assign(new Error('decision read failed'), { code });
    await expect(rpc(app, 'getDecisionRecord', reads[3][2], { authorization })).rejects.toMatchObject({ code });
  });

  it('preserves record identifiers including leading zeroes', async () => {
    fixture.result = {
      record: { profile: { log, recordId: { value: '0007' } } },
      decision: { decision: { id: { namespace: 'platform', slug: 'adr-0007', version: '1' }, metadata: [] } },
      incomplete: false,
    };
    const result = await rpc(app, 'getDecisionRecord', reads[3][2], { authorization });
    expect(result.record.profile.recordId.value).toBe('0007');
  });
});
