// Read model for decision logs: the wire shapes the bridge relays, the
// projections the pages render, and the URL rules that connect them.
//
// Everything here is defensive on purpose. The bridge decodes enums to their
// string names and omits unset fields, and a newer server may send an enum
// value this build has never seen. A projection must therefore never throw on
// a missing field and never pass an unrecognized value off as a known one.
import { projectRetainedContent } from '@/lib/retained-content';
import { isSafeNamespace } from '../../shared/safe-namespace.mjs';

// ---------------------------------------------------------------------------
// Wire shapes (the subset Studio reads).
// ---------------------------------------------------------------------------

interface WireValue {
  value?: string;
}
export interface WireId {
  namespace?: string;
  slug?: string;
  version?: string | number;
}
export interface WireAssignee {
  person?: { id?: WireId };
  team?: { id?: WireId };
}
export interface WireParticipant extends WireAssignee {
  role?: string;
  verdict?: string;
  verdictOn?: WireValue;
}
export interface WireProfile {
  participants?: WireParticipant[];
  log?: WireValue;
  recordId?: WireValue;
  sourceStatus?: WireValue;
  template?: string;
  source?: { document?: { id?: WireId }; digest?: WireValue };
}
export interface WireRecord {
  decision?: { id?: WireId };
  profile?: WireProfile;
  title?: WireValue;
  status?: string;
  authoredOn?: WireValue;
  decidedOn?: WireValue;
  sourceState?: string;
  decisionMakers?: WireAssignee[];
}
export interface WireCheckedScope {
  branch?: string;
  authorizedNamespaces?: string[];
  revision?: string;
}
export interface WireQueryFailure {
  field?: string;
  code?: number;
  message?: string;
}
interface Completeness {
  scope?: WireCheckedScope;
  incomplete?: boolean;
  failures?: WireQueryFailure[];
}
export interface ListDecisionLogsResponse extends Completeness {
  logs?: {
    namespace?: string;
    log?: WireValue;
    recordCount?: number;
    statusCounts?: { status?: string; count?: number }[];
  }[];
}
export interface ListDecisionRecordsResponse extends Completeness {
  records?: WireRecord[];
  nextPageToken?: string;
}
export interface WireNeighbor {
  relation?: string;
  decision?: { id?: WireId };
  state?: string;
  title?: WireValue;
  status?: string;
  profile?: WireProfile;
}
export interface GetDecisionRecordResponse extends Completeness {
  record?: WireRecord;
  decision?: { decision?: Record<string, unknown> };
  sourceDocument?: { document?: Record<string, unknown> };
  neighbors?: WireNeighbor[];
}

// ---------------------------------------------------------------------------
// Enums. An unrecognized value degrades to an explicit "unknown" label.
// ---------------------------------------------------------------------------

export interface EnumPresentation {
  /** The wire name, kept so a filter or test can match on it. */
  value: string | undefined;
  label: string;
  /** False for a value this build does not recognize. */
  known: boolean;
}

export const STATUS_LABELS: Record<string, string> = {
  DECISION_STATUS_PROPOSED: 'Proposed',
  DECISION_STATUS_ACCEPTED: 'Accepted',
  DECISION_STATUS_REJECTED: 'Rejected',
  DECISION_STATUS_WITHDRAWN: 'Withdrawn',
  DECISION_STATUS_SUPERSEDED: 'Superseded',
  DECISION_STATUS_DEPRECATED: 'Deprecated',
};
export const SOURCE_STATE_LABELS: Record<string, string> = {
  SOURCE_STATE_CURRENT: 'Current',
  SOURCE_STATE_STALE: 'Stale',
  SOURCE_STATE_UNAVAILABLE: 'Unavailable',
  SOURCE_STATE_UNDECLARED: 'Undeclared',
};
const RELATION_LABELS: Record<string, string> = {
  DECISION_RECORD_RELATION_REPLACED_BY: 'Replaced by',
  DECISION_RECORD_RELATION_REPLACES: 'Replaces',
  DECISION_RECORD_RELATION_AMENDS: 'Amends',
  DECISION_RECORD_RELATION_AMENDED_BY: 'Amended by',
};
const CONSEQUENCE_LABELS: Record<string, string> = {
  KIND_BENEFIT: 'Benefit',
  KIND_COST: 'Cost',
  KIND_RISK: 'Risk',
  KIND_NEUTRAL: 'Neutral',
};

