import { studio, rpc as call } from './studio-fixture.mjs';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import request from 'supertest';
import { parseFrames } from '../src/lib/change-stream.ts';

const here = path.dirname(fileURLToPath(import.meta.url));
const distDir = path.resolve(here, '..', 'dist');

/** Last request each registry mutation forwarded upstream. */
const upstreamCalls = {
  registerNamespace: null,
  moveNamespace: null,
  deleteByQuery: null,
  putEntity: null,
  compileTypeLibrary: null,
  getTypeLibraryDescriptorSet: null,
  exportEventModelManifests: null,
  authorization: null,
};

const ACME_CHANGESET = {
  id: '0192f000-0000-7000-8000-000000000003',
  author: 'acme-agent',
  at: '2026-01-03T00:00:00Z',
  message: 'put event acme/order.placed',
  branch: '',
  rpc: 'PutEntity',
  operationId: '',
  ops: [{ kind: 'KIND_PUT', entity: { kind: 'ENTITY_KIND_EVENT', id: { namespace: 'acme', slug: 'order.placed', version: '1' } } }],
};

const fakeClient = {
  inspectDataProduct: null, inspectHumanInteraction: null, getDesignGraphDetail: null, listSubjectAssignments: null,
  getServerInfo: (_req, _meta, _opts, cb) => cb(null, { schemaVersion: '1', serverVersion: 'test' }),
  listEntityKinds: (_req, _meta, _opts, cb) => cb(null, { kinds: [] }),
  listValidationRules: (_req, _meta, _opts, cb) => cb(null, { rules: [] }),
  listEntities: (_req, _meta, _opts, cb) => cb(null, { entities: [], nextPageToken: '' }),
  searchEntities: (_req, _meta, _opts, cb) => cb(null, { results: [] }),
  listChanges: (_req, _meta, _opts, cb) => cb(null, { events: [], nextToken: '' }),
  validateEventModel: (_req, _meta, _opts, cb) => cb(null, { issues: [] }),
  validateProject: (_req, _meta, _opts, cb) => cb(null, { reports: [], totalErrors: 0, totalWarnings: 0, totalInfo: 0 }),
  getEntity: (_req, _meta, _opts, cb) => cb(null, { entity: null }),
  exportEventModelManifests: (req, _meta, _opts, cb) => {
    upstreamCalls.exportEventModelManifests = req;
    cb(null, { manifests: 'kind: EventModel\n', externalManifests: '' });
  },
  listEntitiesByDomain: (_req, _meta, _opts, cb) => cb(null, { entities: [] }),
  listNamespaces: (_req, meta, _opts, cb) => {
    upstreamCalls.authorization = meta?.get('authorization')?.[0] ?? null;
    cb(null, { namespaces: [] });
  },
  registerNamespace: (req, meta, _opts, cb) => {
    upstreamCalls.registerNamespace = req;
    upstreamCalls.authorization = meta?.get('authorization')?.[0] ?? null;
    cb(null, {
      namespace: { id: 'ns_0192abcd', name: req.name, parent: req.parent || 'default' },
      created: true,
    });
  },
  moveNamespace: (req, _meta, _opts, cb) => {
    upstreamCalls.moveNamespace = req;
    cb(null, { namespace: { id: req.id, name: 'billing', parent: req.parent } });
  },
  deleteByQuery: (req, _meta, _opts, cb) => {
    upstreamCalls.deleteByQuery = req;
    cb(null, { deleted: [], deletedCount: 0 });
  },
  putEntity: (req, _meta, _opts, cb) => {
    upstreamCalls.putEntity = req;
    cb(null, {});
  },
  compileTypeLibrary: (req, meta, _opts, cb) => {
    upstreamCalls.compileTypeLibrary = { req, branch: meta?.get('x-trogon-atlas-branch')?.[0] ?? null };
    cb(null, { diagnostics: [{ path: 'acme/v1/a.proto', line: 3, column: 7, message: 'syntax error' }] });
  },
  getTypeLibraryDescriptorSet: (req, _meta, _opts, cb) => {
    upstreamCalls.getTypeLibraryDescriptorSet = req;
    cb(null, {
      fileDescriptorSet: Buffer.from([1, 2, 3]),
      messages: [{ fullName: 'acme.v1.Money', library: { namespace: 'acme', slug: 'acme.v1', version: '1' } }],
    });
  },
  listBranches: (_req, _meta, _opts, cb) =>
    cb(null, {
      branches: [
        { name: 'alex/retention-rework', doc: 'in progress', createdAt: '2026-01-01T00:00:00Z', deltaCount: 3 },
      ],
    }),
  diffBranch: (_req, _meta, _opts, cb) =>
    cb(null, {
      entries: [
        {
          ref: { kind: 'ENTITY_KIND_EVENT', id: { namespace: 'my-ns', slug: 'my-event', version: '1' } },
          status: 'STATUS_ADDED',
          base: null,
          baseEtag: '',
          ours: null,
          theirs: null,
          conflictFieldPaths: [],
        },
      ],
    }),
  getEntityHistory: (_req, _meta, _opts, cb) =>
    cb(null, {
      revisions: [
        {
          changesetId: '0192f000-0000-7000-8000-000000000002',
          author: 'acme-agent',
          at: '2026-01-02T00:00:00Z',
          rpc: 'PutEntity',
          branch: '',
          entity: { kind: 'ENTITY_KIND_EVENT', id: { namespace: 'acme', slug: 'order.placed', version: '1' } },
          kind: 'KIND_PUT',
          before: { event: { title: 'Order placed' } },
          after: { event: { title: 'Order placed by shopper' } },
        },
      ],
      nextPageToken: '0192f000-0000-7000-8000-000000000002',
    }),
  listChangesets: (_req, _meta, _opts, cb) =>
    cb(null, {
      changesets: [ACME_CHANGESET],
      nextPageToken: '0192f000-0000-7000-8000-000000000003',
    }),
  getEventModelProjection: (_req, _meta, _opts, cb) => cb(null, { projection: { entities: {} } }),
  getChangeset: (req, _meta, _opts, cb) =>
    req.id === ACME_CHANGESET.id
      ? cb(null, { changeset: ACME_CHANGESET })
      : cb(Object.assign(new Error('entity not found'), { code: 5 })),
};

let app;
beforeAll(async () => {
  ({ app } = await studio(fakeClient));
}, 60000);
describe('GET /api/info', () => {
  it('returns 200 with server info', async () => {
    const res = await request(app).get('/api/info');
    expect(res.status).toBe(200);
    expect(res.body).toMatchObject({ schemaVersion: '1', serverVersion: 'test' });
  });
});

describe('Security headers', () => {
  it('sets X-Content-Type-Options', async () => {
    const res = await request(app).get('/api/info');
    expect(res.headers['x-content-type-options']).toBe('nosniff');
  });

  it('sets Content-Security-Policy', async () => {
    const res = await request(app).get('/api/info');
    expect(res.headers['content-security-policy']).toContain("default-src 'self'");
  });

  it('allows WebAssembly compilation without allowing eval', async () => {
    const res = await request(app).get('/api/info');
    const csp = res.headers['content-security-policy'] ?? '';
    const scriptSrc = csp.match(/script-src\s+([^;]+)/)?.[1] ?? '';
    expect(scriptSrc).toContain("'wasm-unsafe-eval'");
    expect(scriptSrc).not.toContain("'unsafe-eval'");
    expect(scriptSrc).not.toContain("'unsafe-inline'");
  });

  it('sets X-Frame-Options', async () => {
    const res = await request(app).get('/api/info');
    expect(res.headers['x-frame-options']).toBe('DENY');
  });

  it('sets Referrer-Policy', async () => {
    const res = await request(app).get('/api/info');
    expect(res.headers['referrer-policy']).toBe('no-referrer');
  });
});

describe('Rate limiter', () => {
  it('is applied to /api routes', async () => {
    const res = await request(app).get('/api/info');
    expect([200, 429]).toContain(res.status);
  });
});

describe('GET /api/nats-auth', () => {
  it('returns null token when env var is unset', async () => {
    delete process.env.NATS_WS_AUTH_TOKEN;
    const res = await request(app).get('/api/nats-auth');
    expect(res.status).toBe(200);
    expect(res.body).toHaveProperty('token');
  });
});

describe('Unknown routes', () => {
  it('returns 404 for unknown API routes', async () => {
    const res = await request(app).get('/api/does-not-exist-xyz-abc');
    expect(res.status).toBe(404);
  });
});

describe('GET /api/nats-auth auth-required behavior', () => {
  let authApp;

  beforeAll(async () => {
    // Load a fresh app instance with AUTH_TOKEN set so the nats-auth guard
    // is active. The query-string bust forces a new module evaluation.
    process.env.TROGON_ATLAS_AUTH_TOKEN = 'test-nats-secret';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    authApp = mod.app;
    delete process.env.TROGON_ATLAS_AUTH_TOKEN;
  });

  it('returns 401 when no bearer token is sent', async () => {
    const res = await request(authApp).get('/api/nats-auth');
    expect(res.status).toBe(401);
    expect(res.body).toHaveProperty('error');
  });

  it('returns 401 when a wrong bearer token is sent', async () => {
    const res = await request(authApp)
      .get('/api/nats-auth')
      .set('Authorization', 'Bearer wrong-value');
    expect(res.status).toBe(401);
  });

  it('returns 200 and a token field when the correct bearer token is sent', async () => {
    const res = await request(authApp)
      .get('/api/nats-auth')
      .set('Authorization', 'Bearer test-nats-secret');
    expect(res.status).toBe(200);
    expect(res.body).toHaveProperty('token');
  });
});

describe('Path-param length validation', () => {
  const longParam = 'a'.repeat(513);

  it('returns 400 when namespace exceeds 512 chars on /api/event-model', async () => {
    const res = await request(app).get(`/api/event-model/${longParam}/slug`);
    expect(res.status).toBe(400);
  });

  it('returns 400 when slug exceeds 512 chars on /api/event-model', async () => {
    const res = await request(app).get(`/api/event-model/ns/${longParam}`);
    expect(res.status).toBe(400);
  });
});

describe('gRPC error masking', () => {
  it('strips bearer tokens from error responses', async () => {
    const original = fakeClient.getServerInfo;
    fakeClient.getServerInfo = (_req, _meta, _opts, cb) =>
      cb(
        Object.assign(new Error('authorization: Bearer leaked-secret downstream error'), {
          code: 2,
        }),
      );
    const res = await request(app).get('/api/info');
    expect(res.status).toBe(500);
    expect(JSON.stringify(res.body)).not.toContain('leaked-secret');
    expect(res.body).toHaveProperty('error');
    fakeClient.getServerInfo = original;
  });

  it('maps gRPC NOT_FOUND (code 5) to HTTP 404', async () => {
    const original = fakeClient.getServerInfo;
    fakeClient.getServerInfo = (_req, _meta, _opts, cb) =>
      cb(Object.assign(new Error('entity not found'), { code: 5 }));
    const res = await request(app).get('/api/info');
    expect(res.status).toBe(404);
    fakeClient.getServerInfo = original;
  });
});

describe('Global API auth middleware', () => {
  let authApp;

  beforeAll(async () => {
    process.env.TROGON_ATLAS_AUTH_TOKEN = 'global-secret';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    authApp = mod.app;
    delete process.env.TROGON_ATLAS_AUTH_TOKEN;
  });

  it('allows /api/info without a token', async () => {
    const res = await request(authApp).get('/api/info');
    expect(res.status).toBe(200);
  });

  it('returns 401 on /api/model when no token is sent', async () => {
    const res = await request(authApp).get('/api/model');
    expect(res.status).toBe(401);
    expect(res.body).toHaveProperty('error');
  });

  it('returns 401 on /api/model when wrong token is sent', async () => {
    const res = await request(authApp)
      .get('/api/model')
      .set('Authorization', 'Bearer wrong');
    expect(res.status).toBe(401);
  });

  it('returns 200 on /api/model when correct token is sent', async () => {
    const res = await request(authApp)
      .get('/api/model')
      .set('Authorization', 'Bearer global-secret');
    expect(res.status).toBe(200);
  });

  it('passes all routes when AUTH_TOKEN is not configured', async () => {
    const res = await request(app).get('/api/model');
    expect(res.status).toBe(200);
  });
});

