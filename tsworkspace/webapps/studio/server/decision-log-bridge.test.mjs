import request from 'supertest';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';

const fixture = vi.hoisted(() => ({ calls: [], result: {}, failure: null, shared: [] }));
vi.mock('@grpc/grpc-js', async (importOriginal) => {
  const actual = await importOriginal();
  const channel = { name: 'shared-channel' };
  const eventModel = { getServerInfo: (_req, _meta, _opts, cb) => cb(null, {}), getChannel: () => channel };
  const decisionLog = {};
  for (const method of ['listDecisionLogs', 'listDecisionRecords', 'getDecisionRecord']) {
    decisionLog[method] = (input, metadata, _opts, callback) => {
      fixture.calls.push({
        method,
        input,
        branch: metadata.get('x-trogon-atlas-branch')[0],
        authorization: metadata.get('authorization')[0],
      });
      callback(fixture.failure, fixture.result);
    };
  }
  const mocked = {
    ...actual,
    loadPackageDefinition: () => ({
      trogonatlas: {
        api: {
          eventmodel: { v1alpha1: { EventModelService: function () { return eventModel; } } },
          adr: {
            v1alpha1: {
              DecisionLogService: function (_target, _credentials, options) {
                fixture.shared.push(options?.channelOverride);
                return decisionLog;
              },
            },
          },
        },
      },
    }),
  };
  return { ...mocked, default: mocked };
});

let app;
const oldPassthrough = process.env.TROGON_ATLAS_AUTH_PASSTHROUGH;
beforeAll(async () => {
  process.env.NODE_ENV = 'test';
  process.env.TROGON_ATLAS_AUTH_PASSTHROUGH = 'true';
  ({ app } = await import('./index.mjs'));
});
afterAll(() => {
  if (oldPassthrough === undefined) delete process.env.TROGON_ATLAS_AUTH_PASSTHROUGH;
  else process.env.TROGON_ATLAS_AUTH_PASSTHROUGH = oldPassthrough;
});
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

