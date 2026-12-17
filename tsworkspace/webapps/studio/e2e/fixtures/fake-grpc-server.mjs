// A minimal, hermetic stand-in for the trogon-atlas gRPC server. Loaded
// through the same `service.proto` bundle the real bridge (server/index.mjs)
// uses, so it is wire-compatible with the client the bridge constructs --
// but it never touches Docker, NATS, or the Rust server. This lets e2e
// specs boot the *real* bridge process (real Express app, real proto
// decoding, real HTTP, real shared/safe-namespace.mjs import) fronting a
// backend that returns deterministic fixture data instead of live/shared
// data.
//
// Only the RPCs the bridge actually calls (see server/index.mjs) are
// implemented. Anything else the studio might call falls through to
// `UNIMPLEMENTED`, which surfaces immediately as a loud gRPC error rather
// than a silent success -- if a spec needs a new RPC, add it here.

import path from 'node:path';
import { fileURLToPath } from 'node:url';
import grpc from '@grpc/grpc-js';
import protoLoader from '@grpc/proto-loader';
import { resolveProtoLayout } from '../../server/proto-paths.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PROTO_LAYOUT = resolveProtoLayout(
  path.resolve(__dirname, '../../../../../proto/trogonatlas/api/v1alpha1/service.proto'),
);
const PROTO_PATH = PROTO_LAYOUT.servicePath;
const PROTO_INCLUDES = PROTO_LAYOUT.includeDirs;
const DECISION_LOG_PROTO_PATH = PROTO_LAYOUT.decisionLogPath;

export const ORDER_MODEL_ID = { namespace: 'shop', slug: 'order-service', version: '1' };

export const ORDER_PLACED_EVENT = {
  event: {
    id: { namespace: 'shop', slug: 'order.placed', version: '1' },
    title: 'Order Placed',
    doc: 'Emitted once a shopper completes checkout.',
    swimlane: null,
    metadata: [],
  },
};

export const ORDER_EVENT_MODEL = {
  eventModel: {
    id: ORDER_MODEL_ID,
    title: 'Order Service',
    doc: 'Core order lifecycle model.',
    members: [{ kind: 'ENTITY_KIND_EVENT', id: ORDER_PLACED_EVENT.event.id }],
    metadata: [],
  },
};

// A single fixture branch, standing in for one that would be created
// through the CLI/gRPC CreateBranch RPC before the suite runs -- the studio
// bridge itself never exposes a create-branch HTTP route (see the comment
// on ListBranches in server/index.mjs: CreateBranch/ListBranches/DeleteBranch
// are exempt from branch-context resolution and the bridge only proxies the
// read side). Its diff has one entry so the conflict drawer has something
// to render.
export const FIXTURE_BRANCH = {
  name: 'e2e/smoke-fixture',
  doc: 'Throwaway branch for the Playwright smoke suite.',
  createdAt: '2026-01-01T00:00:00Z',
  deltaCount: 1,
};

// The registry the bridge's namespace picker and /namespaces page read.
// `shop` was adopted before the registry existed, so its id is its name;
// `legacy` holds entities but was never registered, which is the row the
// registry page flags.
export const FIXTURE_NAMESPACES = [
  { name: 'shop', entityCount: 2, id: 'shop', parent: '' },
  { name: 'legacy', entityCount: 1, id: '', parent: '' },
];

const DIFF_ENTRY = {
  ref: { kind: 'ENTITY_KIND_EVENT', id: ORDER_PLACED_EVENT.event.id },
  status: 'STATUS_CHANGED',
  base: ORDER_PLACED_EVENT,
  baseEtag: 'etag-1',
  ours: { event: { ...ORDER_PLACED_EVENT.event, doc: 'Edited on the branch.' } },
  theirs: ORDER_PLACED_EVENT,
  conflictFieldPaths: ['doc'],
};

