import { Code, ConnectError, type CallOptions } from '@connectrpc/connect';
import type { Message } from '@bufbuild/protobuf';
import type { HumanInteractionRequest, HumanInteractionResponse } from '@/lib/human-interaction';
import type { CatalogInspection, CatalogSubject, DocumentSelection } from '@/lib/decision-document';
import { authHeaders, onUnauthenticated } from '@/lib/credential';
import type {
  GetDecisionRecordResponse,
  ListDecisionLogsResponse,
  ListDecisionRecordsResponse,
} from '@/lib/decision-log';
import type { EntityId } from '@/lib/model';
import type { OntologyQuery, OntologyReport } from '@/lib/ontology-explorer';
import type {
  GlossaryComparison,
  GlossaryDocumentRef,
  GlossaryIndex,
  GlossaryRefresh,
  GlossarySelection,
  GlossarySources,
  GlossaryTermDetail,
  GlossaryTermRef,
} from '@/lib/glossary';
import type {
  AssigneeResponsibilitiesRequest,
  DirectoryRef,
  ResponsibilityAssignments,
  ResponsibilityContacts,
  ResponsibilityMemberships,
  SubjectAssignmentsRequest,
} from '@/lib/responsibility';
import { activeSnapshot, notInSnapshot, snapshotResponse } from '@/lib/snapshot';

// Hard ceiling on every browser → gateway request. Long-running RPCs are
// expected to stream (SSE / NATS WS); a 30 s wall clock for a single JSON
// fetch covers the slowest expected listEntities sweep with margin.
const DEFAULT_TIMEOUT_MS = 30_000;

export interface FetchOptions {
  signal?: AbortSignal;
  timeoutMs?: number;
  /** Sent as gRPC metadata, and as a query parameter on composite board reads. */
  branch?: string;
}

export interface ChangesFetchOptions extends FetchOptions {
  /** ListChanges page size. Defaults to 100. */
  pageSize?: number;
}

function withBranchParam(url: string, branch: string | undefined): string {
  if (!branch) return url;
  const [base, query] = url.split('?');
  const params = new URLSearchParams(query ?? '');
  params.set('branch', branch);
  return `${base}?${params.toString()}`;
}

function branchHeaders(branch: string | undefined): Record<string, string> {
  return branch ? { 'x-trogon-atlas-branch': branch } : {};
}

/** Thrown on a 401 so callers can tell "wrong key" from "backend is down". */
export class UnauthenticatedError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'UnauthenticatedError';
  }
}

/**
 * Thrown by `getJson` for a non-OK response other than 401. Carries the HTTP
 * status so a page can tell "this server lacks the feature" (501) and "no such
 * item" (404) from a backend that is merely failing.
 */
export class ApiStatusError extends Error {
  readonly status: number;
  constructor(message: string, status: number) {
    super(message);
    this.name = 'ApiStatusError';
    this.status = status;
  }
}

type UnauthenticatedListener = (message: string) => void;
const unauthenticatedListeners = new Set<UnauthenticatedListener>();

/**
 * Notified whenever the bridge refuses the credential we sent. Lives here
 * rather than in each page because any request can be the one that finds out,
 * and every one of them should raise the same prompt.
 */
export function subscribeUnauthenticated(listener: UnauthenticatedListener): () => void {
  unauthenticatedListeners.add(listener);
  return () => {
    unauthenticatedListeners.delete(listener);
  };
}

/**
 * Raise the same prompt for a refusal that did not arrive through
 * `fetchJson`. The realtime stream reads its own response, so it never
 * passes through the check below, and a browser whose key stopped working
 * would otherwise see a feed that is quietly empty rather than a prompt.
 */
export function reportUnauthenticated(message: string): void {
  onUnauthenticated();
  // oxlint-disable-next-line unicorn/no-useless-spread -- snapshot current listeners so late (un)registrations during dispatch don't affect this pass
  for (const listener of [...unauthenticatedListeners]) listener(message);
}

function rejectIfUnauthenticated(res: Response, message: string): void {
  if (res.status !== 401) return;
  reportUnauthenticated(message);
  throw new UnauthenticatedError(message);
}