export const ROLE_LABELS: Record<string, string> = {
  PARTICIPANT_ROLE_AUTHOR: 'Authors',
  PARTICIPANT_ROLE_REVIEWER: 'Reviewers',
  PARTICIPANT_ROLE_CONSULTED: 'Consulted',
  PARTICIPANT_ROLE_INFORMED: 'Informed',
};
export const VERDICT_LABELS: Record<string, string> = {
  REVIEW_VERDICT_APPROVED: 'Approved',
  REVIEW_VERDICT_REJECTED: 'Rejected',
};

// Admitted decision text is at most 16 KiB of UTF-8, and a string's UTF-16 length never exceeds its
// UTF-8 byte length, so this bound never cuts admitted text. It only guards unexpected input.
const MAX_TEXT = 16 * 1024;

function clip(text: string, max = MAX_TEXT): string {
  if (text.length <= max) return text;
  const last = text.charCodeAt(max - 1);
  const end = last >= 0xd800 && last <= 0xdbff ? max - 1 : max;
  return `${text.slice(0, end)}…`;
}

export function presentEnum(raw: unknown, labels: Record<string, string>): EnumPresentation {
  if (raw === undefined || raw === null || raw === '') return { value: undefined, label: 'Not reported', known: true };
  if (typeof raw !== 'string') return { value: undefined, label: 'Unknown value', known: false };
  if (raw.endsWith('_UNSPECIFIED')) return { value: raw, label: 'Not reported', known: true };
  const label = Object.hasOwn(labels, raw) ? labels[raw] : undefined;
  if (label !== undefined) return { value: raw, label, known: true };
  return { value: raw, label: `Unknown value (${clip(raw, 80)})`, known: false };
}

// ---------------------------------------------------------------------------
// Small total accessors.
// ---------------------------------------------------------------------------

function text(value: unknown): string | undefined {
  return typeof value === 'string' && value !== '' ? clip(value) : undefined;
}
function wrapped(value: unknown): string | undefined {
  return text((value as WireValue | undefined)?.value);
}
function count(value: unknown): number | undefined {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0 ? value : undefined;
}
function list<T>(value: unknown): T[] {
  return Array.isArray(value) ? (value as T[]) : [];
}
function object(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
}

export function formatId(id: WireId | undefined): string {
  const namespace = text(id?.namespace) ?? '?';
  const slug = text(id?.slug) ?? '?';
  const version = id?.version === undefined || id.version === '' ? '' : `@${String(id.version)}`;
  return `${namespace}/${slug}${version}`;
}

// ---------------------------------------------------------------------------
// Projections.
// ---------------------------------------------------------------------------

export interface LogSummary {
  namespace: string;
  log: string;
  recordCount: number | undefined;
  statusCounts: { status: EnumPresentation; count: number | undefined }[];
}

/** Groups the server's order (namespace, then log) without reordering it. */
export function projectLogs(response: ListDecisionLogsResponse): { namespace: string; logs: LogSummary[] }[] {
  const groups: { namespace: string; logs: LogSummary[] }[] = [];
  for (const raw of list<NonNullable<ListDecisionLogsResponse['logs']>[number]>(response.logs)) {
    const namespace = text(raw?.namespace);
    const log = wrapped(raw?.log);
    // A log without a name or namespace cannot be linked or described, and
    // showing a blank row would imply it is a real log.
    if (namespace === undefined || log === undefined) continue;
    const summary: LogSummary = {
      namespace,
      log,
      recordCount: count(raw.recordCount),
      statusCounts: list<{ status?: string; count?: number }>(raw.statusCounts).map((entry) => ({
        status: presentEnum(entry?.status, STATUS_LABELS),
        count: count(entry?.count),
      })),
    };
    const last = groups.at(-1);
    if (last?.namespace === namespace) last.logs.push(summary);
    else groups.push({ namespace, logs: [summary] });
  }
  return groups;
}