describe('read-only decision log gateway', () => {
  it.each(reads)('forwards %s with exact request, caller and branch', async (query, method, input) => {
    const result = await request(app)
      .get(`/api/decision-log/${query}`)
      .query({ request: JSON.stringify(input), branch: 'review' })
      .set('Authorization', 'Bearer fixture-reader');
    expect(result.status).toBe(200);
    expect(result.body).toEqual(fixture.result);
    expect(fixture.calls).toEqual([{ method, input, branch: 'review', authorization: 'Bearer fixture-reader' }]);
  });

  it('shares the first stub channel instead of opening a second connection', async () => {
    await request(app)
      .get('/api/decision-log/logs')
      .query({ request: '{}' })
      .set('Authorization', 'Bearer fixture-reader');
    expect(fixture.shared.length).toBe(1);
    expect(fixture.shared[0]).toEqual({ name: 'shared-channel' });
  });

  it('forwards no branch header on baseline', async () => {
    await request(app)
      .get('/api/decision-log/logs')
      .query({ request: '{}' })
      .set('Authorization', 'Bearer fixture-reader');
    expect(fixture.calls[0].branch).toBeUndefined();
  });

  it('rejects a call with no caller credential in passthrough mode', async () => {
    const result = await request(app).get('/api/decision-log/logs').query({ request: '{}' });
    expect(result.status).toBe(401);
    expect(fixture.calls).toEqual([]);
  });

  const long = (n) => 'a'.repeat(n);
  it.each([
    ['logs', { namespaces: 'platform' }],
    ['logs', { namespaces: ['../etc'] }],
    ['logs', { namespaces: ['.hidden'] }],
    ['logs', { namespaces: Array.from({ length: 51 }, (_, i) => `ns${i}`) }],
    ['logs', { surprise: true }],
    ['records', { namespace: 'platform/x', log }],
    ['records', { namespace: 'platform' }],
    ['records', { namespace: 'platform', log: { value: '' } }],
    ['records', { namespace: 'platform', log: { value: '   ' } }],
    ['records', { namespace: 'platform', log: { value: 'docs/adr' } }],
    ['records', { namespace: 'platform', log: { value: 'docs\\adr' } }],
    ['records', { namespace: 'platform', log: { value: 'bad\u0000name' } }],
    ['records', { namespace: 'platform', log: { value: long(257) } }],
    ['records', { namespace: 'platform', log, status: 'DECISION_STATUS_TYPO' }],
    ['records', { namespace: 'platform', log, status: 'DECISION_STATUS_ACCEPTED', page_size: 10 }],
    ['records', { namespace: 'platform', log, pageSize: 0 }],
    ['records', { namespace: 'platform', log, pageSize: 201 }],
    ['records', { namespace: 'platform', log, pageSize: '10' }],
    ['records', { namespace: 'platform', log, pageToken: long(4097) }],
    ['records', { namespace: 'platform', log, decidedFrom: { value: '2026-1-1' } }],
    ['records', { namespace: 'platform', log, decidedTo: { value: 'tomorrow' } }],
    ['records', { namespace: 'platform', log, sourceState: 'SOURCE_STATE_TYPO' }],
    ['record', { namespace: 'platform', log }],
    ['record', { namespace: 'platform', log, recordId: { value: '' } }],
    ['record', { namespace: 'platform', log, recordId: { value: 'a\nb' } }],
    ['record', { namespace: 'platform', log, recordId: { value: long(129) } }],
    ['record', { namespace: 'platform', log, recordId: '0007' }],
  ])('rejects malformed %s request %#', async (query, input) => {
    const result = await request(app)
      .get(`/api/decision-log/${query}`)
      .query({ request: JSON.stringify(input) })
      .set('Authorization', 'Bearer fixture-reader');
    expect(result.status).toBe(400);
    expect(fixture.calls).toEqual([]);
  });

  it('accepts a record id with spaces, unicode and a slash', async () => {
    const input = { namespace: 'platform', log: { value: 'Decisions 2026' }, recordId: { value: 'ADR/7 é' } };
    const result = await request(app)
      .get('/api/decision-log/record')
      .query({ request: JSON.stringify(input) })
      .set('Authorization', 'Bearer fixture-reader');
    expect(result.status).toBe(200);
    expect(fixture.calls[0].input).toEqual(input);
  });

  it.each([
    ['unknown query name', '/api/decision-log/mutate', { request: '{}' }],
    ['missing request', '/api/decision-log/logs', {}],
    ['non JSON request', '/api/decision-log/logs', { request: '{nope' }],
    ['array request', '/api/decision-log/logs', { request: '[]' }],
    ['historical read', '/api/decision-log/logs', { request: '{}', asOf: 'past' }],
  ])('rejects %s before any upstream call', async (_name, url, query) => {
    const result = await request(app).get(url).query(query).set('Authorization', 'Bearer fixture-reader');
    expect(result.status).toBe(400);
    expect(fixture.calls).toEqual([]);
  });

  it('refuses any non-read method', async () => {
    for (const method of ['post', 'put', 'delete', 'patch']) {
      const result = await request(app)[method]('/api/decision-log/logs')
        .set('Authorization', 'Bearer fixture-reader')
        .send({});
      expect(result.status).toBe(403);
    }
    expect(fixture.calls).toEqual([]);
  });

  it('maps an UNIMPLEMENTED upstream to 501 so Studio can name the older server', async () => {
    fixture.failure = Object.assign(new Error('unknown service trogonatlas.api.adr.v1alpha1.DecisionLogService'), { code: 12 });
    const result = await request(app)
      .get('/api/decision-log/logs')
      .query({ request: '{}' })
      .set('Authorization', 'Bearer fixture-reader');
    expect(result.status).toBe(501);
  });

  it('maps NOT_FOUND to 404', async () => {
    fixture.failure = Object.assign(new Error('record not found'), { code: 5 });
    const result = await request(app)
      .get('/api/decision-log/record')
      .query({ request: JSON.stringify(reads[3][2]) })
      .set('Authorization', 'Bearer fixture-reader');
    expect(result.status).toBe(404);
  });

  it('decodes Any metadata on the record Decision', async () => {
    fixture.result = {
      record: { profile: { log, recordId: { value: '0007' } } },
      decision: { decision: { id: { namespace: 'platform', slug: 'adr-0007', version: '1' }, metadata: [] } },
      incomplete: false,
    };
    const result = await request(app)
      .get('/api/decision-log/record')
      .query({ request: JSON.stringify(reads[3][2]) })
      .set('Authorization', 'Bearer fixture-reader');
    expect(result.status).toBe(200);
    expect(result.body.record.profile.recordId.value).toBe('0007');
  });
});