async function readErrorMessage(res: Response): Promise<string> {
  const text = await res.text().catch(() => '');
  if (text) {
    try {
      const body = JSON.parse(text) as { error?: unknown; message?: unknown };
      if (typeof body.error === 'string' && body.error.length > 0) return body.error;
      if (typeof body.message === 'string' && body.message.length > 0) return body.message;
      // Parsed JSON without a usable message: fall back to status line.
    } catch {
      // Not JSON: use the raw body text.
      const trimmed = text.trim();
      if (trimmed.length > 0) return trimmed.slice(0, 500);
    }
  }
  return `${res.status} ${res.statusText}`;
}

function isTimeoutAbort(timeoutSignal: AbortSignal, callerSignal: AbortSignal | undefined): boolean {
  return timeoutSignal.aborted && !callerSignal?.aborted;
}

async function getJson<T>(url: string, opts: FetchOptions = {}): Promise<T> {
  const snapshot = activeSnapshot();
  if (snapshot) return snapshotResponse(snapshot, url) as T;
  // Compose the caller's signal (if any) with our internal timeout so an
  // unmount-during-fetch cancels the network call, not just the rendered
  // state. Native AbortSignal.any is widely supported but not universal yet,
  // so fall back to a manual relay when missing.
  const timeoutMs = opts.timeoutMs ?? DEFAULT_TIMEOUT_MS;
  const timeoutCtrl = new AbortController();
  const timer =
    timeoutMs > 0 ? window.setTimeout(() => timeoutCtrl.abort(new Error('request timed out')), timeoutMs) : null;
  const signal = combineSignals([opts.signal, timeoutCtrl.signal]);
  try {
    const res = await fetch(withBranchParam(url, opts.branch), {
      signal,
      headers: { ...branchHeaders(opts.branch), ...authHeaders() },
    });
    if (!res.ok) {
      const message = await readErrorMessage(res);
      rejectIfUnauthenticated(res, message);
      throw new ApiStatusError(message, res.status);
    }
    return (await res.json()) as T;
  } catch (e) {
    // Browser fetch rejects timeouts as AbortError and drops the abort
    // reason, which callers then treat as "unmounted / cancelled" and
    // silently ignore. Re-throw a plain Error so the timeout message
    // survives ModelShell/Sidebar AbortError filters.
    if (isTimeoutAbort(timeoutCtrl.signal, opts.signal)) {
      throw new Error('request timed out');
    }
    throw e;
  } finally {
    if (timer != null) window.clearTimeout(timer);
  }
}

type Rpc = typeof import('./rpc');

async function call<T>(invoke: (rpc: Rpc, options: CallOptions) => Promise<T>, opts: FetchOptions = {}): Promise<T> {
  if (activeSnapshot()) throw notInSnapshot('Atlas RPC');
  const rpc = await import('./rpc');
  try {
    return await invoke(rpc, {
      headers: { ...authHeaders(), ...branchHeaders(opts.branch) },
      signal: opts.signal,
      timeoutMs: opts.timeoutMs ?? DEFAULT_TIMEOUT_MS,
    });
  } catch (error) {
    if (!(error instanceof ConnectError)) throw error;
    if (error.code === Code.Unauthenticated) {
      reportUnauthenticated(error.rawMessage);
      throw new UnauthenticatedError(error.rawMessage);
    }
    if (error.code === Code.Canceled && opts.signal?.aborted) throw new DOMException('Request canceled', 'AbortError');
    if (error.code === Code.DeadlineExceeded) throw new Error('request timed out');
    const status: Partial<Record<Code, number>> = {
      [Code.InvalidArgument]: 400,
      [Code.NotFound]: 404,
      [Code.PermissionDenied]: 403,
      [Code.ResourceExhausted]: 429,
      [Code.Unimplemented]: 501,
      [Code.Unavailable]: 503,
      [Code.Aborted]: 409,
      [Code.AlreadyExists]: 409,
      [Code.FailedPrecondition]: 412,
      [Code.DataLoss]: 502,
    };
    throw new ApiStatusError(error.rawMessage, status[error.code] ?? 500);
  }
}

function view<T>(invoke: (rpc: Rpc, options: CallOptions) => Promise<Message>, opts?: FetchOptions): Promise<T> {
  return call(async (rpc, options) => rpc.studioView(await invoke(rpc, options)) as T, opts);
}

interface AbortSignalWithAny {
  any(signals: AbortSignal[]): AbortSignal;
}

function hasAbortSignalAny(s: typeof AbortSignal): s is typeof AbortSignal & AbortSignalWithAny {
  return typeof (s as Partial<AbortSignalWithAny>).any === 'function';
}