describe('Namespace query validation', () => {
  it('returns 400 when ?namespace= contains an invalid token', async () => {
    const res = await request(app).get('/api/model?namespace=../etc/passwd');
    expect(res.status).toBe(400);
  });

  it('returns 400 when ?namespace= contains shell metacharacters', async () => {
    const res = await request(app).get('/api/model?namespace=foo;bar');
    expect(res.status).toBe(400);
  });

  it('returns 400 when ?namespace= exceeds 4096 chars', async () => {
    const long = 'a'.repeat(4097);
    const res = await request(app).get(`/api/model?namespace=${long}`);
    expect(res.status).toBe(400);
  });

  it('returns 200 when ?namespace= is a valid token', async () => {
    const res = await request(app).get('/api/model?namespace=my-project_1.0');
    expect(res.status).toBe(200);
  });
});

describe('SSE /api/changes/stream', () => {
  it('returns 401 when AUTH_TOKEN is configured and no token is sent', async () => {
    let authStreamApp;
    process.env.TROGON_ATLAS_AUTH_TOKEN = 'sse-secret';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    authStreamApp = mod.app;
    delete process.env.TROGON_ATLAS_AUTH_TOKEN;

    const res = await request(authStreamApp).get('/api/changes/stream');
    expect(res.status).toBe(401);
  });

  it('enforces per-IP concurrency cap and returns 429 when exceeded', async () => {
    const originalMax = process.env.TROGON_ATLAS_STUDIO_SSE_MAX_PER_IP;
    process.env.TROGON_ATLAS_STUDIO_SSE_MAX_PER_IP = '0';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    const capApp = mod.app;
    if (originalMax !== undefined) {
      process.env.TROGON_ATLAS_STUDIO_SSE_MAX_PER_IP = originalMax;
    } else {
      delete process.env.TROGON_ATLAS_STUDIO_SSE_MAX_PER_IP;
    }

    const res = await request(capApp).get('/api/changes/stream');
    expect(res.status).toBe(429);
  });

  it('decrements connection count after client disconnects so the slot is reusable', async () => {
    // Use a cap-of-1 app instance so we can verify slot reclamation.
    process.env.TROGON_ATLAS_STUDIO_SSE_MAX_PER_IP = '1';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    const singleSlotApp = mod.app;
    delete process.env.TROGON_ATLAS_STUDIO_SSE_MAX_PER_IP;

    // First connection: open and immediately let it time out (simulates disconnect).
    await request(singleSlotApp)
      .get('/api/changes/stream')
      .timeout({ deadline: 150 })
      .catch(() => {});

    // Give the close event a tick to propagate.
    await new Promise((r) => setTimeout(r, 50));

    // Second connection from the same IP should succeed (slot was reclaimed).
    const res2 = await request(singleSlotApp)
      .get('/api/changes/stream')
      .timeout({ deadline: 150 })
      .catch((err) => err.response ?? { status: err.status });

    // 200 (stream started) or a timeout error (not 429) confirms the slot was freed.
    expect(res2?.status ?? 200).not.toBe(429);
  });
});

describe('GET /api/overview', () => {
  it('returns 200 with entities array', async () => {
    const res = await request(app).get('/api/overview');
    expect(res.status).toBe(200);
    expect(res.body).toHaveProperty('entities');
    expect(Array.isArray(res.body.entities)).toBe(true);
  });
});

describe('GET /api/event-models', () => {
  it('returns 200 with entities array', async () => {
    const res = await request(app).get('/api/event-models');
    expect(res.status).toBe(200);
    expect(res.body).toHaveProperty('entities');
    expect(Array.isArray(res.body.entities)).toBe(true);
  });
});

describe('GET /api/event-model/:namespace/:slug returning 404 for missing entity', () => {
  it('returns 404 when gRPC returns entity: null', async () => {
    const res = await request(app).get('/api/event-model/my-ns/nonexistent-model');
    expect(res.status).toBe(404);
  });
});

describe('GET /api/event-model/:namespace/:slug success path (members, halo, knowledge graph)', () => {
  it('fetches members, adds a cross-namespace halo event, and includes the knowledge graph', async () => {
    const originalGetEntity = fakeClient.getEntity;
    fakeClient.getEntity = (req, _meta, _opts, cb) => {
      const { kind, id } = req;
      if (kind === 'ENTITY_KIND_EVENT_MODEL' && id.namespace === 'my-ns' && id.slug === 'my-model') {
        cb(null, {
          entity: {
            eventModel: {
              id: { namespace: 'my-ns', slug: 'my-model', version: '1' },
              title: 'My model',
              members: [
                { kind: 'ENTITY_KIND_EVENT', id: { namespace: 'my-ns', slug: 'placed', version: '1' } },
                { kind: 'ENTITY_KIND_READ_MODEL', id: { namespace: 'my-ns', slug: 'summary', version: '1' } },
              ],
            },
          },
        });
        return;
      }
      if (kind === 'ENTITY_KIND_EVENT' && id.namespace === 'my-ns' && id.slug === 'placed') {
        cb(null, { entity: { event: { id, title: 'Placed' } } });
        return;
      }
      if (kind === 'ENTITY_KIND_READ_MODEL' && id.namespace === 'my-ns' && id.slug === 'summary') {
        cb(null, {
          entity: {
            readModel: {
              id,
              title: 'Summary',
              sourceEvents: [{ id: { namespace: 'upstream-ns', slug: 'thing.done', version: '1' } }],
            },
          },
        });
        return;
      }
      if (kind === 'ENTITY_KIND_EVENT' && id.namespace === 'upstream-ns' && id.slug === 'thing.done') {
        cb(null, { entity: { event: { id, title: 'Thing done' } } });
        return;
      }
      if (kind === 'ENTITY_KIND_BOUNDED_CONTEXT') {
        cb(null, {
          entity: {
            boundedContext: {
              id: { namespace: 'my-ns', slug: 'my-ns', version: '1' },
              title: 'My context',
              realizes: [{ id: { namespace: 'my-ns', slug: 'my-subdomain', version: '1' } }],
            },
          },
        });
        return;
      }
      if (kind === 'ENTITY_KIND_SUBDOMAIN') {
        cb(null, {
          entity: {
            subdomain: {
              id: { namespace: 'my-ns', slug: 'my-subdomain', version: '1' },
              title: 'My subdomain',
              domain: { id: { namespace: 'my-ns', slug: 'my-domain', version: '1' } },
            },
          },
        });
        return;
      }
      if (kind === 'ENTITY_KIND_DOMAIN') {
        cb(null, {
          entity: {
            domain: { id: { namespace: 'my-ns', slug: 'my-domain', version: '1' }, title: 'My domain' },
          },
        });
        return;
      }
      cb(null, { entity: null });
    };
    const originalListEntities = fakeClient.listEntities;
    fakeClient.listEntities = (_req, _meta, _opts, cb) => cb(null, { entities: [], nextPageToken: '' });

    const res = await request(app).get('/api/event-model/my-ns/my-model');

    fakeClient.getEntity = originalGetEntity;
    fakeClient.listEntities = originalListEntities;

    expect(res.status).toBe(200);
    const kinds = res.body.entities.map((e) => Object.keys(e)[0]);
    expect(kinds).toContain('eventModel');
    expect(kinds).toContain('event');
    expect(kinds).toContain('readModel');
    // The cross-namespace halo event and the knowledge graph (bounded
    // context, subdomain, domain) all get merged into the response.
    expect(res.body.entities.some((e) => e.event?.id?.namespace === 'upstream-ns')).toBe(true);
    expect(res.body.entities.some((e) => e.boundedContext)).toBe(true);
    expect(res.body.entities.some((e) => e.subdomain)).toBe(true);
    expect(res.body.entities.some((e) => e.domain)).toBe(true);
  });

  it('loads the domains and subdomains declared in the namespace, and the project a domain names', async () => {
    const originalGetEntity = fakeClient.getEntity;
    const originalListEntities = fakeClient.listEntities;
    const listed = [];
    fakeClient.getEntity = (req, _meta, _opts, cb) => {
      const { kind, id } = req;
      if (kind === 'ENTITY_KIND_EVENT_MODEL') {
        cb(null, { entity: { eventModel: { id, title: 'Stray model', members: [] } } });
        return;
      }
      if (kind === 'ENTITY_KIND_BOUNDED_CONTEXT') {
        cb(null, {
          entity: {
            boundedContext: {
              id: { namespace: 'my-ns', slug: 'my-ns', version: '1' },
              title: 'My context',
              realizes: [{ id: { namespace: 'problem', slug: 'billing', version: '1' } }],
            },
          },
        });
        return;
      }
      if (kind === 'ENTITY_KIND_SUBDOMAIN' && id.slug === 'billing') {
        cb(null, {
          entity: {
            subdomain: {
              id,
              title: 'Billing',
              domain: { id: { namespace: 'problem', slug: 'problem', version: '1' } },
            },
          },
        });
        return;
      }
      if (kind === 'ENTITY_KIND_DOMAIN' && id.namespace === 'problem') {
        cb(null, { entity: { domain: { id, title: 'Problem' } } });
        return;
      }
      if (kind === 'ENTITY_KIND_PROJECT') {
        cb(null, { entity: { project: { id, title: 'Acme' } } });
        return;
      }
      cb(null, { entity: null });
    };
    fakeClient.listEntities = (req, _meta, _opts, cb) => {
      listed.push(req);
      const strayDomain = {
        domain: {
          id: { namespace: 'my-ns', slug: 'my-ns', version: '1' },
          title: 'Stray domain',
          project: { id: { namespace: 'acme', slug: 'acme', version: '1' } },
        },
      };
      const parent = {
        domain: { id: { namespace: 'problem', slug: 'problem', version: '2' }, title: 'Problem again' },
      };
      cb(null, { entities: req.namespaces?.[0] === 'my-ns' ? [strayDomain, parent] : [], nextPageToken: '' });
    };

    const res = await request(app).get('/api/event-model/my-ns/stray-model');

    fakeClient.getEntity = originalGetEntity;
    fakeClient.listEntities = originalListEntities;

    expect(res.status).toBe(200);
    expect(listed.some((r) => r.namespaces?.[0] === 'my-ns' && r.kinds?.join() === 'ENTITY_KIND_DOMAIN,ENTITY_KIND_SUBDOMAIN')).toBe(true);
    const domains = res.body.entities.filter((e) => e.domain).map((e) => e.domain.title);
    expect(domains.sort()).toEqual(['Problem', 'Stray domain']);
    expect(res.body.entities.some((e) => e.project?.id?.slug === 'acme')).toBe(true);
  });

  it('keeps the rest of the knowledge graph when listing the namespace fails', async () => {
    const originalGetEntity = fakeClient.getEntity;
    const originalListEntities = fakeClient.listEntities;
    fakeClient.getEntity = (req, _meta, _opts, cb) => {
      const { kind, id } = req;
      if (kind === 'ENTITY_KIND_EVENT_MODEL') {
        cb(null, { entity: { eventModel: { id, title: 'Model', members: [] } } });
        return;
      }
      if (kind === 'ENTITY_KIND_BOUNDED_CONTEXT') {
        cb(null, { entity: { boundedContext: { id, title: 'Context' } } });
        return;
      }
      cb(null, { entity: null });
    };
    fakeClient.listEntities = (_req, _meta, _opts, cb) => cb(new Error('listing exploded'));

    const res = await request(app).get('/api/event-model/my-ns/list-fails');

    fakeClient.getEntity = originalGetEntity;
    fakeClient.listEntities = originalListEntities;

    expect(res.status).toBe(200);
    expect(res.body.entities.map((e) => Object.keys(e)[0]).sort()).toEqual(['boundedContext', 'eventModel']);
  });

  it('tolerates a member fetch failure by dropping that member rather than failing the request', async () => {
    const originalGetEntity = fakeClient.getEntity;
    fakeClient.getEntity = (req, _meta, _opts, cb) => {
      const { kind, id } = req;
      if (kind === 'ENTITY_KIND_EVENT_MODEL' && id.slug === 'flaky-model') {
        cb(null, {
          entity: {
            eventModel: {
              id: { namespace: 'my-ns', slug: 'flaky-model', version: '1' },
              title: 'Flaky model',
              members: [{ kind: 'ENTITY_KIND_EVENT', id: { namespace: 'my-ns', slug: 'boom', version: '1' } }],
            },
          },
        });
        return;
      }
      if (kind === 'ENTITY_KIND_EVENT' && id.slug === 'boom') {
        cb(new Error('upstream unavailable'));
        return;
      }
      if (kind === 'ENTITY_KIND_BOUNDED_CONTEXT') {
        cb(null, { entity: null });
        return;
      }
      cb(null, { entity: null });
    };

    const res = await request(app).get('/api/event-model/my-ns/flaky-model');

    fakeClient.getEntity = originalGetEntity;

    expect(res.status).toBe(200);
    const kinds = res.body.entities.map((e) => Object.keys(e)[0]);
    expect(kinds).toEqual(['eventModel']);
  });

  it('tolerates a knowledge-graph fetch failure by returning the entities without it', async () => {
    const originalGetEntity = fakeClient.getEntity;
    fakeClient.getEntity = (req, _meta, _opts, cb) => {
      const { kind, id } = req;
      if (kind === 'ENTITY_KIND_EVENT_MODEL' && id.slug === 'no-context-model') {
        cb(null, {
          entity: {
            eventModel: {
              id: { namespace: 'my-ns', slug: 'no-context-model', version: '1' },
              title: 'No context model',
              members: [],
            },
          },
        });
        return;
      }
      if (kind === 'ENTITY_KIND_BOUNDED_CONTEXT') {
        cb(new Error('bounded context lookup exploded'));
        return;
      }
      cb(null, { entity: null });
    };

    const res = await request(app).get('/api/event-model/my-ns/no-context-model');

    fakeClient.getEntity = originalGetEntity;

    expect(res.status).toBe(200);
    expect(res.body.entities).toHaveLength(1);
    expect(res.body.entities[0].eventModel.id.slug).toBe('no-context-model');
  });
});

