import { rpc, studio } from './studio-fixture.mjs';
import request from 'supertest';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';

const upstream = vi.hoisted(() => ({
  getServerInfo: vi.fn(),
  exploreVocabularies: vi.fn(),
}));
const path = '/api/rpc/trogonatlas.api.v1alpha1.AtlasService/ExploreVocabularies';
const origin = 'https://studio.example.com';
const reader = 'Bearer fixture-reader';
let app;

beforeAll(async () => {
  ({ app } = await studio(upstream, {
    TROGON_ATLAS_AUTH_PASSTHROUGH: 'true',
    TROGON_ATLAS_STUDIO_CORS_ORIGINS: origin,
  }));
}, 60000);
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
    const result = await rpc(app, 'exploreVocabularies', input, { branch: 'review', authorization: reader });
    const [received, meta] = upstream.exploreVocabularies.mock.calls[0];
    expect(meta.get('authorization')).toEqual([reader]);
    expect(meta.get('x-trogon-atlas-branch')).toEqual(['review']);
    expect(received).toEqual(input);
    expect(result).toMatchObject({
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
    await expect(rpc(app, 'exploreVocabularies')).rejects.toMatchObject({ code: 16 });
    expect((await request(app).put(path).send({})).status).toBe(405);
    expect((await request(app).post(path).send({})).status).toBe(415);
    expect(upstream.exploreVocabularies).not.toHaveBeenCalled();
  });

  it('honors the configured origin for the explorer preflight', async () => {
    const allowed = await request(app).options(path).set('Origin', origin).set('Access-Control-Request-Method', 'POST');
    expect(allowed.status).toBe(204);
    expect(allowed.headers['access-control-allow-origin']).toBe(origin);
    expect(allowed.headers['access-control-allow-methods']).toContain('POST');
    const denied = await request(app).options(path).set('Origin', 'https://other.example.com');
    expect(denied.headers['access-control-allow-origin']).toBeUndefined();
    expect(allowed.headers['access-control-allow-headers']).toContain('X-Grpc-Web');
    expect(allowed.headers['access-control-expose-headers']).toContain('Grpc-Status');
    const otherPath = await request(app)
      .options('/api/rpc/trogonatlas.api.v1alpha1.AtlasService/PutEntity')
      .set('Origin', origin);
    expect(otherPath.headers['access-control-allow-methods']).not.toContain('POST');
  });

  it('refuses oversized requests before sending an RPC', async () => {
    const result = await request(app)
      .post(path)
      .set('Authorization', reader)
      .set('Content-Type', 'application/grpc-web+proto')
      .send(Buffer.alloc(128 * 1024 + 1));
    expect(result.status).toBe(413);
    expect(upstream.exploreVocabularies).not.toHaveBeenCalled();
  });

  it.each([12, 14])('preserves unavailable features and backend failure %s', async (code) => {
    upstream.exploreVocabularies.mockImplementationOnce((_req, _md, _opts, callback) =>
      callback(Object.assign(new Error('catalog unavailable'), { code })),
    );
    await expect(rpc(app, 'exploreVocabularies', {}, { authorization: reader })).rejects.toMatchObject({
      code,
      rawMessage: 'catalog unavailable',
    });
  });
});