function combineSignals(signals: (AbortSignal | undefined)[]): AbortSignal {
  const active = signals.filter((s): s is AbortSignal => Boolean(s));
  if (active.length === 0) return new AbortController().signal;
  if (active.length === 1) return active[0];
  if (hasAbortSignalAny(AbortSignal)) return AbortSignal.any(active);
  const ctrl = new AbortController();
  for (const s of active) {
    if (s.aborted) ctrl.abort(s.reason);
    else s.addEventListener('abort', () => ctrl.abort(s.reason), { once: true });
  }
  return ctrl.signal;
}

export interface ServerInfo {
  contractRevision?: number;
  schemaVersion?: string;
  serverVersion?: string;
  features?: Record<string, boolean>;
}

export interface WireEntityEnvelope {
  kind?: string;
  [key: string]: unknown;
}

export interface SearchHit {
  entity?: WireEntityEnvelope;
  score?: number;
  excerpt?: string;
}

export interface ChangesPage {
  events?: { kind?: string; entity?: unknown; at?: string; token?: string }[];
  nextToken?: string;
}

export interface BranchInfo {
  name: string;
  doc: string;
  createdAt: string;
  deltaCount: number;
}

export interface EntityRefWire {
  kind?: string;
  id?: { namespace?: string; slug?: string; version?: string };
}

export interface BranchDiffEntry {
  ref: EntityRefWire | null;
  status: string;
  base: WireEntityEnvelope | null;
  baseEtag: string;
  ours: WireEntityEnvelope | null;
  theirs: WireEntityEnvelope | null;
  conflictFieldPaths: string[];
}

/** One write to one entity, as GetEntityHistory records it. `before` is null on create, `after` on delete. */
export interface EntityRevision {
  changesetId: string;
  author: string;
  at: string;
  rpc: string;
  branch: string;
  kind: string;
  before: WireEntityEnvelope | null;
  after: WireEntityEnvelope | null;
}

export interface EntityHistoryPage {
  revisions: EntityRevision[];
  /** Empty when there are no older revisions. */
  nextPageToken: string;
}

/** One entity a changeset wrote. `kind` is the wire op kind (`KIND_PUT` / `KIND_DELETED`). */
export interface ChangesetOpView {
  kind: string;
  /** `entity.kind` is the wire `ENTITY_KIND_*` name. */
  entity: { kind: string; namespace: string; slug: string; version: string };
}

/** One mutation RPC's worth of writes, as ListChangesets records it. `branch` is empty on baseline. */
export interface ChangesetView {
  id: string;
  author: string;
  at: string;
  message: string;
  branch: string;
  rpc: string;
  ops: ChangesetOpView[];
}

export interface ChangesetsPage {
  changesets: ChangesetView[];
  /** Empty when there are no older changesets. */
  nextPageToken: string;
}

export interface ValidateProjectScope {
  projectNamespace?: string;
  projectSlug?: string;
  projectVersion?: string;
  domainNamespace?: string;
  domainSlug?: string;
  domainVersion?: string;
  /** Every EventModel in this namespace, whether or not a Domain claims it. */
  namespace?: string;
}

function buildQuery(params: Record<string, string | number | undefined>): string {
  const sp = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value === undefined || value === '') continue;
    sp.set(key, String(value));
  }
  const qs = sp.toString();
  return qs ? `?${qs}` : '';
}

// `info` deliberately never takes a `branch`: it reports server/schema
// version, which is identical regardless of branch. Everything else does:
// `search` was once excluded on the strength of a proto comment saying the
// server ignored branch metadata, which stopped being true once search grew
// a per-branch index. Omitting the branch made a search during a branch preview answer from baseline, which
// reads as the branch having lost the entity that was just added to it.
export interface NamespaceRegistryRow {
  /** The NamespaceId entity keys are built from. Empty when unregistered. */
  id: string;
  name: string;
  /** OwnerId. Empty means the namespace has no owner recorded. */
  parent: string;
  entityCount: number;
  registered: boolean;
}

export interface ProtoSourceFile {
  path: string;
  content: string;
}

export interface TypeLibraryWire {
  id: EntityId;
  files: ProtoSourceFile[];
  dependencies: { id: EntityId }[];
}

export interface TypeLibraryDiagnostic {
  path?: string;
  line?: number;
  column?: number;
  message?: string;
}