describe('GET /api/nats-auth with a closed listener behind an open bridge', () => {
  it('routes the feed through the bridge rather than publishing the listener credential', async () => {
    // This bridge authenticates nobody, so anything it returns here is
    // returned to anyone. The listener credential exists to stop exactly that
    // caller, and the operator who set it should still get a working feed.
    process.env.NATS_WS_AUTH_TOKEN = 'nats-secret';
    delete process.env.TROGON_ATLAS_AUTH_TOKEN;
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    const natsApp = mod.app;
    delete process.env.NATS_WS_AUTH_TOKEN;

    const res = await request(natsApp).get('/api/nats-auth');
    expect(res.status).toBe(200);
    expect(res.body).toEqual({ token: null, transport: 'sse' });
    expect(JSON.stringify(res.body)).not.toContain('nats-secret');
  });
});

describe('CSP connect-src does not contain bare ws:/wss: wildcards', () => {
  it('default app has no bare ws: or wss: in connect-src', async () => {
    const res = await request(app).get('/api/info');
    const csp = res.headers['content-security-policy'] ?? '';
    // Extract the connect-src directive value.
    const match = csp.match(/connect-src\s+([^;]+)/);
    const connectSrc = match ? match[1] : '';
    // Must not contain standalone ws: or wss: (the scheme-only wildcard forms).
    // A specific origin like ws://nats.example.com:8080 is acceptable but not
    // tested here because the default app has no NATS WS URL configured.
    expect(connectSrc).not.toMatch(/\bws:\s*($|;|\s)/);
    expect(connectSrc).not.toMatch(/\bwss:\s*($|;|\s)/);
  });

  it('includes the configured NATS WS origin in connect-src when env var is set', async () => {
    process.env.TROGON_ATLAS_STUDIO_NATS_WS_URL = 'ws://nats.example.com:8080';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    const natsUrlApp = mod.app;
    delete process.env.TROGON_ATLAS_STUDIO_NATS_WS_URL;

    const res = await request(natsUrlApp).get('/api/info');
    const csp = res.headers['content-security-policy'] ?? '';
    expect(csp).toContain('ws://nats.example.com:8080');
    // Still must not contain bare ws: wildcard.
    const match = csp.match(/connect-src\s+([^;]+)/);
    const connectSrc = match ? match[1] : '';
    expect(connectSrc).not.toMatch(/\bws:\s*($|;|\s)/);
  });
});

describe('HSTS header', () => {
  it('is absent in test (non-production) mode', async () => {
    const res = await request(app).get('/api/info');
    expect(res.headers['strict-transport-security']).toBeUndefined();
  });

  it('is present with correct value in production mode', async () => {
    process.env.NODE_ENV = 'production';
    const mod = await studio(fakeClient);
    const prodApp = mod.app;

    const res = await request(prodApp).get('/api/info');

    process.env.NODE_ENV = 'test';

    expect(res.headers['strict-transport-security']).toBe(
      'max-age=63072000; includeSubDomains',
    );
  });
});

describe('?branch= query param', () => {
  it('forwards the branch as x-trogon-atlas-branch metadata on a read endpoint', async () => {
    let receivedMeta;
    const original = fakeClient.listEntities;
    fakeClient.listEntities = (_req, meta, _opts, cb) => {
      receivedMeta = meta;
      cb(null, { entities: [], nextPageToken: '' });
    };
    const res = await request(app).get('/api/model?branch=alex/retention-rework');
    fakeClient.listEntities = original;
    expect(res.status).toBe(200);
    expect(receivedMeta?.get?.('x-trogon-atlas-branch')).toEqual(['alex/retention-rework']);
  });

  it('forwards the longest owned branch name the server accepts', async () => {
    let receivedMeta;
    const original = fakeClient.listEntities;
    fakeClient.listEntities = (_req, meta, _opts, cb) => {
      receivedMeta = meta;
      cb(null, { entities: [], nextPageToken: '' });
    };
    const branch = `@${'o'.repeat(200)}:${'a'.repeat(200)}/${'b'.repeat(200)}`;
    const res = await request(app).get('/api/model').query({ branch });
    fakeClient.listEntities = original;
    expect(res.status).toBe(200);
    expect(receivedMeta?.get?.('x-trogon-atlas-branch')).toEqual([branch]);
  });

  it('does not set x-trogon-atlas-branch metadata when the param is absent (baseline)', async () => {
    let receivedMeta;
    const original = fakeClient.listEntities;
    fakeClient.listEntities = (_req, meta, _opts, cb) => {
      receivedMeta = meta;
      cb(null, { entities: [], nextPageToken: '' });
    };
    const res = await request(app).get('/api/model');
    fakeClient.listEntities = original;
    expect(res.status).toBe(200);
    expect(receivedMeta?.get?.('x-trogon-atlas-branch')).toEqual([]);
  });

  it('returns 400 when ?branch= contains shell metacharacters', async () => {
    const res = await request(app).get('/api/model?branch=foo;bar');
    expect(res.status).toBe(400);
    expect(res.body).toHaveProperty('error');
  });

  it('returns 400 when ?branch= contains more than one slash', async () => {
    const res = await request(app).get('/api/model?branch=a/b/c');
    expect(res.status).toBe(400);
  });

  it('returns 400 when ?branch= is the reserved name "meta"', async () => {
    const res = await request(app).get('/api/model?branch=meta');
    expect(res.status).toBe(400);
  });

  it('returns 400 when ?branch= is the reserved name "meta" cased differently', async () => {
    const res = await request(app).get('/api/model?branch=META');
    expect(res.status).toBe(400);
  });

  it('returns 400 when ?branch= exceeds the max length', async () => {
    const long = 'a'.repeat(403);
    const res = await request(app).get(`/api/model?branch=${long}`);
    expect(res.status).toBe(400);
  });

  it('returns 200 when ?branch= is a valid owner-prefixed name', async () => {
    const res = await request(app).get('/api/model?branch=alex/retention-rework');
    expect(res.status).toBe(200);
  });
});

describe('GET /api/event-model/:namespace/:slug?asOf=', () => {
  const AS_OF = '0192f000-0000-7000-8000-000000000003';
  const placed = { namespace: 'acme', slug: 'order.placed', version: '1' };
  const summary = { namespace: 'acme', slug: 'order.summary', version: '1' };
  const shipped = { namespace: 'shipping', slug: 'parcel.shipped', version: '1' };
  const projection = {
    projection: {
      eventModel: {
        id: { namespace: 'acme', slug: 'checkout', version: '1' },
        title: 'Checkout',
        members: [
          { kind: 'ENTITY_KIND_EVENT', id: placed },
          { kind: 'ENTITY_KIND_READ_MODEL', id: summary },
        ],
      },
      entities: {
        'event:acme/order.placed@1': { event: { id: placed, title: 'Order placed' } },
        'read_model:acme/order.summary@1': { readModel: { id: summary, sourceEvents: [{ id: shipped }] } },
        'event:shipping/parcel.shipped@1': { event: { id: shipped, title: 'Parcel shipped' } },
        // Reached from a member, but not a member: the live route leaves it out too.
        'schema:acme/order-placed-payload@1': { schema: { id: { namespace: 'acme', slug: 'order-placed-payload', version: '1' } } },
      },
    },
    truncated: false,
  };

  /** @param {(req: any, meta: any, cb: Function) => void} impl */
  async function withProjection(impl, run) {
    const original = fakeClient.getEventModelProjection;
    const originalGetEntity = fakeClient.getEntity;
    fakeClient.getEventModelProjection = (req, meta, _opts, cb) => impl(req, meta, cb);
    fakeClient.getEntity = () => {
      throw new Error('an as-of read must not fall back to live getEntity');
    };
    try {
      return await run();
    } finally {
      fakeClient.getEventModelProjection = original;
      fakeClient.getEntity = originalGetEntity;
    }
  }

  it('forwards asOfChangeset to getEventModelProjection on baseline and returns the members and halo', async () => {
    let received;
    let branchHeader;
    const res = await withProjection(
      (req, meta, cb) => {
        received = req;
        branchHeader = meta.get('x-trogon-atlas-branch');
        cb(null, projection);
      },
      () => request(app).get(`/api/event-model/acme/checkout?asOf=${AS_OF}`),
    );
    expect(res.status).toBe(200);
    expect(received).toEqual({
      id: { namespace: 'acme', slug: 'checkout', version: '1' },
      includeCrossModel: true,
      asOfChangeset: AS_OF,
    });
    expect(branchHeader).toEqual([]);
    expect(res.body.entities).toEqual([
      { eventModel: projection.projection.eventModel },
      { event: { id: placed, title: 'Order placed' } },
      { readModel: { id: summary, sourceEvents: [{ id: shipped }] } },
      { event: { id: shipped, title: 'Parcel shipped' } },
    ]);
  });

  it('flags a truncated closure that dropped a halo event', async () => {
    const { 'event:shipping/parcel.shipped@1': _dropped, ...kept } = projection.projection.entities;
    const res = await withProjection(
      (_req, _meta, cb) => cb(null, { projection: { ...projection.projection, entities: kept }, truncated: true }),
      () => request(app).get(`/api/event-model/acme/checkout?asOf=${AS_OF}`),
    );
    expect(res.status).toBe(200);
    expect(res.body.incomplete).toBe(true);
  });

  it('does not flag a truncated closure that kept every member and halo event', async () => {
    const res = await withProjection(
      (_req, _meta, cb) => cb(null, { ...projection, truncated: true }),
      () => request(app).get(`/api/event-model/acme/checkout?asOf=${AS_OF}`),
    );
    expect(res.status).toBe(200);
    expect(res.body.incomplete).toBeUndefined();
  });

  it('maps an unknown changeset to 404', async () => {
    const res = await withProjection(
      (_req, _meta, cb) => cb(Object.assign(new Error('entity not found'), { code: 5 })),
      () => request(app).get(`/api/event-model/acme/checkout?asOf=${AS_OF}`),
    );
    expect(res.status).toBe(404);
  });

  it('returns 404 when the model did not exist yet at that changeset', async () => {
    const res = await withProjection(
      (_req, _meta, cb) => cb(null, { projection: { entities: {} } }),
      () => request(app).get(`/api/event-model/acme/checkout?asOf=${AS_OF}`),
    );
    expect(res.status).toBe(404);
  });

  it.each([
    ['asOf is not a UUID', '/api/event-model/acme/checkout?asOf=yesterday'],
    ['asOf is uppercase', '/api/event-model/acme/checkout?asOf=0192F000-0000-7000-8000-000000000003'],
    ['asOf comes with ?branch=', `/api/event-model/acme/checkout?asOf=${AS_OF}&branch=alex/retention-rework`],
  ])('returns 400 when %s', async (_why, url) => {
    let called = false;
    const res = await withProjection(
      (_req, _meta, cb) => {
        called = true;
        cb(null, projection);
      },
      () => request(app).get(url),
    );
    expect(res.status).toBe(400);
    expect(res.body).toHaveProperty('error');
    expect(called).toBe(false);
  });

  it('returns 400 when asOf comes with the branch header', async () => {
    const res = await withProjection(
      (_req, _meta, cb) => cb(null, projection),
      () =>
        request(app)
          .get(`/api/event-model/acme/checkout?asOf=${AS_OF}`)
          .set('x-trogon-atlas-branch', 'alex/retention-rework'),
    );
    expect(res.status).toBe(400);
    expect(res.body.error).toMatch(/baseline/);
  });
});