function listEntities(call, callback) {
  const kinds = call.request.kinds ?? [];
  const namespaces = call.request.namespaces ?? [];
  const wantsEventModel = kinds.length === 0 || kinds.includes('ENTITY_KIND_EVENT_MODEL') || kinds.includes(12);
  if (!wantsEventModel) {
    callback(null, { entities: [], nextPageToken: '' });
    return;
  }
  // Honor ListEntitiesRequest.namespaces the same way the real server
  // does: empty = all; otherwise the fixture must match one of them.
  if (
    namespaces.length > 0 &&
    !namespaces.includes(ORDER_MODEL_ID.namespace)
  ) {
    callback(null, { entities: [], nextPageToken: '' });
    return;
  }
  callback(null, {
    entities: [ORDER_EVENT_MODEL],
    nextPageToken: '',
  });
}

function getEntity(call, callback) {
  const { kind, id } = call.request;
  const isEventModel = kind === 'ENTITY_KIND_EVENT_MODEL' || kind === 12;
  const isEvent = kind === 'ENTITY_KIND_EVENT' || kind === 1;
  if (isEventModel && id?.namespace === ORDER_MODEL_ID.namespace && id?.slug === ORDER_MODEL_ID.slug) {
    callback(null, { entity: ORDER_EVENT_MODEL });
    return;
  }
  if (isEvent && id?.slug === ORDER_PLACED_EVENT.event.id.slug) {
    callback(null, { entity: ORDER_PLACED_EVENT });
    return;
  }
  callback(null, { entity: null });
}

function listEntitiesByDomain(_call, callback) {
  callback(null, { entities: [] });
}

function listNamespaces(_call, callback) {
  callback(null, { namespaces: FIXTURE_NAMESPACES });
}

function listBranches(_call, callback) {
  callback(null, { branches: [FIXTURE_BRANCH] });
}

function diffBranch(call, callback) {
  if (call.request.name !== FIXTURE_BRANCH.name) {
    callback(null, { entries: [] });
    return;
  }
  callback(null, { entries: [DIFF_ENTRY] });
}

// One edit to the fixture event, so the Inspector's History tab has a
// before/after pair to render. Every other ref has no recorded history.
export const ORDER_PLACED_REVISION = {
  changesetId: '0192f000-0000-7000-8000-000000000001',
  author: 'acme-agent',
  at: '2026-01-02T00:00:00Z',
  rpc: 'PutEntity',
  branch: '',
  entity: { kind: 'ENTITY_KIND_EVENT', id: ORDER_PLACED_EVENT.event.id },
  kind: 'KIND_PUT',
  before: { event: { ...ORDER_PLACED_EVENT.event, doc: 'Emitted at checkout.' } },
  after: ORDER_PLACED_EVENT,
};

function getEntityHistory(call, callback) {
  const id = call.request.ref?.id;
  const matches = id?.namespace === ORDER_MODEL_ID.namespace && id?.slug === ORDER_PLACED_EVENT.event.id.slug;
  callback(null, { revisions: matches ? [ORDER_PLACED_REVISION] : [], nextPageToken: '' });
}

// The changeset behind ORDER_PLACED_REVISION, so the History panel and the
// Inspector's History tab describe the same edit.
export const ORDER_PLACED_CHANGESET = {
  id: ORDER_PLACED_REVISION.changesetId,
  author: ORDER_PLACED_REVISION.author,
  at: ORDER_PLACED_REVISION.at,
  message: 'put event shop/order.placed',
  branch: '',
  rpc: 'PutEntity',
  operationId: '',
  ops: [{ kind: 'KIND_PUT', entity: ORDER_PLACED_REVISION.entity }],
};

function listChangesets(call, callback) {
  const { namespace, branch } = call.request;
  const matches = (!namespace || namespace === ORDER_MODEL_ID.namespace) && !branch;
  callback(null, { changesets: matches ? [ORDER_PLACED_CHANGESET] : [], nextPageToken: '' });
}