export interface CompileTypeLibraryResult {
  diagnostics?: TypeLibraryDiagnostic[];
  compatibilityViolations?: { message?: string }[];
}

/** An event model as `trogon-atlas apply` manifests. Empty fields are omitted on the wire. */
export interface BoardManifests {
  /** The board and everything it reaches in its own namespace, as multi-document YAML. */
  manifests?: string;
  /** Entities in other namespaces the board references directly. */
  externalManifests?: string;
  skipped?: { entity?: EntityRefWire; reason?: string }[];
  truncated?: boolean;
}

/** The paths a board page reads. A snapshot records its responses under these keys. */
export const boardPaths = {
  info: () => '/api/info',
  eventModel: (namespace: string, slug: string) =>
    `/api/event-model/${encodeURIComponent(namespace)}/${encodeURIComponent(slug)}`,
  validate: (id: { namespace: string; slug: string; version?: string }) =>
    `/api/validate${buildQuery({ namespace: id.namespace, slug: id.slug, version: id.version })}`,
};

export const api = {
  info: (opts?: Omit<FetchOptions, 'branch'>) => getJson<ServerInfo>(boardPaths.info(), opts),
  namespaces: (opts?: FetchOptions) =>
    call(async ({ atlasClient }, options) => {
      const { namespaces } = await atlasClient.listNamespaces({}, options);
      const counts = new Map<string, number>();
      for (const { name } of namespaces) counts.set(name, (counts.get(name) ?? 0) + 1);
      const labels = Object.fromEntries(
        namespaces.map(({ id, name, parent }) => [
          id || name,
          (counts.get(name) ?? 0) > 1 && parent ? `${name} (${parent})` : name || id,
        ]),
      );
      return { namespaces: Object.keys(labels).sort(), labels };
    }, opts),
  namespaceRegistry: (opts?: FetchOptions) =>
    call(
      async ({ atlasClient }, options) => {
        const { namespaces } = await atlasClient.listNamespaces({}, options);
        return {
          namespaces: namespaces
            .map(({ id, name, parent, entityCount }) => ({ id, name, parent, entityCount, registered: !!id }))
            .sort((a, b) => a.name.localeCompare(b.name) || a.parent.localeCompare(b.parent)),
        };
      },
      { ...opts, branch: undefined },
    ),
  model: (namespaces?: string[], opts?: FetchOptions) =>
    getJson<{ entities: WireEntityEnvelope[] }>(
      namespaces && namespaces.length > 0
        ? `/api/model?namespace=${encodeURIComponent(namespaces.join(','))}`
        : '/api/model',
      opts,
    ),
  search: (query: string, namespaces?: string[], opts?: FetchOptions) =>
    view<{ results?: SearchHit[] }>(
      ({ atlasClient }, o) => atlasClient.searchEntities({ query, namespaces, limit: 25 }, o),
      opts,
    ),
  changes: (sinceToken: string, opts?: ChangesFetchOptions) =>
    view<ChangesPage>(
      ({ atlasClient }, o) =>
        atlasClient.listChanges({ sinceToken, pageSize: Math.min(opts?.pageSize || 100, 500) }, o),
      opts,
    ),
  overview: (opts?: FetchOptions) => getJson<{ entities: WireEntityEnvelope[] }>('/api/overview', opts),
  eventModels: (opts?: FetchOptions) => getJson<{ entities: WireEntityEnvelope[] }>('/api/event-models', opts),
  /** `asOf` reads the board right after that baseline changeset; it cannot be combined with `branch`. */
  /** `incomplete` marks an as-of board whose rewound closure was clipped before every member and halo event. */
  eventModel: (namespace: string, slug: string, opts?: FetchOptions & { asOf?: string }) =>
    getJson<{ entities: WireEntityEnvelope[]; incomplete?: boolean }>(
      `${boardPaths.eventModel(namespace, slug)}${buildQuery({ asOf: opts?.asOf })}`,
      opts,
    ),
  branches: (opts?: Omit<FetchOptions, 'branch'>) =>
    call(async ({ atlasClient }, o) => {
      const { branches } = await atlasClient.listBranches({}, o);
      return {
        branches: branches.map(({ name, doc, createdAt, deltaCount }) => ({
          name,
          doc,
          createdAt,
          deltaCount: Number(deltaCount),
        })),
      };
    }, opts),
  branchDiff: async (name: string, opts?: Omit<FetchOptions, 'branch'>) => {
    const { entries = [] } = await view<{ entries?: Partial<BranchDiffEntry>[] }>(
      ({ atlasClient }, o) => atlasClient.diffBranch({ name }, o),
      opts,
    );
    return {
      entries: entries.map((row) => ({
        ref: null,
        status: 'STATUS_UNSPECIFIED',
        base: null,
        baseEtag: '',
        ours: null,
        theirs: null,
        conflictFieldPaths: [],
        ...row,
      })),
    };
  },
  entityHistory: async (
    { kind, version = '1', ...id }: { kind: string; namespace: string; slug: string; version?: string },
    pageToken?: string,
    opts?: FetchOptions,
  ): Promise<EntityHistoryPage> => {
    const wire = kind.startsWith('ENTITY_KIND_')
      ? kind
      : 'ENTITY_KIND_' + kind.replace(/[A-Z]/g, (letter) => '_' + letter).toUpperCase();
    const { revisions = [], nextPageToken = '' } = await view<EntityHistoryPage>(
      ({ atlasClient, AtlasService, rpcInput }, o) =>
        atlasClient.getEntityHistory(
          rpcInput(AtlasService.method.getEntityHistory, { ref: { kind: wire, id: { ...id, version } }, pageToken }),
          o,
        ),
      opts,
    );
    return {
      revisions: revisions.map((row) => ({
        ...row,
        branch: row.branch ?? '',
        before: row.before ?? null,
        after: row.after ?? null,
        author: row.author ?? '',
        rpc: row.rpc ?? '',
        kind: row.kind ?? 'KIND_UNSPECIFIED',
      })),
      nextPageToken,
    };
  },
  changesets: async (namespace: string, pageToken?: string, opts?: FetchOptions): Promise<ChangesetsPage> => {
    const { changesets = [], nextPageToken = '' } = await view<{ changesets?: WireChange[]; nextPageToken?: string }>(
      ({ atlasClient }, o) => atlasClient.listChangesets({ namespace, pageToken, branch: opts?.branch }, o),
      opts,
    );
    return { changesets: changesets.map(changeView), nextPageToken };
  },
  changeset: async (id: string, opts?: Omit<FetchOptions, 'branch'>) => {
    const { changeset } = await view<{ changeset?: WireChange }>(
      ({ atlasClient }, o) => atlasClient.getChangeset({ id }, o),
      opts,
    );
    return { changeset: changeset ? changeView(changeset) : null };
  },
  validate: async (id: { namespace: string; slug: string; version?: string }, opts?: FetchOptions) => {
    const snapshot = activeSnapshot();
    if (snapshot) return snapshotResponse(snapshot, boardPaths.validate(id)) as { issues?: unknown[] };
    return view<{ issues?: unknown[] }>(
      ({ atlasClient }, o) =>
        atlasClient.validateEventModel({ eventModelId: { ...id, version: BigInt(id.version ?? 1) } }, o),
      opts,
    );
  },
  manifests: (namespace: string, slug: string, opts?: FetchOptions) =>
    view<BoardManifests>(
      ({ atlasClient }, o) => atlasClient.exportEventModelManifests({ id: { namespace, slug, version: 1n } }, o),
      opts,
    ),
  compileTypeLibrary: (library: TypeLibraryWire, opts?: FetchOptions) =>
    view<CompileTypeLibraryResult>(
      ({ atlasClient, AtlasService, rpcInput }, o) =>
        atlasClient.compileTypeLibrary(rpcInput(AtlasService.method.compileTypeLibrary, { library }), o),
      opts,
    ),
  validateProject: (scope: ValidateProjectScope, opts?: FetchOptions) => {
    const input = scope.namespace
      ? { namespace: scope.namespace }
      : scope.projectNamespace
        ? {
            projectId: {
              namespace: scope.projectNamespace,
              slug: scope.projectSlug,
              version: scope.projectVersion ?? '1',
            },
          }
        : {
            domainId: { namespace: scope.domainNamespace, slug: scope.domainSlug, version: scope.domainVersion ?? '1' },
          };
    return view<{ reports?: unknown[]; totalErrors?: number; totalWarnings?: number; totalInfo?: number }>(
      ({ atlasClient, AtlasService, rpcInput }, o) =>
        atlasClient.validateProject(rpcInput(AtlasService.method.validateProject, input), o),
      opts,
    );
  },
};