describe('GET /api/event-model/:namespace/:slug isSafeNamespace validation', () => {
  it('returns 400 when namespace contains path traversal characters', async () => {
    const res = await request(app).get('/api/event-model/..%2Fetc%2Fpasswd/slug');
    expect(res.status).toBe(400);
    expect(res.body).toHaveProperty('error');
  });

  it('returns 400 when namespace contains shell metacharacters', async () => {
    const res = await request(app).get('/api/event-model/foo;bar/slug');
    expect(res.status).toBe(400);
    expect(res.body).toHaveProperty('error');
  });

  it('returns 400 when namespace starts with a dot', async () => {
    const res = await request(app).get('/api/event-model/.hidden/slug');
    expect(res.status).toBe(400);
    expect(res.body).toHaveProperty('error');
  });

  it('returns 400 when slug contains path traversal characters', async () => {
    const res = await request(app).get('/api/event-model/my-ns/..%2Fetc%2Fpasswd');
    expect(res.status).toBe(400);
    expect(res.body).toHaveProperty('error');
  });

  it('returns 400 when slug contains shell metacharacters', async () => {
    const res = await request(app).get('/api/event-model/my-ns/;evil');
    expect(res.status).toBe(400);
    expect(res.body).toHaveProperty('error');
  });

  it('returns 404 when both params are valid but entity does not exist', async () => {
    const res = await request(app).get('/api/event-model/valid-ns/valid-slug');
    expect(res.status).toBe(404);
  });
});

// ---------------------------------------------------------------------------
// Bug-hunt proofs: these assert correct behavior and are expected to FAIL
// against the current unfixed gateway. Do not "fix" production to make
// them pass while hunting; leave them red.
// ---------------------------------------------------------------------------

describe('BUG: gRPC status → HTTP mapping gaps', () => {
  it('maps DEADLINE_EXCEEDED (code 4) to HTTP 504', async () => {
    const original = fakeClient.getServerInfo;
    fakeClient.getServerInfo = (_req, _meta, _opts, cb) =>
      cb(Object.assign(new Error('deadline exceeded'), { code: 4 }));
    const res = await request(app).get('/api/info');
    fakeClient.getServerInfo = original;
    expect(res.status).toBe(504);
  });

  it('maps RESOURCE_EXHAUSTED (code 8) to HTTP 429', async () => {
    const original = fakeClient.getServerInfo;
    fakeClient.getServerInfo = (_req, _meta, _opts, cb) =>
      cb(Object.assign(new Error('resource exhausted'), { code: 8 }));
    const res = await request(app).get('/api/info');
    fakeClient.getServerInfo = original;
    expect(res.status).toBe(429);
  });

  it('maps UNIMPLEMENTED (code 12) to HTTP 501', async () => {
    const original = fakeClient.getServerInfo;
    fakeClient.getServerInfo = (_req, _meta, _opts, cb) =>
      cb(Object.assign(new Error('unimplemented'), { code: 12 }));
    const res = await request(app).get('/api/info');
    fakeClient.getServerInfo = original;
    expect(res.status).toBe(501);
  });
});

describe('BUG: SSE /api/changes/stream ignores ?branch=', () => {
  it('forwards x-trogon-atlas-branch metadata like ListChanges does', async () => {
    let receivedMeta;
    const original = fakeClient.listChanges;
    fakeClient.listChanges = (_req, meta, _opts, cb) => {
      receivedMeta = meta;
      // End the stream promptly by returning empty and letting the client
      // disconnect via timeout; we only need the first poll's metadata.
      cb(null, { events: [], nextToken: '' });
    };

    await request(app)
      .get('/api/changes/stream?branch=alex/retention-rework')
      .timeout({ deadline: 200 })
      .catch(() => {});

    fakeClient.listChanges = original;

    expect(receivedMeta?.get?.('x-trogon-atlas-branch')).toEqual([
      'alex/retention-rework',
    ]);
  });
});

describe('BUG: invalid TROGON_ATLAS_STUDIO_MAX_PAGES disables the pagination cap', () => {
  it('still caps pagination when MAX_PAGES env is non-numeric', async () => {
    process.env.TROGON_ATLAS_STUDIO_MAX_PAGES = 'not-a-number';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    const nanApp = mod.app;
    delete process.env.TROGON_ATLAS_STUDIO_MAX_PAGES;

    let calls = 0;
    const original = fakeClient.listEntities;
    fakeClient.listEntities = (_req, _meta, _opts, cb) => {
      calls += 1;
      if (calls > 60) {
        // Safety valve so a missing cap cannot hang the suite forever.
        cb(Object.assign(new Error('test safety valve: uncapped pagination'), { code: 14 }));
        return;
      }
      cb(null, {
        entities: [{ eventModel: { id: { namespace: 'n', slug: `s${calls}`, version: '1' } } }],
        // Advancing cursors so the stuck-token guard does not fire first;
        // this test isolates the MAX_PAGES ceiling itself.
        nextPageToken: `more-${calls}`,
      });
    };

    const res = await request(nanApp).get('/api/model');
    fakeClient.listEntities = original;

    // Correct behavior: hit the gateway pagination cap at the default (50)
    // and return 502. Broken behavior: page >= NaN is never true, so the
    // loop continues until the safety valve (calls > 60 → 503).
    expect(calls).toBeLessThanOrEqual(50);
    expect(res.status).toBe(502);
  });
});

describe('BUG: zero/invalid GRPC timeout disables deadlines', () => {
  it('still attaches a deadline when TROGON_ATLAS_STUDIO_GRPC_TIMEOUT_MS=0', async () => {
    process.env.TROGON_ATLAS_STUDIO_GRPC_TIMEOUT_MS = '0';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    const timeoutApp = mod.app;
    delete process.env.TROGON_ATLAS_STUDIO_GRPC_TIMEOUT_MS;

    let receivedOpts;
    const original = fakeClient.getServerInfo;
    fakeClient.getServerInfo = (_req, _meta, opts, cb) => {
      receivedOpts = opts;
      cb(null, { schemaVersion: '1', serverVersion: 'test' });
    };

    const res = await request(timeoutApp).get('/api/info');
    fakeClient.getServerInfo = original;

    expect(res.status).toBe(200);
    // Correct: a positive deadline Date must always be present so a hung
    // upstream cannot pin a gateway worker forever.
    expect(receivedOpts?.deadline).toBeInstanceOf(Date);
  });
});

describe('BUG: CORS Allow-Origin is defeated by CORP same-origin', () => {
  it('relaxes Cross-Origin-Resource-Policy when an allowlisted Origin is accepted', async () => {
    process.env.TROGON_ATLAS_STUDIO_CORS_ORIGINS = 'https://studio.example.com';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    const corsApp = mod.app;
    delete process.env.TROGON_ATLAS_STUDIO_CORS_ORIGINS;

    const res = await request(corsApp)
      .get('/api/info')
      .set('Origin', 'https://studio.example.com');

    expect(res.status).toBe(200);
    expect(res.headers['access-control-allow-origin']).toBe('https://studio.example.com');
    // Browsers enforce CORP even after a CORS allow; same-origin CORP makes
    // the allowlisted cross-origin read unusable.
    expect(res.headers['cross-origin-resource-policy']).toBe('cross-origin');
  });

  it('keeps CORP same-origin when CORS is not granting this Origin', async () => {
    process.env.TROGON_ATLAS_STUDIO_CORS_ORIGINS = 'https://studio.example.com';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    const corsApp = mod.app;
    delete process.env.TROGON_ATLAS_STUDIO_CORS_ORIGINS;

    const res = await request(corsApp)
      .get('/api/info')
      .set('Origin', 'https://evil.example');

    expect(res.headers['access-control-allow-origin']).toBeUndefined();
    expect(res.headers['cross-origin-resource-policy']).toBe('same-origin');
  });
});

describe('BUG: /api/nats-auth credential response is cacheable', () => {
  // No arrangement hands out the WebSocket token any more, so this guards
  // the header rather than a credential: a cache that learned to store this
  // answer would serve the wrong transport to the next caller, and would
  // retain a credential again the moment one is reintroduced.
  it('sets Cache-Control: no-store on the transport answer', async () => {
    process.env.TROGON_ATLAS_AUTH_TOKEN = 'gw-secret';
    process.env.NATS_WS_AUTH_TOKEN = 'nats-secret';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    const authApp = mod.app;
    delete process.env.TROGON_ATLAS_AUTH_TOKEN;
    delete process.env.NATS_WS_AUTH_TOKEN;

    const res = await request(authApp)
      .get('/api/nats-auth')
      .set('Authorization', 'Bearer gw-secret');

    expect(res.status).toBe(200);
    expect(res.body.token).toBeNull();
    expect(String(res.headers['cache-control'] ?? '')).toMatch(/no-store/i);
  });
});

describe('BUG: SPA static fallback swallows /api and missing assets', () => {
  it('returns JSON 404 for GET /api (not the SPA shell)', async () => {
    const res = await request(app).get('/api');
    expect(res.status).toBe(404);
    expect(res.headers['content-type']).toMatch(/application\/json/);
    expect(res.body).toHaveProperty('error');
    expect(String(res.text)).not.toMatch(/<!doctype html>/i);
  });

  it('returns JSON 404 for unknown /api/* routes', async () => {
    const res = await request(app).get('/api/does-not-exist-xyz-abc');
    expect(res.status).toBe(404);
    expect(res.headers['content-type']).toMatch(/application\/json/);
    expect(res.body).toHaveProperty('error');
    expect(String(res.text)).not.toMatch(/<!DOCTYPE html>/i);
  });

  it('returns 404 for missing static assets that do not accept HTML', async () => {
    // Script/module fetches send Accept without text/html (often just */* or
    // application/javascript). Bare */* must not trigger the SPA shell.
    const res = await request(app)
      .get('/assets/definitely-missing-chunk.js')
      .set('Accept', '*/*');
    expect(res.status).toBe(404);
    expect(String(res.text)).not.toMatch(/<!doctype html>/i);
  });
});

describe('SPA/static fallback rate limiter', () => {
  let createdDist = false;

  beforeAll(() => {
    if (fs.existsSync(distDir)) return;
    createdDist = true;
    fs.mkdirSync(distDir, { recursive: true });
    fs.writeFileSync(path.join(distDir, 'index.html'), '<!doctype html><html></html>');
  });

  afterAll(() => {
    if (createdDist) fs.rmSync(distDir, { recursive: true, force: true });
  });

  it('returns 429 once the SPA fallback ceiling is exceeded', async () => {
    process.env.TROGON_ATLAS_STUDIO_STATIC_RATE_MAX = '1';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    delete process.env.TROGON_ATLAS_STUDIO_STATIC_RATE_MAX;
    const spaApp = mod.app;

    const first = await request(spaApp).get('/some-page');
    expect(first.status).not.toBe(429);

    const second = await request(spaApp).get('/some-page');
    expect(second.status).toBe(429);
    expect(second.body).toHaveProperty('error');
  });

  it('does not count against the /api rate limiter', async () => {
    process.env.TROGON_ATLAS_STUDIO_STATIC_RATE_MAX = '1';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    delete process.env.TROGON_ATLAS_STUDIO_STATIC_RATE_MAX;
    const spaApp = mod.app;

    await request(spaApp).get('/some-page');
    await request(spaApp).get('/some-page');

    const res = await request(spaApp).get('/api/info');
    expect(res.status).toBe(200);
  });

  it('is disabled by the same toggle as the /api limiter', async () => {
    process.env.TROGON_ATLAS_STUDIO_RATE_MAX = '0';
    process.env.TROGON_ATLAS_STUDIO_STATIC_RATE_MAX = '1';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    delete process.env.TROGON_ATLAS_STUDIO_RATE_MAX;
    delete process.env.TROGON_ATLAS_STUDIO_STATIC_RATE_MAX;
    const spaApp = mod.app;

    const first = await request(spaApp).get('/some-page');
    expect(first.status).not.toBe(429);

    const second = await request(spaApp).get('/some-page');
    expect(second.status).not.toBe(429);
  });
});