export interface LogTotals {
  logs: number;
  /** Undefined when any log did not report a count, so a partial sum is never shown as the total. */
  records: number | undefined;
  /** Native statuses this build knows that appear in at least one log, in the contract's order. */
  statuses: { status: EnumPresentation; count: number | undefined }[];
}

export function summarizeLogs(groups: { logs: LogSummary[] }[]): LogTotals {
  const entries = groups.flatMap((group) => group.logs);
  const records = entries.every((entry) => entry.recordCount !== undefined)
    ? entries.reduce((n, entry) => n + (entry.recordCount ?? 0), 0)
    : undefined;
  const statuses = Object.keys(STATUS_LABELS).flatMap((value) => {
    const matching = entries.flatMap((entry) => entry.statusCounts.filter((item) => item.status.value === value));
    if (matching.length === 0) return [];
    const exact = matching.every((item) => item.count !== undefined);
    const sum = matching.reduce((n, item) => n + (item.count ?? 0), 0);
    if (exact && sum === 0) return [];
    return [{ status: presentEnum(value, STATUS_LABELS), count: exact ? sum : undefined }];
  });
  return { logs: entries.length, records, statuses };
}

/** Number of log entries the response carried that could not be projected. */
export function unusableLogCount(response: ListDecisionLogsResponse): number {
  const usable = projectLogs(response).reduce((n, group) => n + group.logs.length, 0);
  return list(response.logs).length - usable;
}

export type AssigneeKind = 'person' | 'team';

export interface AssigneeView {
  kind: AssigneeKind;
  /** `person:namespace/slug@version`: the identity a filter and a name lookup share. */
  token: string;
  slug: string;
  id: string;
}

export function projectAssignee(raw: WireAssignee | undefined): AssigneeView | undefined {
  const person = object(object(raw).person).id as WireId | undefined;
  const team = object(object(raw).team).id as WireId | undefined;
  const kind: AssigneeKind | undefined = person ? 'person' : team ? 'team' : undefined;
  const id = person ?? team;
  if (kind === undefined || id === undefined) return undefined;
  return { kind, token: `${kind}:${formatId(id)}`, slug: text(id.slug) ?? '?', id: formatId(id) };
}

/** What to show for an assignee: the entity's display name when known, else the ref slug. */
export function assigneeLabel(assignee: AssigneeView, names: ReadonlyMap<string, string>): string {
  return names.get(assignee.token) ?? assignee.slug;
}

export interface PersonOption {
  token: string;
  kind: AssigneeKind;
  label: string;
}

/** Person and Team entities from a model read, for naming assignees and filling the decision maker filter. */
export function projectPeople(entities: readonly unknown[] | undefined): PersonOption[] {
  const options: PersonOption[] = [];
  for (const envelope of list<Record<string, unknown>>(entities)) {
    for (const kind of ['person', 'team'] as const) {
      const body = object(object(envelope)[kind]);
      const id = body.id as WireId | undefined;
      if (!id || text(id.slug) === undefined) continue;
      const title = wrapped(body.title);
      options.push({ token: `${kind}:${formatId(id)}`, kind, label: title ?? (text(id.slug) as string) });
    }
  }
  return options.sort((a, b) => a.label.localeCompare(b.label) || a.token.localeCompare(b.token));
}

export function namesOf(options: readonly PersonOption[]): Map<string, string> {
  return new Map(options.map((option) => [option.token, option.label]));
}

const MAKER_TOKEN = /^(person|team):([^/\s]+)\/([^@\s]+)@([1-9][0-9]{0,19})$/;
const MAX_UINT64 = 18446744073709551615n;

/** The wire selector for a filter token, or undefined when the token is not one this build can address. */
export function makerSelector(token: string): Record<string, unknown> | undefined {
  const match = MAKER_TOKEN.exec(token);
  if (!match) return undefined;
  const [, kind, namespace, slug, version] = match;
  if (BigInt(version) > MAX_UINT64) return undefined;
  return { [kind]: { id: { namespace, slug, version } } };
}