type WireChange = Omit<ChangesetView, 'ops'> & { ops?: { kind: string; entity: { kind: string; id: EntityId } }[] };
function changeView({
  id,
  author = '',
  at = '',
  message = '',
  branch = '',
  rpc = '',
  ops = [],
}: WireChange): ChangesetView {
  return {
    id,
    author,
    at,
    message,
    branch,
    rpc,
    ops: ops.map(({ kind, entity }) => ({ kind, entity: { kind: entity.kind, ...entity.id } })),
  };
}

export interface DataProductPortState {
  port?: { portId?: { value?: string }; direction?: string };
  data?: string;
  contract?: string;
  lineage?: string;
  access?: { declaration?: Record<string, unknown>; state?: string; provider?: string }[];
  incomplete?: boolean;
}

export interface DataProductInspection {
  product?: Record<string, unknown>;
  etag?: string;
  scope?: { branch?: string; revision?: string; authorizedNamespaces?: string[]; visited?: unknown[] };
  ports?: DataProductPortState[];
  emissions?: unknown[];
  producing?: unknown[];
  incomplete?: boolean;
  offering?: string;
}

export function inspectDataProduct(id: EntityId, opts: FetchOptions = {}): Promise<DataProductInspection> {
  return view(
    ({ atlasClient }, o) =>
      atlasClient.inspectDataProduct({ product: { id: { ...id, version: BigInt(id.version) } } }, o),
    opts,
  );
}