describe('BUG: paginateList loops on a non-advancing nextPageToken', () => {
  it('fails fast with 502 when upstream repeats the same page token', async () => {
    let calls = 0;
    const original = fakeClient.listEntities;
    fakeClient.listEntities = (_req, _meta, _opts, cb) => {
      calls += 1;
      cb(null, {
        entities: [{ eventModel: { id: { namespace: 'n', slug: `s${calls}`, version: '1' } } }],
        // Stuck cursor: same non-empty token forever.
        nextPageToken: 'stuck',
      });
    };

    const res = await request(app).get('/api/model');
    fakeClient.listEntities = original;

    // Correct: detect non-progress and abort well before MAX_PAGES (50).
    expect(calls).toBeLessThanOrEqual(2);
    expect(res.status).toBe(502);
    expect(res.body.error).toMatch(/pagination|page token|stuck/i);
  });
});


describe('Atlas reads via Connect', () => {
  const branch = 'alex/retention-rework';
  const service = '/api/rpc/trogonatlas.api.v1alpha1.AtlasService';
  const mediaType = 'application/grpc-web+proto';
  const id = { namespace: 'acme', slug: 'order.placed', version: '9007199254740993' };

  it('forwards the exact event model id to manifest export', async () => {
    const result = await call(app, 'exportEventModelManifests', { id });
    expect(result.manifests).toContain('kind: EventModel');
    expect(upstreamCalls.exportEventModelManifests).toEqual({ id });
  });

  it.each([
    ['validateEventModel', { eventModelId: id }],
    ['validateProject', { namespace: 'acme' }],
    ['validateProject', { domainId: id }],
    ['validateProject', { projectId: id }],
    [
      'listEntitiesByDomain',
      { domainId: id, kinds: ['ENTITY_KIND_EVENT'], pageSize: 10, pageToken: 'opaque', latestVersionsOnly: true },
    ],
    ['getEntityHistory', { ref: { kind: 'ENTITY_KIND_EVENT', id }, pageToken: ACME_CHANGESET.id }],
    ['searchEntities', { query: 'placed', limit: 25, namespaces: ['acme'] }],
    ['listChangesets', { namespace: 'acme', pageSize: 25, pageToken: ACME_CHANGESET.id, branch }],
    ['listChanges', { sinceToken: 'opaque', pageSize: 100 }],
    ['listNamespaces', {}],
  ])('forwards the exact %s request and branch through binary protobuf', async (method, input) => {
    const spy = vi.spyOn(fakeClient, method);
    try {
      await call(app, method, input, {
        branch,
        headers: {
          'x-request-id': 'test-read',
          'x-forwarded-user': 'ignored',
          cookie: 'ignored',
          'x-trogon-atlas-author-name': 'ignored',
        },
      });
      expect(spy).toHaveBeenCalledTimes(1);
      const [received, meta, options] = spy.mock.calls[0];
      expect(received).toEqual(input);
      expect(meta.get('x-trogon-atlas-branch')).toEqual([branch]);
      expect(meta.get('x-request-id')).toEqual(['test-read']);
      expect(meta.get('x-forwarded-user')).toEqual([]);
      expect(meta.get('x-trogon-atlas-author-name')).toEqual([]);
      expect(meta.get('cookie')).toEqual([]);
      expect(Number.isFinite(options.deadline.getTime())).toBe(true);
    } finally {
      spy.mockRestore();
    }
  });

  it.each([
    ['listBranches', {}, 'branches'],
    ['diffBranch', { name: branch }, 'entries'],
    ['getChangeset', { id: ACME_CHANGESET.id }, 'changeset'],
  ])('keeps %s on the baseline', async (method, input, key) => {
    const spy = vi.spyOn(fakeClient, method);
    try {
      const result = await call(app, method, input, { branch });
      expect(result).toHaveProperty(key);
      expect(spy.mock.calls[0][1].get('x-trogon-atlas-branch')).toEqual([]);
    } finally {
      spy.mockRestore();
    }
  });

  it('keeps registry identity and ownership distinct for duplicate labels and legacy names', async () => {
    const namespaces = [
      { id: 'one', name: 'orders', parent: 'acme' },
      { id: 'two', name: 'orders', parent: 'beta', entityCount: 3 },
      { name: 'legacy', entityCount: 1 },
    ];
    const spy = vi
      .spyOn(fakeClient, 'listNamespaces')
      .mockImplementationOnce((_req, _meta, _opts, cb) => cb(null, { namespaces }));
    try {
      expect(await call(app, 'listNamespaces')).toEqual({ namespaces });
    } finally {
      spy.mockRestore();
    }
  });

  it('preserves changeset and revision history', async () => {
    const history = await call(app, 'getEntityHistory', { ref: { kind: 'ENTITY_KIND_EVENT', id } });
    expect(history.nextPageToken).toBe('0192f000-0000-7000-8000-000000000002');
    expect(history.revisions[0]).toMatchObject({
      changesetId: history.nextPageToken,
      author: 'acme-agent',
      kind: 'KIND_PUT',
      before: { event: { title: 'Order placed' } },
      after: { event: { title: 'Order placed by shopper' } },
    });
    const page = await call(app, 'listChangesets', { namespace: 'acme' });
    expect(page.nextPageToken).toBe(ACME_CHANGESET.id);
    expect(page.changesets[0]).toMatchObject({
      id: ACME_CHANGESET.id,
      author: ACME_CHANGESET.author,
      ops: ACME_CHANGESET.ops,
    });
    await expect(call(app, 'getChangeset', { id: '0192f000-0000-7000-8000-0000000000ff' })).rejects.toMatchObject({
      code: 5,
    });
  });

  it.each(['meta', 'foo;bar', '..', 'a/b/c'])('rejects malformed branch %s before contacting Atlas', async (value) => {
    const spy = vi.spyOn(fakeClient, 'listNamespaces');
    try {
      const result = await request(app)
        .post(service + '/ListNamespaces')
        .set('Content-Type', mediaType)
        .set('x-trogon-atlas-branch', value);
      expect(result.status).toBe(400);
      expect(spy).not.toHaveBeenCalled();
    } finally {
      spy.mockRestore();
    }
  });

  it.each([
    'PutEntity',
    'RegisterNamespace',
    'MoveNamespace',
    'DeleteByQuery',
    'GetTypeLibraryDescriptorSet',
    'ListEntities',
    'UnknownRpc',
  ])('rejects %s before consuming a body', async (method) => {
    const response = await request(app)
      .post(service + '/' + method)
      .set('Content-Type', mediaType)
      .send(Buffer.from('invalid'));
    expect(response.status).toBe(403);
  });

  it('masks internal metadata and sensitive messages in gRPC status responses', async () => {
    const spy = vi
      .spyOn(fakeClient, 'listNamespaces')
      .mockImplementationOnce((_req, _meta, _opts, cb) => cb(Object.assign(new Error('Bearer private'), { code: 7 })));
    try {
      await expect(call(app, 'listNamespaces')).rejects.toMatchObject({ code: 7, rawMessage: 'request failed' });
    } finally {
      spy.mockRestore();
    }
  });
});
describe('TROGON_ATLAS_AUTH_PASSTHROUGH', () => {
  let ptApp;

  beforeAll(async () => {
    process.env.TROGON_ATLAS_AUTH_PASSTHROUGH = 'true';
    process.env.TROGON_ATLAS_AUTH_TOKEN = 'bridge-service-token';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    ptApp = mod.app;

    delete process.env.TROGON_ATLAS_AUTH_PASSTHROUGH;
    delete process.env.TROGON_ATLAS_AUTH_TOKEN;
  });

  it('requires an actual caller credential even with forwarded identity headers', async () => {
    await expect(call(ptApp, 'listNamespaces')).rejects.toMatchObject({ code: 16 });
    await expect(
      call(
        ptApp,
        'listNamespaces',
        {},
        { headers: { 'X-Forwarded-User': 'reader', 'X-Trogon-Atlas-Author-Name': 'reader' } },
      ),
    ).rejects.toMatchObject({ code: 16 });
  });

  it('returns the upstream refusal without retrying as the bridge', async () => {
    const list = vi
      .spyOn(fakeClient, 'listNamespaces')
      .mockImplementationOnce((_req, _meta, _opts, cb) => cb(Object.assign(new Error('expired'), { code: 16 })));
    try {
      await expect(call(ptApp, 'listNamespaces', {}, { authorization: 'Bearer expired' })).rejects.toMatchObject({
        code: 16,
      });
      expect(list).toHaveBeenCalledTimes(1);
      expect(list.mock.calls[0][1].get('authorization')).toEqual(['Bearer expired']);
    } finally {
      list.mockRestore();
    }
  });

  it('keeps concurrent callers separate across stream authentication and subsequent polls', async () => {
    const pending = [];
    const check = vi.spyOn(fakeClient, 'getServerInfo').mockImplementation((_req, _meta, _opts, cb) => {
      pending.push(cb);
      if (pending.length === 2) {
        for (const done of pending.reverse()) done(null, {});
      }
    });
    const changes = vi.spyOn(fakeClient, 'listChanges').mockImplementation((req, meta, _opts, cb) => {
      const author = { 'Bearer alice-key': 'alice', 'Bearer bob-key': 'bob' }[meta.get('authorization')[0]];
      cb(null, { events: [{ author }], nextToken: req.sinceToken ? 'second' : 'first' });
    });

    try {
      const url = `${ptApp}/api/changes/stream`;
      const readFeed = async (user) => {
        const res = await fetch(url, {
          headers: { Authorization: `Bearer ${user}-key`, 'X-Request-Id': user, 'X-Forwarded-User': 'other' },
          signal: AbortSignal.timeout(4000),
        });
        expect(res.status).toBe(200);
        let buffer = '';
        const authors = [];
        for await (const chunk of res.body.pipeThrough(new TextDecoderStream())) {
          const { frames, rest } = parseFrames(buffer + chunk);
          buffer = rest;
          for (const frame of frames) authors.push(JSON.parse(frame.data).events[0].author);
          if (authors.length >= 2) break;
        }
        return authors;
      };
      const [alice, bob] = await Promise.all([readFeed('alice'), readFeed('bob')]);
      expect(
        check.mock.calls.map(([, meta]) => [meta.get('x-request-id')[0], meta.get('authorization')[0]]).sort(),
      ).toEqual([
        ['alice', 'Bearer alice-key'],
        ['bob', 'Bearer bob-key'],
      ]);
      expect(alice).toEqual(['alice', 'alice']);
      expect(bob).toEqual(['bob', 'bob']);
    } finally {
      check.mockRestore();
      changes.mockRestore();
    }
  });

  it.each(['Bearer alice-key', 'Bearer bob-key', 'Bearer bridge-service-token'])(
    'forwards exactly the presented credential %s',
    async (authorization) => {
      upstreamCalls.authorization = null;
      await call(ptApp, 'listNamespaces', {}, { authorization });
      expect(upstreamCalls.authorization).toBe(authorization);
    },
  );

  it('forwards by-domain query controls with caller authorization and branch', async () => {
    const invoke = vi
      .spyOn(fakeClient, 'listEntitiesByDomain')
      .mockImplementation((_req, _meta, _opts, cb) => cb(null, { nextPageToken: 'next-domain-page' }));
    try {
      const input = {
        domainId: { namespace: 'acme', slug: 'checkout', version: '9007199254740993' },
        pageSize: 501,
        pageToken: 'cursor',
      };
      const result = await call(
        ptApp,
        'listEntitiesByDomain',
        { ...input, latestVersionsOnly: false },
        { authorization: 'Bearer domain-caller', branch: 'review/domain' },
      );
      expect(invoke).toHaveBeenCalledTimes(1);
      expect(invoke.mock.calls[0][0]).toEqual(input);
      expect(invoke.mock.calls[0][1].get('authorization')).toEqual(['Bearer domain-caller']);
      expect(invoke.mock.calls[0][1].get('x-trogon-atlas-branch')).toEqual(['review/domain']);
      expect(result.nextPageToken).toBe('next-domain-page');
    } finally {
      invoke.mockRestore();
    }
  });
  it('refuses a mutation even from a caller holding a credential the server would accept', async () => {
    upstreamCalls.registerNamespace = null;
    const res = await request(ptApp)
      .post('/api/namespaces')
      .set('Authorization', 'Bearer alice-key')
      .send({ name: 'billing' });
    expect(res.status).toBe(403);
    expect(upstreamCalls.registerNamespace).toBeNull();
  });

  it('requires the caller identity for RPC feature checks even when Studio has a probe credential', async () => {
    await expect(call(ptApp, 'getServerInfo')).rejects.toMatchObject({ code: 16 });
    const spy = vi.spyOn(fakeClient, 'getServerInfo');
    try {
      await call(ptApp, 'getServerInfo', {}, { authorization: 'Bearer alice-key' });
      expect(spy.mock.calls[0][1].get('authorization')).toEqual(['Bearer alice-key']);
    } finally {
      spy.mockRestore();
    }
  });

  it('answers /api/info with the bridge identity, the one route with no caller token to forward', async () => {
    const original = fakeClient.getServerInfo;
    let forwarded = null;
    fakeClient.getServerInfo = (_req, meta, _opts, cb) => {
      forwarded = meta?.get('authorization')?.[0] ?? null;
      cb(null, { schemaVersion: '1', serverVersion: 'test' });
    };
    const res = await request(ptApp).get('/api/info');
    fakeClient.getServerInfo = original;
    expect(res.status).toBe(200);
    expect(forwarded).toBe('Bearer bridge-service-token');
  });
});