export interface RecordRow {
  recordId: string | undefined;
  decision: string;
  title: string | undefined;
  status: EnumPresentation;
  sourceStatusLabel: string | undefined;
  decidedOn: string | undefined;
  sourceState: EnumPresentation;
  decisionMakers: AssigneeView[];
}

export function projectRecordRow(raw: WireRecord | undefined): RecordRow {
  return {
    recordId: wrapped(raw?.profile?.recordId),
    decision: formatId(raw?.decision?.id),
    title: wrapped(raw?.title),
    status: presentEnum(raw?.status, STATUS_LABELS),
    sourceStatusLabel: wrapped(raw?.profile?.sourceStatus),
    decidedOn: wrapped(raw?.decidedOn),
    sourceState: presentEnum(raw?.sourceState, SOURCE_STATE_LABELS),
    decisionMakers: list<WireAssignee>(raw?.decisionMakers).flatMap((maker) => projectAssignee(maker) ?? []),
  };
}

export interface ParticipantView {
  assignee: AssigneeView | undefined;
  verdict: EnumPresentation | undefined;
  verdictOn: string | undefined;
}

export interface ParticipantGroup {
  role: EnumPresentation;
  items: ParticipantView[];
}

/** Participants grouped by role in the contract's order, keeping the declared order inside a group. */
export function groupParticipants(profile: WireProfile | undefined): ParticipantGroup[] {
  const groups = new Map<string, ParticipantGroup>();
  for (const raw of list<WireParticipant>(profile?.participants)) {
    const role = presentEnum(raw?.role, ROLE_LABELS);
    const key = role.value ?? '';
    const group = groups.get(key) ?? { role, items: [] };
    group.items.push({
      assignee: projectAssignee(raw),
      verdict: raw?.verdict === undefined ? undefined : presentEnum(raw.verdict, VERDICT_LABELS),
      verdictOn: wrapped(raw?.verdictOn),
    });
    groups.set(key, group);
  }
  const known = Object.keys(ROLE_LABELS).flatMap((key) => groups.get(key) ?? []);
  const rest = [...groups].filter(([key]) => !Object.hasOwn(ROLE_LABELS, key)).map(([, group]) => group);
  return [...known, ...rest];
}

export interface NeighborView {
  relation: EnumPresentation;
  decision: string;
  /** `resolved`, `unavailable`, `unresolved` or `unknown`; never inferred. */
  state: 'resolved' | 'unavailable' | 'unresolved' | 'unknown';
  stateLabel: EnumPresentation;
  title: string | undefined;
  status: EnumPresentation | undefined;
  /** Present only for a resolved neighbor that carries a record profile. */
  record: { namespace: string; log: string; recordId: string } | undefined;
}

const NEIGHBOR_STATES: Record<string, NeighborView['state']> = {
  CATALOG_RESOLUTION_STATE_RESOLVED: 'resolved',
  CATALOG_RESOLUTION_STATE_UNAVAILABLE: 'unavailable',
  CATALOG_RESOLUTION_STATE_UNRESOLVED: 'unresolved',
};
const NEIGHBOR_STATE_LABELS: Record<string, string> = {
  CATALOG_RESOLUTION_STATE_RESOLVED: 'Resolved',
  CATALOG_RESOLUTION_STATE_UNAVAILABLE: 'Unavailable',
  CATALOG_RESOLUTION_STATE_UNRESOLVED: 'Unresolved',
};

export const RELATION_ORDER = Object.keys(RELATION_LABELS);

export function projectNeighbor(raw: WireNeighbor | undefined): NeighborView {
  const state =
    typeof raw?.state === 'string' && Object.hasOwn(NEIGHBOR_STATES, raw.state)
      ? NEIGHBOR_STATES[raw.state]
      : 'unknown';
  const namespace = text(raw?.decision?.id?.namespace);
  const log = wrapped(raw?.profile?.log);
  const recordId = wrapped(raw?.profile?.recordId);
  return {
    relation: presentEnum(raw?.relation, RELATION_LABELS),
    decision: formatId(raw?.decision?.id),
    state,
    stateLabel: presentEnum(raw?.state, NEIGHBOR_STATE_LABELS),
    title: state === 'resolved' ? wrapped(raw?.title) : undefined,
    status: state === 'resolved' ? presentEnum(raw?.status, STATUS_LABELS) : undefined,
    record:
      state === 'resolved' && namespace !== undefined && log !== undefined && recordId !== undefined
        ? { namespace, log, recordId }
        : undefined,
  };
}