export function listSubjectAssignments(request: SubjectAssignmentsRequest, opts: FetchOptions = {}) {
  return view<ResponsibilityAssignments>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.listSubjectAssignments(rpcInput(AtlasService.method.listSubjectAssignments, request), o),
    opts,
  );
}
export function listAssigneeResponsibilities(request: AssigneeResponsibilitiesRequest, opts: FetchOptions = {}) {
  return view<ResponsibilityAssignments>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.listAssigneeResponsibilities(rpcInput(AtlasService.method.listAssigneeResponsibilities, request), o),
    opts,
  );
}
export function listTeamMembers(team: DirectoryRef, opts: FetchOptions = {}) {
  return view<ResponsibilityMemberships>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.listTeamMembers(rpcInput(AtlasService.method.listTeamMembers, { team }), o),
    opts,
  );
}
export function listPersonTeams(person: DirectoryRef, opts: FetchOptions = {}) {
  return view<ResponsibilityMemberships>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.listPersonTeams(rpcInput(AtlasService.method.listPersonTeams, { person }), o),
    opts,
  );
}
export function getTeamContacts(team: DirectoryRef, includeMembers = false, opts: FetchOptions = {}) {
  return view<ResponsibilityContacts>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.getTeamContacts(rpcInput(AtlasService.method.getTeamContacts, { team, includeMembers }), o),
    opts,
  );
}

export function exploreVocabularies(request: OntologyQuery, opts: FetchOptions = {}): Promise<OntologyReport> {
  return view(async ({ atlasClient, AtlasService, rpcInput }, o) => {
    if (!(await atlasClient.getServerInfo({}, o)).features?.exploreVocabularies) {
      throw new ApiStatusError('This Atlas server does not support vocabulary exploration.', 501);
    }
    return atlasClient.exploreVocabularies(rpcInput(AtlasService.method.exploreVocabularies, request), o);
  }, opts);
}

