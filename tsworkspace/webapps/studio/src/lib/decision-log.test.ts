import { describe, expect, it } from 'vitest';
import {
  dateRangeError,
  groupNeighbors,
  listRecordsRequest,
  logHref,
  NO_FILTERS,
  parseDecisionsPath,
  presentEnum,
  projectDecisionBody,
  projectLogs,
  projectRecordRow,
  assigneeLabel,
  groupParticipants,
  namesOf,
  projectPeople,
  projectSourceText,
  readFilters,
  recordHref,
  SOURCE_STATE_LABELS,
  sourceStateExplanation,
  STATUS_LABELS,
  summarizeLogs,
  unusableLogCount,
  writeFilters,
} from './decision-log';

describe('presentEnum', () => {
  it('labels a known value', () => {
    expect(presentEnum('DECISION_STATUS_ACCEPTED', STATUS_LABELS)).toEqual({
      value: 'DECISION_STATUS_ACCEPTED',
      label: 'Accepted',
      known: true,
    });
  });

  it('labels the deprecated status', () => {
    expect(presentEnum('DECISION_STATUS_DEPRECATED', STATUS_LABELS)).toEqual({
      value: 'DECISION_STATUS_DEPRECATED',
      label: 'Deprecated',
      known: true,
    });
  });

  it('degrades an unrecognized value to an explicit unknown, never a known label', () => {
    const shown = presentEnum('DECISION_STATUS_ON_HOLD', STATUS_LABELS);
    expect(shown.known).toBe(false);
    expect(shown.label).toContain('Unknown value');
    expect(shown.label).toContain('DECISION_STATUS_ON_HOLD');
  });

  it('does not resolve a prototype key as a label', () => {
    expect(presentEnum('constructor', STATUS_LABELS).known).toBe(false);
    expect(presentEnum('__proto__', STATUS_LABELS).known).toBe(false);
  });

  it.each([undefined, null, '', 'DECISION_STATUS_UNSPECIFIED'])('reports %s as not reported', (raw) => {
    expect(presentEnum(raw, STATUS_LABELS)).toMatchObject({ label: 'Not reported', known: true });
  });

  it('treats a non-string as unknown', () => {
    expect(presentEnum(3, STATUS_LABELS).known).toBe(false);
  });
});

describe('projectRecordRow', () => {
  it('is total on an empty record', () => {
    const row = projectRecordRow(undefined);
    expect(row.recordId).toBeUndefined();
    expect(row.title).toBeUndefined();
    expect(row.status.label).toBe('Not reported');
  });

  it('keeps the descriptive source label apart from the native status', () => {
    const row = projectRecordRow({
      profile: { recordId: { value: '0007' }, sourceStatus: { value: 'Superseded by 0009' } },
      status: 'DECISION_STATUS_ACCEPTED',
      sourceState: 'SOURCE_STATE_STALE',
    });
    expect(row.status.label).toBe('Accepted');
    expect(row.sourceStatusLabel).toBe('Superseded by 0009');
    expect(row.sourceState.label).toBe('Stale');
  });
});

describe('decision makers and participants', () => {
  const id = (slug: string) => ({ id: { namespace: 'platform', slug, version: '1' } });

  it('projects row decision makers in declared order and skips an unrecognized one', () => {
    const row = projectRecordRow({
      decisionMakers: [{ team: id('core') }, {}, { person: id('ada') }],
    });
    expect(row.decisionMakers.map((maker) => maker.token)).toEqual(['team:platform/core@1', 'person:platform/ada@1']);
  });

  it('names people from a model read and falls back to the slug', () => {
    const options = projectPeople([
      { person: { ...id('ada'), title: { value: 'Ada' } } },
      { team: id('core') },
      { component: id('x') },
    ]);
    const names = namesOf(options);
    const [ada, core] = projectRecordRow({
      decisionMakers: [{ person: id('ada') }, { team: id('core') }],
    }).decisionMakers;
    expect(assigneeLabel(ada, names)).toBe('Ada');
    expect(assigneeLabel(core, names)).toBe('core');
    expect(options.map((option) => option.token)).toEqual(['person:platform/ada@1', 'team:platform/core@1']);
  });

  it('groups participants by role in the contract order and keeps repeats', () => {
    const groups = groupParticipants({
      participants: [
        { person: id('b'), role: 'PARTICIPANT_ROLE_INFORMED' },
        { person: id('a'), role: 'PARTICIPANT_ROLE_AUTHOR' },
        { person: id('a'), role: 'PARTICIPANT_ROLE_AUTHOR' },
        { person: id('c'), role: 'PARTICIPANT_ROLE_NEW' },
      ],
    });
    expect(groups.map((group) => group.role.label)).toEqual([
      'Authors',
      'Informed',
      'Unknown value (PARTICIPANT_ROLE_NEW)',
    ]);
    expect(groups[0].items).toHaveLength(2);
    expect(groups[2].role.known).toBe(false);
  });
});