/** Groups neighbors by relation in the contract's relation order. Unknown relations keep their own group. */
export function groupNeighbors(
  neighbors: WireNeighbor[] | undefined,
): { relation: EnumPresentation; items: NeighborView[] }[] {
  const groups = new Map<string, { relation: EnumPresentation; items: NeighborView[] }>();
  for (const wire of list<WireNeighbor>(neighbors)) {
    const view = projectNeighbor(wire);
    const key = view.relation.value ?? '';
    const group = groups.get(key) ?? { relation: view.relation, items: [] };
    group.items.push(view);
    groups.set(key, group);
  }
  const known = RELATION_ORDER.flatMap((key) => groups.get(key) ?? []);
  const rest = [...groups].filter(([key]) => !RELATION_ORDER.includes(key)).map(([, group]) => group);
  return [...known, ...rest];
}

export interface DecisionBody {
  title: string | undefined;
  status: EnumPresentation;
  authoredOn: string | undefined;
  decidedOn: string | undefined;
  context: string | undefined;
  rationale: string | undefined;
  options: { id: string | undefined; title: string | undefined; description: string | undefined; selected: boolean }[];
  selectedOption: string | undefined;
  consequences: { kind: EnumPresentation; text: string | undefined }[];
  decisionMakers: string[];
  documents: WireId[];
}

export function projectDecisionBody(entity: GetDecisionRecordResponse['decision']): DecisionBody | undefined {
  const raw = entity?.decision;
  if (!raw || typeof raw !== 'object') return undefined;
  const selectedOption = wrapped(raw.selectedOption);
  return {
    title: wrapped(raw.title),
    status: presentEnum(raw.status, STATUS_LABELS),
    authoredOn: wrapped(raw.authoredOn),
    decidedOn: wrapped(raw.decidedOn),
    context: wrapped(raw.context),
    rationale: wrapped(raw.rationale),
    options: list<Record<string, unknown>>(raw.options).map((option) => {
      const id = wrapped(object(option).optionId);
      return {
        id,
        title: wrapped(object(option).title),
        description: wrapped(object(option).description),
        selected: id !== undefined && id === selectedOption,
      };
    }),
    selectedOption,
    consequences: list<Record<string, unknown>>(raw.consequences).map((consequence) => ({
      kind: presentEnum(object(consequence).kind, CONSEQUENCE_LABELS),
      text: wrapped(object(consequence).text),
    })),
    decisionMakers: list<Record<string, unknown>>(raw.decisionMakers).map((maker) => {
      const person = object(object(maker).person).id as WireId | undefined;
      const team = object(object(maker).team).id as WireId | undefined;
      if (person) return `Person ${formatId(person)}`;
      if (team) return `Team ${formatId(team)}`;
      return 'Unrecognized decision maker';
    }),
    documents: list<Record<string, unknown>>(raw.documents).flatMap((supporting) => {
      const selection = object(object(supporting).document);
      const id = (object(selection.document).id ?? object(object(selection.anchor).document).id) as WireId | undefined;
      return id ? [id] : [];
    }),
  };
}

export type SourceText = { kind: 'text'; text: string } | { kind: 'not-text'; reason: string } | { kind: 'absent' };

/**
 * The retained source as text. Only recognized text is returned, and callers
 * must render it as plain text: it is never interpreted as Markdown or HTML.
 */
export function projectSourceText(response: GetDecisionRecordResponse): SourceText {
  const document = object(response.sourceDocument?.document);
  if (Object.keys(document).length === 0) return { kind: 'absent' };
  const retained = object(document.retained);
  if (typeof retained.content === 'string') return { kind: 'text', text: retained.content };
  const projected = projectRetainedContent(document.retainedContent, document.filename);
  if (projected === undefined)
    return {
      kind: 'not-text',
      reason: 'The source Document keeps no retained text, for example because it is only a link.',
    };
  if (!projected.ok)
    return { kind: 'not-text', reason: `The retained content cannot be presented: ${projected.error}.` };
  if (projected.text === undefined)
    return { kind: 'not-text', reason: `The retained content is ${projected.mediaType}, which is not shown as text.` };
  return { kind: 'text', text: projected.text };
}