function getChangeset(call, callback) {
  if (call.request.id === ORDER_PLACED_CHANGESET.id) {
    callback(null, { changeset: ORDER_PLACED_CHANGESET });
    return;
  }
  callback({ code: grpc.status.NOT_FOUND, details: 'entity not found' });
}

function listValidationRules(_call, callback) {
  callback(null, { rules: [] });
}

function listEntityKinds(_call, callback) {
  callback(null, { kinds: [] });
}

function searchEntities(_call, callback) {
  callback(null, { results: [] });
}

export const ORDER_MANIFESTS = `apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: EventModel
metadata:
  namespace: ${ORDER_MODEL_ID.namespace}
  name: ${ORDER_MODEL_ID.slug}
  version: 1
`;

function exportEventModelManifests(call, callback) {
  if (call.request.id?.slug !== ORDER_MODEL_ID.slug) {
    callback({ code: grpc.status.NOT_FOUND, details: 'event model not found' });
    return;
  }
  callback(null, { manifests: ORDER_MANIFESTS });
}

function validateEventModel(call, callback) {
  // Dedicated slug so contract tests can observe the `issues` field name
  // under defaults:false (empty repeated fields are omitted on the wire).
  const slug = call.request.eventModelId?.slug;
  if (slug === 'with-validation-issue') {
    callback(null, {
      issues: [{ code: 'E2E_SENTINEL', message: 'fixture sentinel', severity: 'SEVERITY_INFO' }],
    });
    return;
  }
  if (slug === ORDER_MODEL_ID.slug) {
    callback(null, {
      issues: [
        { severity: 'SEVERITY_ERROR', code: 'E2E_MISSING_SOURCE', message: 'Customer identifier needs a source.' },
        { severity: 'SEVERITY_WARNING', code: 'E2E_MISSING_DESCRIPTION', message: 'Explain the customer identifier.' },
        { severity: 'SEVERITY_INFO', code: 'E2E_SCHEMA_HINT', message: 'Declare the payload schema.' },
      ].map((issue) => ({
        ...issue,
        subject: { kind: 'ENTITY_KIND_EVENT', id: ORDER_PLACED_EVENT.event.id },
        subjectField: 'schema.fields.customer_id',
      })),
    });
    return;
  }
  callback(null, { issues: [] });
}

function validateProject(_call, callback) {
  callback(null, { reports: [], totalErrors: 0, totalWarnings: 0, totalInfo: 0 });
}

function listChanges(_call, callback) {
  callback(null, { events: [], nextToken: '' });
}

function deleteByQuery(call, callback) {
  // Proto: repeated Deleted deleted + int32 deleted_count. A bare number
  // in `deleted` is the wrong type and is stripped on the wire.
  const namespace = call.request.namespace;
  const slug = call.request.slug;
  if (namespace === ORDER_PLACED_EVENT.event.id.namespace && slug === ORDER_PLACED_EVENT.event.id.slug) {
    callback(null, {
      deleted: [
        {
          kind: 'ENTITY_KIND_EVENT',
          id: ORDER_PLACED_EVENT.event.id,
        },
      ],
      deletedCount: 1,
    });
    return;
  }
  callback(null, { deleted: [], deletedCount: 0 });
}

/** Reports a diagnostic for any file without a syntax line, so e2e can show both outcomes. */
function compileTypeLibrary(call, callback) {
  const files = call.request.library?.files ?? [];
  const diagnostics = files
    .filter((f) => !String(f.content ?? '').includes('syntax'))
    .map((f) => ({ path: f.path, line: 1, column: 1, message: 'expected syntax declaration' }));
  callback(null, { diagnostics, compatibilityViolations: [] });
}

function getTypeLibraryDescriptorSet(call, callback) {
  const messages =
    call.request.namespace === ORDER_MODEL_ID.namespace
      ? [{ fullName: 'shop.orders.v1.OrderPlaced', library: { namespace: 'shop', slug: 'shop.orders.v1', version: '1' } }]
      : [];
  callback(null, { fileDescriptorSet: Buffer.alloc(0), messages });
}