describe('projectLogs', () => {
  it('groups by namespace in the server order without re-sorting', () => {
    const groups = projectLogs({
      logs: [
        { namespace: 'zeta', log: { value: 'b' }, recordCount: 1 },
        { namespace: 'zeta', log: { value: 'a' }, recordCount: 2 },
        { namespace: 'alpha', log: { value: 'c' }, recordCount: 3 },
      ],
    });
    expect(groups.map((g) => [g.namespace, g.logs.map((l) => l.log)])).toEqual([
      ['zeta', ['b', 'a']],
      ['alpha', ['c']],
    ]);
  });

  it('counts entries it cannot show instead of dropping them silently', () => {
    const response = { logs: [{ namespace: 'a', log: { value: 'x' } }, { namespace: 'a' }, {}] };
    expect(projectLogs(response)[0].logs).toHaveLength(1);
    expect(unusableLogCount(response)).toBe(2);
  });
});

describe('summarizeLogs', () => {
  const status = (value: string, count?: number) => ({ status: value, count });

  it('totals logs, records and known native statuses across namespaces', () => {
    const totals = summarizeLogs(
      projectLogs({
        logs: [
          {
            namespace: 'a',
            log: { value: 'x' },
            recordCount: 3,
            statusCounts: [status('DECISION_STATUS_ACCEPTED', 2), status('DECISION_STATUS_ON_HOLD', 1)],
          },
          {
            namespace: 'b',
            log: { value: 'y' },
            recordCount: 2,
            statusCounts: [status('DECISION_STATUS_ACCEPTED', 2)],
          },
        ],
      }),
    );
    expect(totals.logs).toBe(2);
    expect(totals.records).toBe(5);
    expect(totals.statuses.map((s) => [s.status.label, s.count])).toEqual([['Accepted', 4]]);
  });

  it('reports an unknown total instead of a partial sum', () => {
    const totals = summarizeLogs(
      projectLogs({
        logs: [
          {
            namespace: 'a',
            log: { value: 'x' },
            recordCount: 3,
            statusCounts: [status('DECISION_STATUS_PROPOSED', 3)],
          },
          { namespace: 'a', log: { value: 'y' }, statusCounts: [status('DECISION_STATUS_PROPOSED')] },
        ],
      }),
    );
    expect(totals.records).toBeUndefined();
    expect(totals.statuses.map((s) => s.count)).toEqual([undefined]);
  });
});

describe('neighbors', () => {
  it('groups by relation in contract order and keeps repeats', () => {
    const decision = (slug: string) => ({ id: { namespace: 'p', slug, version: '1' } });
    const groups = groupNeighbors([
      {
        relation: 'DECISION_RECORD_RELATION_AMENDED_BY',
        decision: decision('c'),
        state: 'CATALOG_RESOLUTION_STATE_RESOLVED',
      },
      {
        relation: 'DECISION_RECORD_RELATION_REPLACES',
        decision: decision('a'),
        state: 'CATALOG_RESOLUTION_STATE_RESOLVED',
      },
      {
        relation: 'DECISION_RECORD_RELATION_REPLACES',
        decision: decision('a'),
        state: 'CATALOG_RESOLUTION_STATE_RESOLVED',
      },
      { relation: 'DECISION_RECORD_RELATION_NEW_KIND', decision: decision('z') },
    ]);
    expect(groups.map((g) => [g.relation.label, g.items.length])).toEqual([
      ['Replaces', 2],
      ['Amended by', 1],
      ['Unknown value (DECISION_RECORD_RELATION_NEW_KIND)', 1],
    ]);
  });

  it('links only a resolved neighbor that has a record profile', () => {
    const [group] = groupNeighbors([
      {
        relation: 'DECISION_RECORD_RELATION_REPLACED_BY',
        decision: { id: { namespace: 'p', slug: 'adr-9', version: '2' } },
        state: 'CATALOG_RESOLUTION_STATE_RESOLVED',
        title: { value: 'Use B' },
        profile: { log: { value: 'adr' }, recordId: { value: '0009' } },
      },
      {
        relation: 'DECISION_RECORD_RELATION_REPLACED_BY',
        decision: { id: { namespace: 'p', slug: 'plain', version: '1' } },
        state: 'CATALOG_RESOLUTION_STATE_RESOLVED',
        title: { value: 'No profile' },
      },
      {
        relation: 'DECISION_RECORD_RELATION_REPLACED_BY',
        decision: { id: { namespace: 'p', slug: 'hidden', version: '1' } },
        state: 'CATALOG_RESOLUTION_STATE_UNAVAILABLE',
        title: { value: 'must not leak' },
        profile: { log: { value: 'adr' }, recordId: { value: '0010' } },
      },
    ]).slice(0, 1);
    expect(group.items[0].record).toEqual({ namespace: 'p', log: 'adr', recordId: '0009' });
    expect(group.items[1].record).toBeUndefined();
    expect(group.items[2].record).toBeUndefined();
    expect(group.items[2].title).toBeUndefined();
    expect(group.items[2].state).toBe('unavailable');
  });
});