export const SOURCE_STATE_EXPLANATIONS: Record<string, string> = {
  SOURCE_STATE_CURRENT: 'The retained source matches the digest this record was mapped from.',
  SOURCE_STATE_STALE:
    'The retained source has changed since this record was mapped from it. The structured Decision may no longer match the source text.',
  SOURCE_STATE_UNAVAILABLE:
    'The source Document is missing or you cannot read it. These two cases cannot be told apart, so no source text is shown.',
  SOURCE_STATE_UNDECLARED: 'This record declares no source, so there is nothing to compare it with.',
};

export function sourceStateExplanation(state: EnumPresentation): string {
  if (state.value !== undefined && Object.hasOwn(SOURCE_STATE_EXPLANATIONS, state.value))
    return SOURCE_STATE_EXPLANATIONS[state.value];
  return 'This build does not recognize the source state the server reported, so the source cannot be vouched for.';
}

// ---------------------------------------------------------------------------
// URLs. Namespace, log and record id are user-controlled path segments.
// ---------------------------------------------------------------------------

const MAX_LOG_BYTES = 256;
const MAX_RECORD_ID_BYTES = 128;

function byteLength(value: string): number {
  return new TextEncoder().encode(value).length;
}
function hasControlCharacter(value: string): boolean {
  return [...value].some((char) => {
    const code = char.codePointAt(0) as number;
    return code <= 0x1f || (code >= 0x7f && code <= 0x9f);
  });
}
// A dot-only segment would be collapsed by the browser, even when encoded, and
// so would address a different page than the one it names.
function isDotSegment(value: string): boolean {
  return value === '.' || value === '..';
}

/** Mirrors the bridge and record profile rule for a log name. */
export function isLogSegment(value: unknown): value is string {
  return (
    typeof value === 'string' &&
    value.trim() !== '' &&
    !isDotSegment(value) &&
    byteLength(value) <= MAX_LOG_BYTES &&
    !/[/\\]/.test(value) &&
    !hasControlCharacter(value)
  );
}
/** Mirrors the bridge and record profile rule for a record id. */
export function isRecordSegment(value: unknown): value is string {
  return (
    typeof value === 'string' &&
    value.trim() !== '' &&
    !isDotSegment(value) &&
    byteLength(value) <= MAX_RECORD_ID_BYTES &&
    !hasControlCharacter(value)
  );
}

export const DECISIONS_PATH = '/decisions';

/** Undefined when a segment cannot be addressed safely: the caller renders plain text instead of a link. */
export function logHref(namespace: string, log: string): string | undefined {
  if (!isSafeNamespace(namespace) || !isLogSegment(log)) return undefined;
  return `${DECISIONS_PATH}/${encodeURIComponent(namespace)}/${encodeURIComponent(log)}`;
}
export function recordHref(namespace: string, log: string, recordId: string): string | undefined {
  const base = logHref(namespace, log);
  if (base === undefined || !isRecordSegment(recordId)) return undefined;
  return `${base}/${encodeURIComponent(recordId)}`;
}

export type DecisionRoute =
  | { view: 'dashboard' }
  | { view: 'log'; namespace: string; log: string }
  | { view: 'record'; namespace: string; log: string; recordId: string }
  | { view: 'invalid' };

/**
 * Parses a pathname under `/decisions`. Returns undefined for any other path,
 * and `invalid` for a decisions path whose segments are malformed or unsafe,
 * so the router can fall back instead of fetching with a hostile token.
 */
