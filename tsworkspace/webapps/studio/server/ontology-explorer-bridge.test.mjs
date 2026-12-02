import request from 'supertest';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';

const upstream = vi.hoisted(() => ({
  getServerInfo: vi.fn(),
  exploreVocabularies: vi.fn(),
}));
vi.mock('@grpc/grpc-js', async (importOriginal) => {
  const actual = await importOriginal();
  const mocked = {
    ...actual,
    loadPackageDefinition: () => ({
      trogonatlas: { api: { eventmodel: { v1alpha1: { EventModelService: function () { return upstream; } } } } },
    }),
  };
  return { ...mocked, default: mocked };
});

const path = '/api/vocabularies/explore';
const origin = 'https://studio.example.com';
const reader = 'Bearer fixture-reader';
let app;

beforeAll(async () => {
  vi.stubEnv('NODE_ENV', 'test');
  vi.stubEnv('TROGON_ATLAS_AUTH_PASSTHROUGH', 'true');
  vi.stubEnv('TROGON_ATLAS_STUDIO_CORS_ORIGINS', origin);
  ({ app } = await import('./index.mjs'));
});
afterAll(() => vi.unstubAllEnvs());
beforeEach(() => {
  vi.resetAllMocks();
  upstream.getServerInfo.mockImplementation((_req, _md, _opts, callback) =>
    callback(null, { features: { exploreVocabularies: true } }),
  );
  upstream.exploreVocabularies.mockImplementation((_req, _md, _opts, callback) =>
    callback(null, {
      vocabularies: [{ prefix: 'skos' }],
      comparisons: [{ concept: 'Classification', options: [{ id: 'skos:Concept' }] }],
    }),
  );
});

describe('vocabulary exploration bridge', () => {
  it('preserves the input, caller and branch while filling omitted proto response fields', async () => {
    const input = {
      sample: 'costume-loans',
      description: 'Wardrobe staff track the history of each costume loan.',
      vocabulary: 'schema',
      concept: 'Provenance',
      matchesOnly: true,
      catalogOrder: true,
      selectedTerms: ['skos:Concept'],
    };
    const res = await request(app).post(path).query({ branch: 'review' }).set('Authorization', reader).send(input);
    expect(res.status).toBe(200);
    for (const call of [upstream.getServerInfo.mock.calls[0], upstream.exploreVocabularies.mock.calls[0]]) {
      expect(call[1].get('authorization')).toEqual([reader]);
      expect(call[1].get('x-trogon-atlas-branch')).toEqual(['review']);
    }
    expect(upstream.exploreVocabularies.mock.calls[0][0]).toEqual(input);
    expect(res.body).toMatchObject({
      vocabularies: [{ prefix: 'skos', matchedTerms: 0, terms: [] }],
      comparisons: [{ suggestedTerm: '', reason: '', options: [{ id: 'skos:Concept', matchedKeywords: [] }] }],
      concepts: [],
      samples: [],
      ideaReports: [],
      vocabularyScores: [],
      matchedWords: [],
      turtle: '',
      basketJson: '',
    });
  });

  it('requires credentials and permits only the read action', async () => {
    expect((await request(app).post(path).send({})).status).toBe(401);
    expect((await request(app).put(path).send({})).status).toBe(403);
    expect((await request(app).post('/api/vocabularies/apply').send({})).status).toBe(403);
    expect(upstream.getServerInfo).not.toHaveBeenCalled();
    expect(upstream.exploreVocabularies).not.toHaveBeenCalled();
  });

  it('honors the configured origin for the explorer preflight', async () => {
    const allowed = await request(app).options(path).set('Origin', origin).set('Access-Control-Request-Method', 'POST');
    expect(allowed.status).toBe(204);
    expect(allowed.headers['access-control-allow-origin']).toBe(origin);
    expect(allowed.headers['access-control-allow-methods']).toContain('POST');
    const denied = await request(app).options(path).set('Origin', 'https://other.example.com');
    expect(denied.headers['access-control-allow-origin']).toBeUndefined();
    const otherPath = await request(app).options('/api/vocabularies/apply').set('Origin', origin);
    expect(otherPath.headers['access-control-allow-methods']).not.toContain('POST');
  });

  it.each([
    { selectedTerms: ['schema:Person', 1] },
    { selectedTerms: Array(257).fill('schema:Person') },
    { description: 'é'.repeat(8193) },
    { selected_terms: ['schema:Person'] },
    { matchesOnly: 'true' },
    { sample: ['ferry-dispatch'] },
    { unexpected: true },
  ])('rejects malformed requests before sending an RPC', async (body) => {
    expect((await request(app).post(path).set('Authorization', reader).send(body)).status).toBe(400);
    expect(upstream.getServerInfo).not.toHaveBeenCalled();
    expect(upstream.exploreVocabularies).not.toHaveBeenCalled();
  });

  it('explains an older server and propagates a backend failure', async () => {
    upstream.getServerInfo.mockImplementationOnce((_req, _md, _opts, callback) => callback(null, {}));
    const old = await request(app).post(path).set('Authorization', reader).send({});
    expect(old.status).toBe(501);
    expect(old.body.error).toContain('does not support vocabulary exploration');
    expect(upstream.exploreVocabularies).not.toHaveBeenCalled();
    upstream.exploreVocabularies.mockImplementationOnce((_req, _md, _opts, callback) =>
      callback(Object.assign(new Error('catalog unavailable'), { code: 14 })),
    );
    const failed = await request(app).post(path).set('Authorization', reader).send({});
    expect(failed.status).toBe(503);
    expect(failed.body.error).toBe('catalog unavailable');
  });
});