describe('projectDecisionBody', () => {
  it('is absent without a Decision and total on a sparse one', () => {
    expect(projectDecisionBody(undefined)).toBeUndefined();
    expect(projectDecisionBody({ decision: {} })).toMatchObject({ options: [], consequences: [], decisionMakers: [] });
  });

  it('renders admitted text in full and never splits a surrogate pair when clipping unexpected input', () => {
    const admitted = `${'a'.repeat(16 * 1024 - 1)}z`;
    const body = projectDecisionBody({
      decision: {
        context: { value: admitted },
        options: [{ optionId: { value: 'a' }, description: { value: admitted } }],
        consequences: [{ text: { value: admitted } }],
      },
    });
    expect(body?.context).toBe(admitted);
    expect(body?.options[0].description).toBe(admitted);
    expect(body?.consequences[0].text).toBe(admitted);

    const huge = `${'a'.repeat(16 * 1024 - 1)}\u{1F600}tail`;
    const clipped = projectDecisionBody({ decision: { rationale: { value: huge } } })?.rationale ?? '';
    expect(clipped).toBe(`${'a'.repeat(16 * 1024 - 1)}\u2026`);
  });

  it('marks the selected option and names an unrecognized decision maker', () => {
    const body = projectDecisionBody({
      decision: {
        selectedOption: { value: 'b' },
        options: [{ optionId: { value: 'a' } }, { optionId: { value: 'b' }, title: { value: 'B' } }],
        decisionMakers: [{ team: { id: { namespace: 'p', slug: 't', version: '1' } } }, {}],
        consequences: [{ kind: 'KIND_RISK', text: { value: 'slow' } }],
      },
    });
    expect(body?.options.map((o) => o.selected)).toEqual([false, true]);
    expect(body?.decisionMakers).toEqual(['Team p/t@1', 'Unrecognized decision maker']);
    expect(body?.consequences[0].kind.label).toBe('Risk');
  });

  it('labels a neutral consequence as a known kind', () => {
    const body = projectDecisionBody({
      decision: { consequences: [{ kind: 'KIND_NEUTRAL', text: { value: 'logs move' } }] },
    });
    expect(body?.consequences[0].kind).toEqual({ value: 'KIND_NEUTRAL', label: 'Neutral', known: true });
  });
});

describe('projectSourceText', () => {
  it('is absent without a source document', () => {
    expect(projectSourceText({})).toEqual({ kind: 'absent' });
  });

  it('returns retained text verbatim, markup included, for the caller to show as text', () => {
    const markdown = '# T\n[x](javascript:alert(1)) <script>alert(1)</script>';
    expect(projectSourceText({ sourceDocument: { document: { retained: { content: markdown } } } })).toEqual({
      kind: 'text',
      text: markdown,
    });
  });

  it('explains a link-only document instead of showing nothing', () => {
    const result = projectSourceText({ sourceDocument: { document: { link: { value: 'https://example.com' } } } });
    expect(result.kind).toBe('not-text');
  });
});

describe('sourceStateExplanation', () => {
  it.each(Object.keys(SOURCE_STATE_LABELS))('explains %s', (state) => {
    expect(sourceStateExplanation(presentEnum(state, SOURCE_STATE_LABELS))).not.toContain('does not recognize');
  });

  it('says it cannot vouch for an unknown state', () => {
    expect(sourceStateExplanation(presentEnum('SOURCE_STATE_NEW', SOURCE_STATE_LABELS))).toContain(
      'does not recognize',
    );
  });
});