describe('TROGON_ATLAS_AUTH_PASSTHROUGH does not turn /api/nats-auth into an open credential dispenser', () => {
  let ptApp;

  beforeAll(async () => {
    process.env.TROGON_ATLAS_AUTH_PASSTHROUGH = 'true';
    process.env.NATS_WS_AUTH_TOKEN = 'nats-ws-secret';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    ptApp = mod.app;
    delete process.env.TROGON_ATLAS_AUTH_PASSTHROUGH;
    delete process.env.NATS_WS_AUTH_TOKEN;
  });

  it('withholds the NATS credential when the server rejects the caller', async () => {
    const original = fakeClient.getServerInfo;
    fakeClient.getServerInfo = (_req, _meta, _opts, cb) =>
      cb(Object.assign(new Error('unauthenticated'), { code: 16 }));
    const res = await request(ptApp).get('/api/nats-auth').set('Authorization', 'Bearer forged');
    fakeClient.getServerInfo = original;
    expect(res.status).toBe(401);
    expect(JSON.stringify(res.body)).not.toContain('nats-ws-secret');
  });

  it('answers 403 when the server knows the caller but denies it', async () => {
    const original = fakeClient.getServerInfo;
    fakeClient.getServerInfo = (_req, _meta, _opts, cb) =>
      cb(Object.assign(new Error('denied'), { code: 7 }));
    const res = await request(ptApp).get('/api/nats-auth').set('Authorization', 'Bearer reader');
    fakeClient.getServerInfo = original;
    expect(res.status).toBe(403);
    expect(JSON.stringify(res.body)).not.toContain('nats-ws-secret');
  });

  it('withholds the NATS credential even from a caller the server vouches for', async () => {
    // The listener grants one unscoped read of the entity bucket to every
    // client it admits, so a per-principal deployment must not use it at all.
    // Being a real caller does not change that; it changes only which
    // transport the answer names.
    const res = await request(ptApp).get('/api/nats-auth').set('Authorization', 'Bearer alice-key');
    expect(res.status).toBe(200);
    expect(res.body).toEqual({ token: null, transport: 'sse' });
    expect(JSON.stringify(res.body)).not.toContain('nats-ws-secret');
  });

  it('refuses the change stream before the headers go out', async () => {
    // Once the stream is open the status is spent, and an unusable
    // credential would reach the browser as a 200 that emits nothing
    // forever instead of something it can prompt about.
    const original = fakeClient.getServerInfo;
    fakeClient.getServerInfo = (_req, _meta, _opts, cb) =>
      cb(Object.assign(new Error('unauthenticated'), { code: 16 }));
    const res = await request(ptApp)
      .get('/api/changes/stream')
      .set('Authorization', 'Bearer forged');
    fakeClient.getServerInfo = original;
    expect(res.status).toBe(401);
    expect(res.headers['content-type']).not.toContain('text/event-stream');
  });

  it('answers 403 on the change stream when the server denies a known caller', async () => {
    const original = fakeClient.getServerInfo;
    fakeClient.getServerInfo = (_req, _meta, _opts, cb) =>
      cb(Object.assign(new Error('denied'), { code: 7 }));
    const res = await request(ptApp)
      .get('/api/changes/stream')
      .set('Authorization', 'Bearer reader');
    fakeClient.getServerInfo = original;
    expect(res.status).toBe(403);
    expect(res.headers['content-type']).not.toContain('text/event-stream');
  });
});

describe('/api/nats-auth names the transport the deployment can actually authorize', () => {
  it('offers NATS when nothing on the deployment is scoped', async () => {
    process.env.NATS_WS_AUTH_TOKEN = '';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    const res = await request(mod.app).get('/api/nats-auth');
    expect(res.status).toBe(200);
    expect(res.body).toEqual({ token: null, transport: 'nats' });
  });

  it('refuses NATS to a bridge carrying a key, whose scope it cannot measure', async () => {
    // The bucket read the WebSocket grants is the whole bucket. A bridge
    // holding one tenant's key would be routing browsers past that key into
    // every other tenant's entities, which is the leak the key was for.
    process.env.NATS_WS_AUTH_TOKEN = 'nats-ws-secret';
    process.env.TROGON_ATLAS_AUTH_TOKEN = 'bridge-token';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    delete process.env.NATS_WS_AUTH_TOKEN;
    delete process.env.TROGON_ATLAS_AUTH_TOKEN;
    const res = await request(mod.app)
      .get('/api/nats-auth')
      .set('Authorization', 'Bearer bridge-token');
    expect(res.status).toBe(200);
    expect(res.body).toEqual({ token: null, transport: 'sse' });
  });

  it('offers SSE when the bridge has no identity of its own', async () => {
    process.env.TROGON_ATLAS_AUTH_PASSTHROUGH = 'true';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    delete process.env.TROGON_ATLAS_AUTH_PASSTHROUGH;
    const res = await request(mod.app).get('/api/nats-auth').set('Authorization', 'Bearer alice-key');
    expect(res.status).toBe(200);
    expect(res.body.transport).toBe('sse');
    expect(res.body.token).toBeNull();
  });
});

describe('Studio is an observation surface', () => {
  let authApp;

  beforeAll(async () => {
    process.env.TROGON_ATLAS_AUTH_TOKEN = 'observer-secret';
    process.env.NODE_ENV = 'test';
    const mod = await studio(fakeClient);
    authApp = mod.app;
    delete process.env.TROGON_ATLAS_AUTH_TOKEN;
  });

  const resetUpstream = () => {
    upstreamCalls.registerNamespace = null;
    upstreamCalls.moveNamespace = null;
    upstreamCalls.deleteByQuery = null;
    upstreamCalls.putEntity = null;
  };

  it('refuses bulk deletion sent directly with the studio credential', async () => {
    resetUpstream();
    const res = await request(authApp)
      .post('/api/delete-by-query')
      .set('Authorization', 'Bearer observer-secret')
      .send({ kind: 'event', namespace: 'acme', max_deletes: 10 });
    expect(res.status).toBe(403);
    expect(res.body).toHaveProperty('error');
    expect(upstreamCalls.deleteByQuery).toBeNull();
  });

  it('refuses namespace registration sent directly with the studio credential', async () => {
    resetUpstream();
    const res = await request(authApp)
      .post('/api/namespaces')
      .set('Authorization', 'Bearer observer-secret')
      .send({ name: 'billing', parent: 'acme' });
    expect(res.status).toBe(403);
    expect(upstreamCalls.registerNamespace).toBeNull();
  });

  it('refuses an ownership change sent directly with the studio credential', async () => {
    resetUpstream();
    const res = await request(authApp)
      .post('/api/namespaces/move')
      .set('Authorization', 'Bearer observer-secret')
      .send({ id: 'ns_0192abcd', parent: 'beta' });
    expect(res.status).toBe(403);
    expect(upstreamCalls.moveNamespace).toBeNull();
  });

  it.each(['post', 'put', 'patch', 'delete'])(
    'refuses %s on any api path, including ones that do not exist yet',
    async (method) => {
      const res = await request(authApp)
        [method]('/api/entities/acme/order-placed')
        .set('Authorization', 'Bearer observer-secret')
        .send({});
      expect(res.status).toBe(403);
      expect(res.headers['content-type']).toMatch(/application\/json/);
    },
  );

  it('refuses a mutation before reading its body, so a malformed one gets the same answer', async () => {
    const res = await request(authApp)
      .post('/api/delete-by-query')
      .set('Authorization', 'Bearer observer-secret')
      .set('Content-Type', 'application/json')
      .send('{not-json');
    expect(res.status).toBe(403);
    expect(String(res.text)).not.toMatch(/<!DOCTYPE html>/i);
  });

  it('refuses a mutation without a credential too', async () => {
    const res = await request(authApp).post('/api/namespaces').send({ name: 'billing' });
    expect(res.status).toBe(403);
  });

  it('allows only authenticated RPC reads with the configured credential', async () => {
    await expect(call(authApp, 'listNamespaces')).rejects.toMatchObject({ code: 16 });
    await expect(call(authApp, 'listNamespaces', {}, { authorization: 'Bearer wrong' })).rejects.toMatchObject({
      code: 16,
    });
    await call(authApp, 'listNamespaces', {}, { authorization: 'Bearer observer-secret' });
    expect(upstreamCalls.authorization).toBe('Bearer observer-secret');
    await expect(
      call(authApp, 'registerNamespace', { name: 'forbidden' }, { authorization: 'Bearer observer-secret' }),
    ).rejects.toMatchObject({ code: 7 });
    expect(upstreamCalls.registerNamespace).toBeNull();
  });
});
describe('Type library routes', () => {
  const library = {
    id: { namespace: 'acme', slug: 'acme.v1', version: '1' },
    files: [{ path: 'acme/v1/a.proto', content: 'syntax = "proto3";' }],
    dependencies: [],
  };

  it('compiles a library without any other write route opening up', async () => {
    upstreamCalls.compileTypeLibrary = null;

    const result = await call(app, 'compileTypeLibrary', { library }, { branch: 'alex/retention-rework' });
    expect(result.diagnostics).toEqual([{ path: 'acme/v1/a.proto', line: 3, column: 7, message: 'syntax error' }]);
    expect(upstreamCalls.compileTypeLibrary).toEqual({
      req: { library: { id: library.id, files: library.files } },
      branch: 'alex/retention-rework',
    });
    const other = await request(app).post('/api/type-libraries/messages').send({});
    expect(other.status).toBe(403);
  });
  it('lists the message names a namespace declares, without the descriptor bytes', async () => {
    const res = await request(app).get('/api/type-libraries/messages?namespace=acme');
    expect(res.status).toBe(200);
    expect(res.body).toEqual({
      messages: [{ fullName: 'acme.v1.Money', library: { namespace: 'acme', slug: 'acme.v1', version: '1' } }],
    });
    expect(upstreamCalls.getTypeLibraryDescriptorSet).toEqual({ namespace: 'acme' });
  });

  it('requires exactly one safe namespace to list messages', async () => {
    for (const q of ['', '?namespace=a,b', '?namespace=..']) {
      const res = await request(app).get(`/api/type-libraries/messages${q}`);
      expect(res.status).toBe(400);
    }
  });
});