export function listGlossaryEntries(
  request: { selection: GlossarySelection; pageSize?: number; pageToken?: string; exactLabel?: string },
  opts: FetchOptions = {},
): Promise<GlossaryIndex> {
  return view(async ({ atlasClient, AtlasService, rpcInput }, o) => {
    if (request.exactLabel !== undefined && (await atlasClient.getServerInfo({}, o)).contractRevision < 30) {
      throw new ApiStatusError('Exact label search requires Atlas contract revision 30 or newer.', 409);
    }
    return atlasClient.listGlossaryEntries(rpcInput(AtlasService.method.listGlossaryEntries, request), o);
  }, opts);
}
export function getGlossaryTerm(
  request: { term: GlossaryTermRef },
  opts: FetchOptions = {},
): Promise<GlossaryTermDetail> {
  return view(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.getGlossaryTerm(rpcInput(AtlasService.method.getGlossaryTerm, request), o),
    opts,
  );
}
export function inspectGlossarySources(
  request: { documents: readonly GlossaryDocumentRef[] },
  opts: FetchOptions = {},
): Promise<GlossarySources> {
  return view(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.inspectGlossarySources(rpcInput(AtlasService.method.inspectGlossarySources, request), o),
    opts,
  );
}
export function compareGlossaries(
  request: { left: GlossarySelection; right: GlossarySelection },
  opts: FetchOptions = {},
): Promise<GlossaryComparison> {
  return view(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.compareGlossaries(rpcInput(AtlasService.method.compareGlossaries, request), o),
    opts,
  );
}
export function inspectGlossaryRefresh(
  request: { selection: GlossarySelection; documents: readonly GlossaryDocumentRef[]; generationRevision: string },
  opts: FetchOptions = {},
): Promise<GlossaryRefresh> {
  return view(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.inspectGlossaryRefresh(rpcInput(AtlasService.method.inspectGlossaryRefresh, request), o),
    opts,
  );
}
export function getGlossaryUsage(
  request: { kind: string; id: EntityId },
  opts: FetchOptions = {},
): Promise<{ entity?: WireEntityEnvelope; etag?: string }> {
  return view(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.getEntity(rpcInput(AtlasService.method.getEntity, request), o),
    opts,
  );
}
export function listSubjectDecisions(subject: CatalogSubject, status?: string, opts: FetchOptions = {}) {
  return view<CatalogInspection>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.listSubjectDecisions(
        rpcInput(AtlasService.method.listSubjectDecisions, { subject, ...(status === undefined ? {} : { status }) }),
        o,
      ),
    opts,
  );
}
export function listSubjectDocuments(subject: CatalogSubject, opts: FetchOptions = {}) {
  return view<CatalogInspection>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.listSubjectDocuments(rpcInput(AtlasService.method.listSubjectDocuments, { subject }), o),
    opts,
  );
}
export function listDecisionAmendments(
  decision: { id: EntityId },
  direction: 'DECISION_AMENDMENT_DIRECTION_OUTGOING' | 'DECISION_AMENDMENT_DIRECTION_INCOMING',
  pageToken = '',
  opts: FetchOptions = {},
) {
  return view<CatalogInspection>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.listDecisionAmendments(
        rpcInput(AtlasService.method.listDecisionAmendments, { decision, direction, pageSize: 100, pageToken }),
        o,
      ),
    opts,
  );
}
export function getDecisionDetail(decision: { id: EntityId }, followReplacement = false, opts: FetchOptions = {}) {
  return view<CatalogInspection>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.getDecisionDetail(
        rpcInput(AtlasService.method.getDecisionDetail, { decision, followReplacement }),
        o,
      ),
    opts,
  );
}
export function getDocumentDetail(document: DocumentSelection, opts: FetchOptions = {}) {
  return view<CatalogInspection>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.getDocumentDetail(rpcInput(AtlasService.method.getDocumentDetail, { document }), o),
    opts,
  );
}
export function listIncomingDecisionDeclarations(decision: { id: EntityId }, opts: FetchOptions = {}) {
  return view<CatalogInspection>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.listIncomingDecisionDeclarations(
        rpcInput(AtlasService.method.listIncomingDecisionDeclarations, { decision }),
        o,
      ),
    opts,
  );
}
export function listIncomingDocumentDeclarations(document: DocumentSelection, opts: FetchOptions = {}) {
  return view<CatalogInspection>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.listIncomingDocumentDeclarations(
        rpcInput(AtlasService.method.listIncomingDocumentDeclarations, { document }),
        o,
      ),
    opts,
  );
}
export function inspectHumanInteraction(
  request: HumanInteractionRequest,
  opts: FetchOptions = {},
): Promise<HumanInteractionResponse> {
  return view(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.inspectHumanInteraction(rpcInput(AtlasService.method.inspectHumanInteraction, request), o),
    opts,
  );
}
export function getDesignGraphDetail(graph: { id: EntityId }, opts: FetchOptions = {}) {
  return view<CatalogInspection>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.getDesignGraphDetail(rpcInput(AtlasService.method.getDesignGraphDetail, { graph }), o),
    opts,
  );
}
export function listSubjectDesignGraphs(subject: CatalogSubject, opts: FetchOptions = {}) {
  return view<CatalogInspection>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.listSubjectDesignGraphs(rpcInput(AtlasService.method.listSubjectDesignGraphs, { subject }), o),
    opts,
  );
}
export function traverseDesignGraphTopology(
  root: { id: EntityId },
  options: { followSubflows?: boolean; maxDepth?: number } = {},
  opts: FetchOptions = {},
) {
  return view<CatalogInspection>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.traverseDesignGraphTopology(
        rpcInput(AtlasService.method.traverseDesignGraphTopology, { root, ...options }),
        o,
      ),
    opts,
  );
}
export function listIncomingDesignGraphSubflows(graph: { id: EntityId }, opts: FetchOptions = {}) {
  return view<CatalogInspection>(
    ({ atlasClient, AtlasService, rpcInput }, o) =>
      atlasClient.listIncomingDesignGraphSubflows(
        rpcInput(AtlasService.method.listIncomingDesignGraphSubflows, { graph }),
        o,
      ),
    opts,
  );
}