export function parseDecisionsPath(pathname: string): DecisionRoute | undefined {
  const match = pathname.match(/^\/decisions(?:\/([^/]+)(?:\/([^/]+)(?:\/([^/]+))?)?)?\/?$/);
  if (!match) return /^\/decisions(?:\/|$)/.test(pathname) ? { view: 'invalid' } : undefined;
  const [, rawNamespace, rawLog, rawRecord] = match;
  if (rawNamespace === undefined) return { view: 'dashboard' };
  try {
    const namespace = decodeURIComponent(rawNamespace);
    if (!isSafeNamespace(namespace)) return { view: 'invalid' };
    if (rawLog === undefined) return { view: 'invalid' };
    const log = decodeURIComponent(rawLog);
    if (!isLogSegment(log)) return { view: 'invalid' };
    if (rawRecord === undefined) return { view: 'log', namespace, log };
    const recordId = decodeURIComponent(rawRecord);
    if (!isRecordSegment(recordId)) return { view: 'invalid' };
    return { view: 'record', namespace, log, recordId };
  } catch {
    return { view: 'invalid' };
  }
}

// ---------------------------------------------------------------------------
// Record list filters and requests.
// ---------------------------------------------------------------------------

export const RECORDS_PAGE_SIZE = 50;

export interface RecordFilters {
  /** Native status wire name, or '' for no filter. */
  status: string;
  sourceState: string;
  /** Inclusive `YYYY-MM-DD` bounds, or '' for none. */
  from: string;
  to: string;
  /** `person:` or `team:` token from `makerSelector`, or '' for no filter. */
  decisionMaker: string;
}
export const NO_FILTERS: RecordFilters = { status: '', sourceState: '', from: '', to: '', decisionMaker: '' };

export function isCalendarDate(value: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
  const parsed = new Date(`${value}T00:00:00Z`);
  return !Number.isNaN(parsed.getTime()) && parsed.toISOString().startsWith(value);
}

/** Reads filters from a query string. A value this build does not know is dropped rather than forwarded. */
export function readFilters(search: string): RecordFilters {
  const params = new URLSearchParams(search);
  const status = params.get('status') ?? '';
  const sourceState = params.get('source') ?? '';
  const from = params.get('from') ?? '';
  const to = params.get('to') ?? '';
  const decisionMaker = params.get('maker') ?? '';
  return {
    status: Object.hasOwn(STATUS_LABELS, status) ? status : '',
    sourceState: Object.hasOwn(SOURCE_STATE_LABELS, sourceState) ? sourceState : '',
    from: isCalendarDate(from) ? from : '',
    to: isCalendarDate(to) ? to : '',
    decisionMaker: makerSelector(decisionMaker) ? decisionMaker : '',
  };
}

/** Writes filters into a query string, preserving unrelated parameters such as `branch`. */
export function writeFilters(search: string, filters: RecordFilters): string {
  const params = new URLSearchParams(search);
  const entries: [string, string][] = [
    ['status', filters.status],
    ['source', filters.sourceState],
    ['from', filters.from],
    ['to', filters.to],
    ['maker', filters.decisionMaker],
  ];
  for (const [key, value] of entries) {
    if (value === '') params.delete(key);
    else params.set(key, value);
  }
  const query = params.toString();
  return query === '' ? '' : `?${query}`;
}

/** A reversed range matches nothing, which would read as an empty log. Name it instead. */
export function dateRangeError(filters: RecordFilters): string | undefined {
  if (filters.from !== '' && filters.to !== '' && filters.from > filters.to)
    return 'The decided-from date is after the decided-to date, so no record can match.';
  return undefined;
}

export function listRecordsRequest(namespace: string, log: string, filters: RecordFilters, pageToken: string) {
  return {
    namespace,
    log: { value: log },
    ...(filters.status === '' ? {} : { status: filters.status }),
    ...(filters.sourceState === '' ? {} : { sourceState: filters.sourceState }),
    ...(filters.from === '' ? {} : { decidedFrom: { value: filters.from } }),
    ...(filters.to === '' ? {} : { decidedTo: { value: filters.to } }),
    ...(makerSelector(filters.decisionMaker) ? { decisionMaker: makerSelector(filters.decisionMaker) } : {}),
    pageSize: RECORDS_PAGE_SIZE,
    ...(pageToken === '' ? {} : { pageToken }),
  };
}