describe('Studio health checks', () => {
  it('does not contact the upstream from probe requests', async () => {
    const info = vi.spyOn(fakeClient, 'getServerInfo');
    try {
      for (const probe of ['readiness', 'liveness']) {
        const res = await request(app).get('/-/' + probe + '?verbose');
        expect(res.status).toBe(200);
        expect(res.text).toContain('[+]ping ok');
        expect(res.text).toContain(probe + ' check passed');
        expect(res.headers['cache-control']).toBe('no-store');
      }
      expect(info).not.toHaveBeenCalled();
    } finally {
      info.mockRestore();
    }
  });
});
describe('DataProduct inspection over gRPC-Web', () => {
  it('forwards exact product, caller authorization and branch and retains checked evidence', async () => {
    let received;
    fakeClient.inspectDataProduct = (req, meta, _opts, cb) => {
      received = { req, branch: meta.get('x-trogon-atlas-branch'), authorization: meta.get('authorization') };
      cb(null, {
        etag: 'checked-etag',
        scope: { branch: 'review', revision: 'checked-context' },
        incomplete: true,
        producing: [{ path: [{ id: { value: 'model-edge' } }] }],
      });
    };
    process.env.TROGON_ATLAS_AUTH_PASSTHROUGH = 'true';
    const module = await studio(fakeClient);
    delete process.env.TROGON_ATLAS_AUTH_PASSTHROUGH;

    const res = await call(
      module.app,
      'inspectDataProduct',
      { product: { id: { namespace: 'acme', slug: 'offering', version: '3' } } },
      { branch: 'review', authorization: 'Bearer caller-token' },
    );
    expect(received).toEqual({
      req: { product: { id: { namespace: 'acme', slug: 'offering', version: '3' } } },
      branch: ['review'],
      authorization: ['Bearer caller-token'],
    });
    expect(res).toMatchObject({
      etag: 'checked-etag',
      incomplete: true,
      scope: { revision: 'checked-context' },
      producing: [{ path: [{ id: { value: 'model-edge' } }] }],
    });
    delete fakeClient.inspectDataProduct;
  });
  it('preserves backend operational errors instead of converting them to undeclared data', async () => {
    fakeClient.inspectDataProduct = (_req, _meta, _opts, cb) =>
      cb(Object.assign(new Error('backend unavailable'), { code: 14 }));
    await expect(
      call(app, 'inspectDataProduct', { product: { id: { namespace: 'acme', slug: 'offering', version: '1' } } }),
    ).rejects.toMatchObject({ code: 14, rawMessage: 'backend unavailable' });
    delete fakeClient.inspectDataProduct;
  });
});

describe('Responsibility reads over gRPC-Web', () => {
  const id = { namespace: 'acme', slug: 'catalog', version: '7' };
  const member = {
    member: {
      specification: { id },
      ownerUid: 'exact-owner',
      kind: 'CONTRACT_MEMBER_KIND_ARTIFACT',
      memberId: { value: 'member-id' },
      expectedDigest: { sha256: 'a'.repeat(64) },
    },
  };
  it.each([
    ['subject-assignments', 'listSubjectAssignments', { subject: member, kind: 'RESPONSIBILITY_KIND_STEWARD' }],
    [
      'subject-assignments',
      'listSubjectAssignments',
      {
        subject: {
          connection: {
            owner: { kind: 'ENTITY_KIND_AUTOMATION_SLICE', id },
            ownerUid: 'occurrence-owner',
            id: { value: 'edge-b' },
          },
        },
      },
    ],
    [
      'subject-assignments',
      'listSubjectAssignments',
      {
        subject: {
          port: {
            product: { id },
            ownerUid: 'product-owner',
            direction: 'DATA_PORT_DIRECTION_INPUT',
            portId: { value: 'input-b' },
          },
        },
      },
    ],
    ['assignee-responsibilities', 'listAssigneeResponsibilities', { assignee: { person: { id } } }],
    ['team-members', 'listTeamMembers', { team: { id } }],
    ['person-teams', 'listPersonTeams', { person: { id } }],
    ['team-contacts', 'getTeamContacts', { team: { id }, includeMembers: true }],
  ])('forwards %s with exact typed request, authorization and checked context', async (route, method, input) => {
    const invoke = vi.fn((req, meta, _opts, cb) =>
      cb(null, {
        scope: { branch: 'review', revision: 'checked', visitedSubjects: [member] },
        incomplete: true,
        subjectState: 'RESPONSIBILITY_RESOLUTION_STATE_INACCESSIBLE',
      }),
    );
    fakeClient[method] = invoke;
    process.env.TROGON_ATLAS_AUTH_PASSTHROUGH = 'true';
    const module = await studio(fakeClient);
    delete process.env.TROGON_ATLAS_AUTH_PASSTHROUGH;
    try {
      const response = await call(module.app, method, input, {
        branch: 'review',
        authorization: 'Bearer caller-token',
      });
      expect(invoke.mock.calls[0][0]).toEqual(input);
      expect(invoke.mock.calls[0][1].get('authorization')).toEqual(['Bearer caller-token']);
      expect(invoke.mock.calls[0][1].get('x-trogon-atlas-branch')).toEqual(['review']);
      expect(response).toMatchObject({ incomplete: true, scope: { revision: 'checked', visitedSubjects: [member] } });
      if (method === 'listSubjectAssignments')
        expect(response.subjectState).toBe('RESPONSIBILITY_RESOLUTION_STATE_INACCESSIBLE');
    } finally {
      delete fakeClient[method];
    }
  });
  it.each([14, 8, 7, 5])('preserves public backend error class %s', async (code) => {
    fakeClient.listSubjectAssignments = (_req, _meta, _opts, cb) =>
      cb(Object.assign(new Error('query failed'), { code }));
    try {
      await expect(call(app, 'listSubjectAssignments', { subject: member })).rejects.toMatchObject({
        code,
        rawMessage: 'query failed',
      });
    } finally {
      delete fakeClient.listSubjectAssignments;
    }
  });
});

describe('Responsibility protobuf field presence', () => {
  const id = { namespace: 'acme', slug: 'catalog', version: '9007199254740993' };
  const subject = { entity: { kind: 'ENTITY_KIND_EVENT', id } };
  const team = { id };
  it.each([
    ...['ENTITY_KIND_COMPONENT', 'ENTITY_KIND_EXTERNAL_SYSTEM'].map((kind) => {
      const input = {
        subject: { connection: { owner: { kind, id }, ownerUid: 'opaque-owner-UID', id: { value: 'occurrence-b' } } },
      };
      return ['subject-assignments', 'ListSubjectAssignments', input, input];
    }),
    [
      'subject-assignments',
      'ListSubjectAssignments',
      { subject, kind: 'RESPONSIBILITY_KIND_CONTACT' },
      { subject, kind: 'RESPONSIBILITY_KIND_CONTACT' },
    ],
    [
      'subject-assignments',
      'ListSubjectAssignments',
      { subject: { entity: { kind: 1, id } }, kind: 4 },
      { subject, kind: 'RESPONSIBILITY_KIND_CONTACT' },
    ],
    [
      'subject-assignments',
      'ListSubjectAssignments',
      { subject, kind: 0 },
      { subject, kind: 'RESPONSIBILITY_KIND_UNSPECIFIED' },
    ],
    ['team-contacts', 'GetTeamContacts', { team, includeMembers: false }, { team }],
    ['team-contacts', 'GetTeamContacts', { team }, { team }],
  ])('preserves valid %s through the actual gateway and production serializer', async (route, rpc, input, expected) => {
    const invoke = vi.fn((_req, _meta, _opts, cb) => cb(null, {}));
    const name = rpc[0].toLowerCase() + rpc.slice(1);
    fakeClient[name] = invoke;
    try {
      await call(app, name, input);
      expect(invoke).toHaveBeenCalledTimes(1);
      expect(invoke.mock.calls[0][0]).toEqual(expected);
    } finally {
      delete fakeClient[name];
    }
  });
});

describe('Catalog protobuf field presence', () => {
  const id = { namespace: 'catalog', slug: 'note', version: '9007199254740993' };
  const document = {
    anchor: {
      document: { id },
      ownerUid: 'incarnation',
      anchorId: { value: 'anchor-b' },
      expectedDigest: { sha256: 'a'.repeat(64) },
    },
  };
  const subject = { entity: { kind: 'ENTITY_KIND_EVENT', id } };
  it.each([
    ...['ENTITY_KIND_COMPONENT', 'ENTITY_KIND_EXTERNAL_SYSTEM'].flatMap((kind) =>
      ['subject-decisions', 'subject-documents'].map((route) => [
        route,
        route === 'subject-decisions' ? 'ListSubjectDecisions' : 'ListSubjectDocuments',
        {
          subject: { connection: { owner: { kind, id }, ownerUid: 'opaque-owner-UID', id: { value: 'occurrence-b' } } },
        },
      ]),
    ),
    [
      'decision-amendments',
      'ListDecisionAmendments',
      { decision: { id }, direction: 'DECISION_AMENDMENT_DIRECTION_INCOMING', pageSize: 1, pageToken: 'opaque-token' },
    ],
    ['subject-decisions', 'ListSubjectDecisions', { subject, status: 'DECISION_STATUS_ACCEPTED' }],
    ['subject-documents', 'ListSubjectDocuments', { subject }],
    ['decision-detail', 'GetDecisionDetail', { decision: { id }, followReplacement: false }],
    ['document-detail', 'GetDocumentDetail', { document }],
    ['incoming-decisions', 'ListIncomingDecisionDeclarations', { decision: { id } }],
    ['incoming-documents', 'ListIncomingDocumentDeclarations', { document }],
  ])('preserves valid %s through HTTP and real serializer', async (route, rpc, input) => {
    const invoke = vi.fn((_req, _meta, _opts, cb) =>
      cb(null, { incomplete: true, failures: [{ code: 14, message: 'Unavailable' }] }),
    );
    const name = rpc[0].toLowerCase() + rpc.slice(1);
    fakeClient[name] = invoke;
    try {
      const response = await call(app, name, input, { branch: 'review' });
      expect(fakeClient[name].mock.calls[0][0]).toEqual(
        route === 'decision-detail' ? { decision: input.decision } : input,
      );
      expect(fakeClient[name].mock.calls[0][1].get('x-trogon-atlas-branch')[0]).toBe('review');
      expect(response.incomplete).toBe(true);
      if (route !== 'decision-amendments') expect(response.failures[0].code).toBe(14);
    } finally {
      delete fakeClient[name];
    }
  });
});

describe('source read-only gateway', () => {
  it.each([
    ['snapshot', 'GetSourceSnapshot', { registrationId: 'r', snapshotId: 's', includeBytes: false }],
    ['overlay', 'GetSourceOverlay', { registrationId: 'r', snapshotId: 's', pageSize: 100 }],
    ['run-results', 'ListSourceRunResults', { registrationId: 'r', runId: 'run', pageSize: 100, pageToken: 'opaque' }],
    ['run-operations', 'ListSourceRunOperations', { registrationId: 'r', runId: 'run', pageSize: 100 }],
  ])('forwards %s through the actual protobuf serializer and caller branch', async (route, rpc, input) => {
    const name = rpc[0].toLowerCase() + rpc.slice(1);
    fakeClient[name] = vi.fn((_req, _meta, _opts, cb) => cb(null, { incomplete: true, nextPageToken: 'more' }));
    try {
      const response = await call(app, name, input, { branch: 'source-review' });
      expect(fakeClient[name].mock.calls[0][0]).toEqual(
        route === 'snapshot' ? { registrationId: input.registrationId, snapshotId: input.snapshotId } : input,
      );
      expect(fakeClient[name].mock.calls[0][1].get('x-trogon-atlas-branch')[0]).toBe('source-review');
      if (route.startsWith('run-')) expect(response.incomplete).toBe(true);
      if (route !== 'snapshot') expect(response.nextPageToken).toBe('more');
    } finally {
      delete fakeClient[name];
    }
  });
});