export type SourceQuery =
  | 'registration'
  | 'registrations'
  | 'snapshot'
  | 'snapshots'
  | 'mapping'
  | 'mappings'
  | 'overlay'
  | 'run'
  | 'runs'
  | 'run-results'
  | 'run-operations';
export interface SourceInspection {
  registration?: Record<string, unknown>;
  snapshot?: Record<string, unknown>;
  overlay?: Record<string, unknown>;
  run?: Record<string, unknown>;
  fidelity?: Record<string, unknown>;
  incomplete?: boolean;
  nextPageToken?: string;
  runRevision?: string;
  previewDigest?: string;
  [key: string]: unknown;
}
export function inspectSource(
  query: SourceQuery,
  request: Record<string, unknown>,
  opts: FetchOptions = {},
): Promise<SourceInspection> {
  return view(({ atlasClient, AtlasService, rpcInput }, o) => {
    switch (query) {
      case 'registration':
        return atlasClient.getSourceRegistration(rpcInput(AtlasService.method.getSourceRegistration, request), o);
      case 'registrations':
        return atlasClient.listSourceRegistrations(rpcInput(AtlasService.method.listSourceRegistrations, request), o);
      case 'snapshot':
        return atlasClient.getSourceSnapshot(rpcInput(AtlasService.method.getSourceSnapshot, request), o);
      case 'snapshots':
        return atlasClient.listSourceSnapshots(rpcInput(AtlasService.method.listSourceSnapshots, request), o);
      case 'mapping':
        return atlasClient.getSourceMapping(rpcInput(AtlasService.method.getSourceMapping, request), o);
      case 'mappings':
        return atlasClient.listSourceMappings(rpcInput(AtlasService.method.listSourceMappings, request), o);
      case 'overlay':
        return atlasClient.getSourceOverlay(rpcInput(AtlasService.method.getSourceOverlay, request), o);
      case 'run':
        return atlasClient.getSourceRun(rpcInput(AtlasService.method.getSourceRun, request), o);
      case 'runs':
        return atlasClient.listSourceRuns(rpcInput(AtlasService.method.listSourceRuns, request), o);
      case 'run-results':
        return atlasClient.listSourceRunResults(rpcInput(AtlasService.method.listSourceRunResults, request), o);
      case 'run-operations':
        return atlasClient.listSourceRunOperations(rpcInput(AtlasService.method.listSourceRunOperations, request), o);
    }
  }, opts);
}

export function listDecisionLogs(
  request: { namespaces?: readonly string[] } = {},
  opts: FetchOptions = {},
): Promise<ListDecisionLogsResponse> {
  return view(
    ({ decisionClient, DecisionLogService, rpcInput }, o) =>
      decisionClient.listDecisionLogs(rpcInput(DecisionLogService.method.listDecisionLogs, request), o),
    opts,
  );
}
export function listDecisionRecords(request: object, opts: FetchOptions = {}): Promise<ListDecisionRecordsResponse> {
  return view(
    ({ decisionClient, DecisionLogService, rpcInput }, o) =>
      decisionClient.listDecisionRecords(rpcInput(DecisionLogService.method.listDecisionRecords, request), o),
    opts,
  );
}
export function getDecisionRecord(
  request: { namespace: string; log: { value: string }; recordId: { value: string } },
  opts: FetchOptions = {},
): Promise<GetDecisionRecordResponse> {
  return view(
    ({ decisionClient, DecisionLogService, rpcInput }, o) =>
      decisionClient.getDecisionRecord(rpcInput(DecisionLogService.method.getDecisionRecord, request), o),
    opts,
  );
}