// The Inspector asks for a selected subject's decisions, documents and
// responsibility assignments. The fixture records none, so each query
// answers "resolved, nothing declared" and echoes the subject in the
// checked scope, the way the real server reports a subject it resolved.
function listSubjectDecisions(call, callback) {
  callback(null, {
    declarations: [],
    scope: { authorizedNamespaces: [ORDER_MODEL_ID.namespace], visitedSubjects: [call.request.subject] },
    incomplete: false,
    failures: [],
    subjectState: 'CATALOG_RESOLUTION_STATE_RESOLVED',
  });
}

function listSubjectDocuments(call, callback) {
  listSubjectDecisions(call, callback);
}

function listSubjectAssignments(call, callback) {
  callback(null, {
    assignments: [],
    scope: { authorizedNamespaces: [ORDER_MODEL_ID.namespace], visitedSubjects: [call.request.subject] },
    incomplete: false,
    subjectState: 'RESPONSIBILITY_RESOLUTION_STATE_RESOLVED',
  });
}

function unimplemented(_call, callback) {
  callback({ code: grpc.status.UNIMPLEMENTED, message: 'not implemented in the e2e fixture server' });
}

/**
 * Starts the fixture gRPC server on an OS-assigned loopback port.
 * @returns {Promise<{ url: string; stop: () => Promise<void> }>}
 */
export async function startFakeGrpcServer() {
  const definition = protoLoader.loadSync([PROTO_PATH, DECISION_LOG_PROTO_PATH], {
    keepCase: false,
    longs: String,
    enums: String,
    defaults: false,
    oneofs: false,
    includeDirs: PROTO_INCLUDES,
  });
  const loaded = /** @type {any} */ (grpc.loadPackageDefinition(definition));
  const pkg = loaded.trogonatlas.api.v1alpha1;
  const adr = loaded.trogonatlas.api.adr.v1alpha1;

  const server = new grpc.Server();
  server.addService(adr.DecisionLogService.service, {
    listDecisionLogs: (_call, callback) => callback(null, { logs: [] }),
    listDecisionRecords: (_call, callback) => callback(null, { records: [] }),
    getDecisionRecord: (_call, callback) => callback({ code: grpc.status.NOT_FOUND, details: 'decision record not found' }),
  });
  server.addService(pkg.AtlasService.service, {
    getServerInfo: (_call, callback) => callback(null, {
      schemaVersion: 'trogonatlas.api.v1alpha1',
      serverVersion: 'e2e-fixture',
      contractRevision: 35,
      minClientContractRevision: 35,
    }),
    listEntities,
    getEntity,
    listEntitiesByDomain,
    listNamespaces,
    listBranches,
    diffBranch,
    getEntityHistory,
    listChangesets,
    getChangeset,
    listValidationRules,
    listEntityKinds,
    searchEntities,
    validateEventModel,
    validateProject,
    exportEventModelManifests,
    listChanges,
    deleteByQuery,
    compileTypeLibrary,
    getTypeLibraryDescriptorSet,
    listSubjectDecisions,
    listSubjectDocuments,
    listSubjectAssignments,
    createBranch: unimplemented,
    deleteBranch: unimplemented,
    mergeBranch: unimplemented,
    updateBranch: unimplemented,
    resolveBranchEntry: unimplemented,
    inferDataFlow: unimplemented,
    checkInformationCompleteness: unimplemented,
  });

  const port = await new Promise((resolve, reject) => {
    server.bindAsync('127.0.0.1:0', grpc.ServerCredentials.createInsecure(), (err, boundPort) => {
      if (err) reject(err);
      else resolve(boundPort);
    });
  });

  return {
    url: `http://127.0.0.1:${port}`,
    stop: () =>
      new Promise((resolve) => {
        server.tryShutdown(() => resolve());
      }),
  };
}