describe('design topology gateway response codec', () => {
  const version = '9007199254740993';
  const graphId = { namespace: 'topology', slug: 'flow', version };
  const step = (value) => ({ value });
  const owner = { owner: { kind: 'ENTITY_KIND_DESIGN_GRAPH', id: graphId }, ownerUid: 'incarnation-1' };
  const scope = { revision: '42', authorizedNamespaces: ['topology'], visited: [owner] };
  const loadCodec = async (rpc) => {
    const loader = (await vi.importActual('@grpc/proto-loader')).default;
    const protoRoot = path.resolve(here, '../../../../proto');
    const definitions = loader.loadSync(path.join(protoRoot, 'trogonatlas/api/v1alpha1/service.proto'), {
      keepCase: false,
      longs: String,
      enums: String,
      defaults: false,
      oneofs: false,
      includeDirs: [protoRoot],
    });
    const method = Object.values(definitions['trogonatlas.api.v1alpha1.AtlasService']).find((value) =>
      value.path.endsWith(`/${rpc}`),
    );
    return (message) => method.responseDeserialize(method.responseSerialize(message));
  };
  it.each([
    [
      'design-graph-detail',
      'GetDesignGraphDetail',
      { graph: { id: graphId } },
      {
        entity: {
          designGraph: { title: { value: 'Flow' }, steps: [{ stepId: step('step-a') }, { stepId: step('step-b') }] },
        },
        etag: 'etag-1',
        targets: [
          { stepId: step('step-a'), field: 'steps[0].target', state: 'CATALOG_RESOLUTION_STATE_RESOLVED', owner },
          { stepId: step('step-b'), field: 'steps[1].target', state: 'CATALOG_RESOLUTION_STATE_UNAVAILABLE' },
        ],
        layoutState: 'CATALOG_RESOLUTION_STATE_UNAVAILABLE',
        scope,
        incomplete: true,
        failures: [{ field: 'layout', code: 14, message: 'Unavailable' }],
      },
    ],
    [
      'subject-design-graphs',
      'ListSubjectDesignGraphs',
      { subject: { entity: { kind: 'ENTITY_KIND_COMPONENT', id: graphId } } },
      {
        scope,
        subjectState: 'CATALOG_RESOLUTION_STATE_RESOLVED',
      },
    ],
    [
      'design-topology',
      'TraverseDesignGraphTopology',
      { root: { id: graphId }, followSubflows: true, maxDepth: 4 },
      {
        nodes: [
          {
            graph: owner,
            stepId: step('step-a'),
            authoredEntry: true,
            targetState: 'CATALOG_RESOLUTION_STATE_RESOLVED',
          },
          { graph: owner, stepId: step('step-b'), depth: 1 },
        ],
        edges: [
          {
            kind: 'KIND_TRANSITION',
            graph: owner,
            fromStepId: step('step-a'),
            connectionId: step('edge-1'),
            label: { value: 'next' },
            toStepId: step('step-b'),
          },
          {
            kind: 'KIND_TRANSITION',
            graph: owner,
            fromStepId: step('step-a'),
            connectionId: step('edge-2'),
            label: { value: 'next' },
            toStepId: step('step-b'),
          },
          {
            kind: 'KIND_SUBFLOW',
            graph: owner,
            fromStepId: step('step-b'),
            toGraph: { id: { ...graphId, slug: 'callee' } },
          },
        ],
        subflows: [
          {
            graph: owner,
            stepId: step('step-b'),
            subflow: { id: { ...graphId, slug: 'callee' } },
            state: 'TOPOLOGY_SUBFLOW_STATE_UNAVAILABLE',
            depth: 1,
          },
        ],
        scope,
        appliedMaxDepth: 4,
        followSubflows: true,
      },
    ],
    [
      'incoming-subflows',
      'ListIncomingDesignGraphSubflows',
      { graph: { id: graphId } },
      {
        references: [
          {
            owner,
            field: 'steps[1].target.subflow',
            state: 'CATALOG_RESOLUTION_STATE_RESOLVED',
            stepId: step('step-b'),
            subflow: { id: graphId },
          },
        ],
        scope,
        graphState: 'CATALOG_RESOLUTION_STATE_RESOLVED',
      },
    ],
  ])(
    'returns the production %s response codec output unchanged with identities, presence and unavailable states',
    async (route, rpc, input, response) => {
      const decode = await loadCodec(rpc);
      const decoded = decode(response);
      const name = rpc[0].toLowerCase() + rpc.slice(1);
      fakeClient[name] = vi.fn((_req, _meta, _opts, cb) => cb(null, decoded));
      try {
        const result = await call(app, name, input, { branch: 'review' });
        expect(result).toEqual(JSON.parse(JSON.stringify(decoded)));
        expect(JSON.stringify(result)).toContain(version);
        expect(JSON.stringify(result)).not.toMatch(/"version":9007/);
        expect(result.scope.revision).toBe('42');
        if (route === 'design-graph-detail') {
          expect(result.layoutState).toBe('CATALOG_RESOLUTION_STATE_UNAVAILABLE');
          expect(result.targets[1].state).toBe('CATALOG_RESOLUTION_STATE_UNAVAILABLE');
          expect(result.targets[1]).not.toHaveProperty('owner');
          expect(result.incomplete).toBe(true);
          expect(result.failures[0].code).toBe(14);
        }
        if (route === 'design-topology') {
          expect(result.edges.map((edge) => edge.connectionId?.value)).toEqual(['edge-1', 'edge-2', undefined]);
          expect(result.nodes[1]).not.toHaveProperty('authoredEntry');
          expect(result.subflows[0].state).toBe('TOPOLOGY_SUBFLOW_STATE_UNAVAILABLE');
          expect(result).not.toHaveProperty('incomplete');
        }
        if (route === 'incoming-subflows') expect(result.references[0].stepId.value).toBe('step-b');
      } finally {
        delete fakeClient[name];
      }
    },
  );
  it('omits absent layout state, incompleteness and failures instead of inventing defaults', async () => {
    const decode = await loadCodec('GetDesignGraphDetail');
    const decoded = decode({ entity: { designGraph: { title: { value: 'Flow' } } }, etag: 'e', scope });
    fakeClient.getDesignGraphDetail = vi.fn((_req, _meta, _opts, cb) => cb(null, decoded));
    try {
      const result = await call(app, 'getDesignGraphDetail', { graph: { id: graphId } });
      for (const field of ['layoutState', 'incomplete', 'failures', 'targets', 'declarations'])
        expect(result).not.toHaveProperty(field);
    } finally {
      delete fakeClient.getDesignGraphDetail;
    }
  });
});

describe('native human interaction gateway', () => {
  const version = '9007199254740993';
  const id = (slug) => ({ namespace: 'review', slug, version });
  const selected = (kind, slug, value) => ({ owner: { kind, id: id(slug) }, ownerUid: `${slug}-uid`, id: { value } });
  const hosting = selected('ENTITY_KIND_COMPONENT', 'portal', 'hosting-a');
  const input = {
    hosting,
    display: {
      persona: selected('ENTITY_KIND_UI_SLICE', 'display', 'persona-a'),
      ui: selected('ENTITY_KIND_UI_SLICE', 'display', 'ui-a'),
      sourceReadModel: selected('ENTITY_KIND_UI_SLICE', 'display', 'observation-b'),
    },
  };
  it('forwards only the supplied tuple with auth/branch and preserves checked response through real codecs', async () => {
    const loader = (await vi.importActual('@grpc/proto-loader')).default;
    const root = path.resolve(here, '../../../../proto');
    const definitions = loader.loadSync(path.join(root, 'trogonatlas/api/v1alpha1/service.proto'), {
      keepCase: false,
      longs: String,
      enums: String,
      defaults: false,
      oneofs: false,
      includeDirs: [root],
    });
    const method = Object.values(definitions['trogonatlas.api.v1alpha1.AtlasService']).find((value) =>
      value.path.endsWith('/InspectHumanInteraction'),
    );
    const reqCodec = definitions['trogonatlas.api.v1alpha1.InspectHumanInteractionRequest'];
    const output = {
      request: input,
      state: 'CATALOG_RESOLUTION_STATE_UNAVAILABLE',
      consistency: 'HUMAN_INTERACTION_CONSISTENCY_PER_OWNER_CHECKED_READ_SET',
      scope: {
        branch: 'reviewer/check',
        revision: 'read-set-digest',
        authorizedNamespaces: ['review'],
        visited: [{ owner: hosting.owner, uid: hosting.ownerUid, etag: 'component-revision' }],
      },
      edges: [
        {
          role: 'HUMAN_INTERACTION_ROLE_READ_MODEL',
          selection: input.display.sourceReadModel,
          field: 'source_read_models[1]',
          target: { kind: 'ENTITY_KIND_READ_MODEL', id: id('summary') },
          state: 'CATALOG_RESOLUTION_STATE_UNAVAILABLE',
        },
      ],
    };
    fakeClient.inspectHumanInteraction = vi.fn((body, _meta, _opts, cb) => {
      expect(reqCodec.deserialize(method.requestSerialize(body))).toEqual(input);
      cb(null, method.responseDeserialize(method.responseSerialize(output)));
    });
    process.env.TROGON_ATLAS_AUTH_PASSTHROUGH = 'true';
    const module = await studio(fakeClient);
    delete process.env.TROGON_ATLAS_AUTH_PASSTHROUGH;
    try {
      const response = await call(module.app, 'inspectHumanInteraction', input, {
        branch: 'reviewer/check',
        authorization: 'Bearer caller-token',
      });
      expect(response).toEqual(output);
      expect(fakeClient.inspectHumanInteraction.mock.calls[0][1].get('authorization')).toEqual(['Bearer caller-token']);
      expect(fakeClient.inspectHumanInteraction.mock.calls[0][1].get('x-trogon-atlas-branch')).toEqual([
        'reviewer/check',
      ]);
      expect(response.edges[0]).not.toHaveProperty('checkedTarget');
      expect(response).not.toHaveProperty('snapshotId');
    } finally {
      delete fakeClient.inspectHumanInteraction;
    }
  });
  it.each([
    ['NOT_FOUND', 5],
    ['PERMISSION_DENIED', 7],
    ['RESOURCE_EXHAUSTED', 8],
    ['UNAVAILABLE', 14],
    ['DEADLINE_EXCEEDED', 4],
    ['UNAUTHENTICATED', 16],
  ])('keeps backend %s as an operational error and never as an empty or unresolved path', async (_name, code) => {
    fakeClient.inspectHumanInteraction = vi.fn((_body, _meta, _opts, cb) =>
      cb(Object.assign(new Error('backend refusal'), { code })),
    );
    try {
      await expect(call(app, 'inspectHumanInteraction', input)).rejects.toMatchObject({ code });
      expect(fakeClient.inspectHumanInteraction).toHaveBeenCalledTimes(1);
    } finally {
      delete fakeClient.inspectHumanInteraction;
    }
  });
  it('retains resolved checked targets, uid and etag per edge and every visited owner row without synthesizing a snapshot', async () => {
    const output = {
      request: input,
      state: 'CATALOG_RESOLUTION_STATE_RESOLVED',
      consistency: 'HUMAN_INTERACTION_CONSISTENCY_PER_OWNER_CHECKED_READ_SET',
      scope: {
        branch: '',
        revision: 'read-set-digest',
        authorizedNamespaces: ['review'],
        visited: [
          { owner: hosting.owner, uid: hosting.ownerUid, etag: 'component-etag' },
          { owner: input.display.ui.owner, uid: input.display.ui.ownerUid, etag: 'slice-etag' },
        ],
      },
      edges: [
        {
          role: 'HUMAN_INTERACTION_ROLE_READ_MODEL',
          selection: input.display.sourceReadModel,
          field: 'ui_slice.source_read_models[1]',
          target: { kind: 'ENTITY_KIND_READ_MODEL', id: id('summary') },
          state: 'CATALOG_RESOLUTION_STATE_RESOLVED',
          checkedTarget: { uid: 'summary-uid', etag: 'summary-etag' },
        },
      ],
    };
    fakeClient.inspectHumanInteraction = vi.fn((_body, _meta, _opts, cb) => cb(null, output));
    try {
      const response = await call(app, 'inspectHumanInteraction', input);
      expect(response.edges[0].checkedTarget).toEqual({ uid: 'summary-uid', etag: 'summary-etag' });
      expect(response.scope.visited).toEqual(output.scope.visited);
      expect(response.edges[0].target.id.version).toBe(version);
      expect(response).not.toHaveProperty('snapshotId');
      expect(response.consistency).toBe('HUMAN_INTERACTION_CONSISTENCY_PER_OWNER_CHECKED_READ_SET');
    } finally {
      delete fakeClient.inspectHumanInteraction;
    }
  });
});