describe('decision URLs', () => {
  it('encodes each segment so a slash or space stays inside it', () => {
    expect(recordHref('platform', 'Team ADRs', 'ADR/7 é')).toBe('/decisions/platform/Team%20ADRs/ADR%2F7%20%C3%A9');
  });

  it('refuses to build a link for a segment it could not parse back', () => {
    expect(logHref('.hidden', 'adr')).toBeUndefined();
    expect(logHref('platform', 'a/b')).toBeUndefined();
    expect(logHref('platform', '..')).toBeUndefined();
    expect(recordHref('platform', 'adr', '..')).toBeUndefined();
    expect(recordHref('platform', 'adr', 'a\nb')).toBeUndefined();
    expect(recordHref('platform', 'adr', 'x'.repeat(129))).toBeUndefined();
  });

  it('round trips what it builds', () => {
    const href = recordHref('platform', 'Team ADRs', 'ADR/7 é') as string;
    expect(parseDecisionsPath(href)).toEqual({
      view: 'record',
      namespace: 'platform',
      log: 'Team ADRs',
      recordId: 'ADR/7 é',
    });
  });

  it.each([
    ['/', undefined],
    ['/glossary', undefined],
    ['/decisionsx', undefined],
    ['/decisions', { view: 'dashboard' }],
    ['/decisions/', { view: 'dashboard' }],
    ['/decisions/platform/adr', { view: 'log', namespace: 'platform', log: 'adr' }],
    ['/decisions//adr', { view: 'invalid' }],
    ['/decisions/platform', { view: 'invalid' }],
    ['/decisions/%ZZ/adr', { view: 'invalid' }],
    ['/decisions/platform/adr/0001/more', { view: 'invalid' }],
    ['/decisions/platform/%2E%2E', { view: 'invalid' }],
    ['/decisions/platform/adr/%00', { view: 'invalid' }],
  ])('parses %s', (path, expected) => {
    expect(parseDecisionsPath(path)).toEqual(expected);
  });
});

describe('filters', () => {
  it('drops a value this build does not know rather than forwarding it', () => {
    expect(readFilters('?status=DECISION_STATUS_BOGUS&source=nope&from=2026-02-30&to=x')).toEqual(NO_FILTERS);
  });

  it('reads a full set and writes it back, preserving the branch', () => {
    const filters = {
      status: 'DECISION_STATUS_ACCEPTED',
      sourceState: 'SOURCE_STATE_STALE',
      from: '2026-01-01',
      to: '2026-06-30',
      decisionMaker: 'team:platform/core@1',
    };
    const search = writeFilters('?branch=review', filters);
    expect(new URLSearchParams(search).get('branch')).toBe('review');
    expect(readFilters(search)).toEqual(filters);
    expect(writeFilters(search, NO_FILTERS)).toBe('?branch=review');
  });

  it('maps filters to request fields and omits the unset ones', () => {
    expect(listRecordsRequest('p', 'adr', NO_FILTERS, '')).toEqual({
      namespace: 'p',
      log: { value: 'adr' },
      pageSize: 50,
    });
    expect(
      listRecordsRequest(
        'p',
        'adr',
        {
          status: 'DECISION_STATUS_SUPERSEDED',
          sourceState: 'SOURCE_STATE_UNAVAILABLE',
          from: '2026-01-01',
          to: '2026-02-01',
          decisionMaker: 'person:platform/ada@3',
        },
        'tok',
      ),
    ).toEqual({
      namespace: 'p',
      log: { value: 'adr' },
      status: 'DECISION_STATUS_SUPERSEDED',
      sourceState: 'SOURCE_STATE_UNAVAILABLE',
      decidedFrom: { value: '2026-01-01' },
      decidedTo: { value: '2026-02-01' },
      decisionMaker: { person: { id: { namespace: 'platform', slug: 'ada', version: '3' } } },
      pageSize: 50,
      pageToken: 'tok',
    });
  });

  it('drops a decision maker token it cannot address', () => {
    expect(readFilters('?maker=person%3Aplatform%2Fada')).toEqual(NO_FILTERS);
    expect(readFilters('?maker=group%3Aplatform%2Fada%401')).toEqual(NO_FILTERS);
    expect(readFilters('?maker=person%3Aa%2Fb%4099999999999999999999')).toEqual(NO_FILTERS);
    expect(readFilters('?maker=person%3Aa%2Fb%4018446744073709551616')).toEqual(NO_FILTERS);
    expect(readFilters('?maker=person%3Aa%2Fb%4018446744073709551615').decisionMaker).toBe(
      'person:a/b@18446744073709551615',
    );
    expect(listRecordsRequest('p', 'adr', { ...NO_FILTERS, decisionMaker: 'bogus' }, '')).not.toHaveProperty(
      'decisionMaker',
    );
  });

  it('names a reversed date range instead of letting it read as an empty log', () => {
    expect(dateRangeError({ ...NO_FILTERS, from: '2026-03-01', to: '2026-01-01' })).toBeDefined();
    expect(dateRangeError({ ...NO_FILTERS, from: '2026-01-01', to: '2026-01-01' })).toBeUndefined();
    expect(dateRangeError({ ...NO_FILTERS, from: '2026-01-01' })).toBeUndefined();
  });
});
