import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const recordMock = vi.hoisted(() => vi.fn());

vi.mock('@/lib/api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/lib/api')>();
  return { ...actual, getDecisionRecord: recordMock };
});

import { ApiStatusError } from '@/lib/api';
import { DecisionRecordPage } from './DecisionRecordPage';

const HOSTILE = [
  '# Use B',
  '',
  '[click me](https://evil.example/x) and [js](javascript:alert(1))',
  '<script>window.__pwned = true</script>',
  '<img src=x onerror="window.__pwned = true">',
  '**not bold**',
].join('\n');

const decisionId = (slug: string) => ({
  id: { namespace: 'platform', slug, version: '1' },
});

function response(over: Record<string, unknown> = {}) {
  return {
    record: {
      decision: decisionId('adr-0007'),
      profile: {
        log: { value: 'adr' },
        recordId: { value: '0007' },
        sourceStatus: { value: 'Superseded by 0009' },
      },
      title: { value: 'Use B' },
      status: 'DECISION_STATUS_ACCEPTED',
      decidedOn: { value: '2026-03-01' },
      sourceState: 'SOURCE_STATE_CURRENT',
    },
    decision: {
      decision: {
        title: { value: 'Use B' },
        status: 'DECISION_STATUS_ACCEPTED',
        context: { value: 'We need a queue.' },
        rationale: { value: 'B is simpler.' },
        options: [
          { optionId: { value: 'a' }, title: { value: 'Option A' } },
          { optionId: { value: 'b' }, title: { value: 'Option B' } },
        ],
        selectedOption: { value: 'b' },
        consequences: [{ kind: 'KIND_COST', text: { value: 'Migration work' } }],
        decisionMakers: [{ team: decisionId('platform-team') }],
      },
    },
    sourceDocument: { document: { retained: { content: HOSTILE } } },
    neighbors: [],
    scope: { authorizedNamespaces: ['platform'], revision: 'r1' },
    ...over,
  };
}

function renderRecord() {
  return render(<DecisionRecordPage namespace="platform" log="adr" recordId="0007" />);
}

describe('DecisionRecordPage', () => {
  beforeEach(() => {
    window.history.replaceState(null, '', '/decisions/platform/adr/0007');
    recordMock.mockReset();
    (window as unknown as { __pwned?: boolean }).__pwned = undefined;
  });
  afterEach(cleanup);

  it('requests the record by its exact identifiers', async () => {
    recordMock.mockResolvedValue(response());
    render(<DecisionRecordPage namespace="platform" log="Team ADRs" recordId="ADR/7 é" />);
    await screen.findByRole('heading', { name: /Structured Decision/ });
    expect(recordMock.mock.calls[0][0]).toEqual({
      namespace: 'platform',
      log: { value: 'Team ADRs' },
      recordId: { value: 'ADR/7 é' },
    });
  });

  it('renders the retained source inertly: no links, elements or script from the Markdown', async () => {
    recordMock.mockResolvedValue(response());
    renderRecord();
    const source = await screen.findByLabelText('Retained source text');
    expect(source.tagName).toBe('PRE');
    // The text is there verbatim, so a reader sees exactly what the source says.
    expect(source.textContent).toBe(HOSTILE);
    expect(source.querySelector('a, script, img, strong, h1')).toBeNull();
    expect(screen.queryByRole('link', { name: /click me|js/ })).toBeNull();
    expect(document.querySelector('script, img[src="x"]')).toBeNull();
    expect((window as unknown as { __pwned?: boolean }).__pwned).toBeUndefined();
  });

  it('shows the structured Decision beside the source in one grid that stacks on narrow screens', async () => {
    recordMock.mockResolvedValue(response());
    renderRecord();
    const structured = await screen.findByRole('region', {
      name: 'Structured Decision',
    });
    const source = screen.getByRole('region', { name: 'Retained source' });
    expect(structured.parentElement).toBe(source.parentElement);
    expect(structured.parentElement?.className).toContain('lg:grid-cols-2');
    expect(structured.parentElement?.className).not.toContain('grid-cols-2 ');
    expect(within(structured).getByText('We need a queue.')).toBeDefined();
    expect(within(structured).getByText('Option B').closest('li')?.textContent).toContain('(selected)');
    expect(within(structured).getByText('Team platform/platform-team@1')).toBeDefined();
  });

  it('renders structured Decision text as Markdown and keeps the retained source verbatim', async () => {
    const base = response();
    recordMock.mockResolvedValue({
      ...base,
      decision: {
        decision: {
          ...base.decision.decision,
          context: {
            value: 'We need a **queue**.\n\n<script>window.__pwned = true</script>\n\n[bad](javascript:alert(1))',
          },
          rationale: { value: '- simple\n- cheap' },
          options: [
            {
              optionId: { value: 'b' },
              title: { value: 'Option B' },
              description: { value: 'Uses `nats`.' },
            },
          ],
          consequences: [
            {
              kind: 'KIND_COST',
              text: { value: 'See [the plan](https://example.com/plan).' },
            },
          ],
        },
      },
    });
    renderRecord();
    const structured = await screen.findByRole('region', {
      name: 'Structured Decision',
    });
    expect(structured.querySelector('strong')?.textContent).toBe('queue');
    expect(structured.querySelectorAll('li li, ul ul')).toHaveLength(0);
    expect(within(structured).getByText('simple')).toBeDefined();
    expect(within(structured).getByText('nats').tagName).toBe('CODE');
    expect(within(structured).getByRole('link', { name: 'the plan' }).getAttribute('rel')).toBe('noopener noreferrer');
    expect(structured.querySelector('script')).toBeNull();
    expect(structured.querySelector('a[href^="javascript"]')).toBeNull();
    const source = screen.getByLabelText('Retained source text');
    expect(source.textContent).toBe(HOSTILE);
    expect(source.querySelector('*')).toBeNull();
  });

  it('marks the source status label descriptive only and apart from the native status', async () => {
    recordMock.mockResolvedValue(response());
    renderRecord();
    const state = await screen.findByRole('region', { name: /Source state/ });
    expect(within(state).getByText(/descriptive only/)).toBeDefined();
    expect(within(state).getByText('Superseded by 0009')).toBeDefined();
    const structured = screen.getByRole('region', {
      name: 'Structured Decision',
    });
    // The native status stays Accepted even though the source says superseded.
    const summary = screen.getByRole('list', { name: 'Record summary' });
    expect(within(summary).getByText('Accepted')).toBeDefined();
    expect(within(summary).queryByText('Superseded by 0009')).toBeNull();
    expect(within(structured).queryByText('Superseded by 0009')).toBeNull();
  });

  it.each([
    ['SOURCE_STATE_CURRENT', 'Current', /matches the digest/],
    ['SOURCE_STATE_STALE', 'Stale', /has changed since/],
    ['SOURCE_STATE_UNAVAILABLE', 'Unavailable', /missing or you cannot read it/],
    ['SOURCE_STATE_UNDECLARED', 'Undeclared', /declares no source/],
  ])('explains source state %s in plain words', async (state, label, explanation) => {
    const base = response();
    recordMock.mockResolvedValue({
      ...base,
      record: { ...base.record, sourceState: state },
    });
    renderRecord();
    const region = await screen.findByRole('region', {
      name: /Source state/,
    });
    expect(within(region).getAllByText(label).length).toBeGreaterThan(0);
    expect(within(region).getByText(explanation)).toBeDefined();
  });

  it('shows no source text when the source is unavailable, and says why', async () => {
    const base = response();
    recordMock.mockResolvedValue({
      ...base,
      record: { ...base.record, sourceState: 'SOURCE_STATE_UNAVAILABLE' },
      sourceDocument: undefined,
    });
    renderRecord();
    await screen.findByRole('region', { name: 'Retained source' });
    expect(screen.queryByLabelText('Retained source text')).toBeNull();
    expect(screen.getByText(/No source text is available for this record/)).toBeDefined();
  });

  it('does not vouch for an unknown source state', async () => {
    const base = response();
    recordMock.mockResolvedValue({
      ...base,
      record: { ...base.record, sourceState: 'SOURCE_STATE_QUARANTINED' },
    });
    renderRecord();
    const region = await screen.findByRole('region', { name: /Source state/ });
    expect(within(region).getByText(/does not recognize the source state/)).toBeDefined();
    expect(
      within(region)
        .getByText(/SOURCE_STATE_QUARANTINED/)
        .getAttribute('data-known'),
    ).toBe('false');
  });

  it('groups neighbors by relation, links record neighbors and shows unavailable ones explicitly', async () => {
    recordMock.mockResolvedValue(
      response({
        neighbors: [
          {
            relation: 'DECISION_RECORD_RELATION_REPLACED_BY',
            decision: decisionId('adr-0009'),
            state: 'CATALOG_RESOLUTION_STATE_RESOLVED',
            title: { value: 'Use C' },
            status: 'DECISION_STATUS_ACCEPTED',
            profile: { log: { value: 'adr' }, recordId: { value: '0009' } },
          },
          {
            relation: 'DECISION_RECORD_RELATION_REPLACED_BY',
            decision: decisionId('gone'),
            state: 'CATALOG_RESOLUTION_STATE_UNAVAILABLE',
          },
          {
            relation: 'DECISION_RECORD_RELATION_AMENDS',
            decision: decisionId('plain'),
            state: 'CATALOG_RESOLUTION_STATE_RESOLVED',
            title: { value: 'Plain decision' },
            status: 'DECISION_STATUS_PROPOSED',
          },
          {
            relation: 'DECISION_RECORD_RELATION_AMENDED_BY',
            decision: decisionId('later'),
            state: 'CATALOG_RESOLUTION_STATE_UNRESOLVED',
          },
        ],
      }),
    );
    renderRecord();
    await screen.findByRole('heading', { name: 'Related records' });

    const replacedBy = screen.getByRole('list', { name: 'Replaced by' });
    expect(
      within(replacedBy)
        .getByRole('link', { name: /0009 Use C/ })
        .getAttribute('href'),
    ).toBe('/decisions/platform/adr/0009');
    expect(within(replacedBy).getByText(/unavailable: missing or not visible to you/)).toBeDefined();
    expect(within(replacedBy).getAllByRole('link')).toHaveLength(1);

    const amends = screen.getByRole('list', { name: 'Amends' });
    expect(within(amends).queryByRole('link')).toBeNull();
    expect(within(amends).getByText(/without a record profile/)).toBeDefined();

    const amendedBy = screen.getByRole('list', { name: 'Amended by' });
    expect(within(amendedBy).getByText(/unresolved: the server could not look this up/)).toBeDefined();

    const order = screen.getAllByRole('heading', { level: 3 }).map((h) => h.textContent);
    expect(order).toEqual(['Replaced by', 'Amends', 'Amended by']);
  });

  it('keeps repeated occurrences of one neighbor', async () => {
    const dup = {
      relation: 'DECISION_RECORD_RELATION_REPLACES',
      decision: decisionId('adr-0003'),
      state: 'CATALOG_RESOLUTION_STATE_UNAVAILABLE',
    };
    recordMock.mockResolvedValue(response({ neighbors: [dup, dup] }));
    renderRecord();
    const list = await screen.findByRole('list', { name: 'Replaces' });
    expect(within(list).getAllByRole('listitem')).toHaveLength(2);
  });

  it('does not call an incomplete result free of related records', async () => {
    recordMock.mockResolvedValue(
      response({
        incomplete: true,
        failures: [{ field: 'neighbors', message: 'timed out' }],
      }),
    );
    renderRecord();
    await screen.findByRole('heading', { name: 'Related records' });
    expect(screen.getByRole('alert', { name: 'Incomplete result' })).toBeDefined();
    expect(screen.getByText(/check was incomplete, so some may exist/)).toBeDefined();
    expect(screen.queryByText(/does not replace, amend/)).toBeNull();
  });

  it('says plainly when a complete read finds no related records', async () => {
    recordMock.mockResolvedValue(response());
    renderRecord();
    expect(await screen.findByText(/does not replace, amend/)).toBeDefined();
  });

  it('links back to the log and keeps the branch', async () => {
    window.history.replaceState(null, '', '/decisions/platform/adr/0007?branch=review');
    recordMock.mockResolvedValue(response());
    renderRecord();
    await screen.findByRole('region', { name: 'Structured Decision' });
    expect(screen.getByRole('link', { name: /adr/ }).getAttribute('href')).toBe(
      '/decisions/platform/adr?branch=review',
    );
    expect(recordMock.mock.calls[0][1]).toMatchObject({ branch: 'review' });
  });

  it('says a missing record is not found or not visible', async () => {
    recordMock.mockRejectedValue(new ApiStatusError('record not found', 404));
    renderRecord();
    expect(await screen.findByText('Not found, or not visible to you')).toBeDefined();
  });

  it('says the server lacks decision logs on UNIMPLEMENTED', async () => {
    recordMock.mockRejectedValue(new ApiStatusError('unknown service', 501));
    renderRecord();
    expect(await screen.findByText('This server does not support decision logs')).toBeDefined();
  });

  it('shows a failure and recovers on retry', async () => {
    recordMock.mockRejectedValueOnce(new Error('boom'));
    recordMock.mockResolvedValue(response());
    renderRecord();
    const alert = await screen.findByRole('alert');
    expect(within(alert).getByText('boom')).toBeDefined();
    fireEvent.click(within(alert).getByRole('button', { name: 'Retry' }));
    expect(await screen.findByRole('region', { name: 'Structured Decision' })).toBeDefined();
  });

  it('says the Decision is missing instead of showing an empty one', async () => {
    recordMock.mockResolvedValue(response({ decision: undefined }));
    renderRecord();
    expect(await screen.findByText('The server did not return the Decision for this record.')).toBeDefined();
  });

  it('aborts the fetch on unmount', async () => {
    let signal: AbortSignal | undefined;
    recordMock.mockImplementation((_request: unknown, opts: { signal: AbortSignal }) => {
      signal = opts.signal;
      return new Promise(() => {});
    });
    const view = renderRecord();
    expect(screen.getByText('Loading record…')).toBeDefined();
    view.unmount();
    await waitFor(() => expect(signal?.aborted).toBe(true));
  });

  it('offers no control that changes the record', async () => {
    recordMock.mockResolvedValue(response());
    renderRecord();
    await screen.findByRole('region', { name: 'Structured Decision' });
    expect(screen.getAllByRole('button').map((b) => b.textContent)).toEqual(['Refresh']);
  });

  it('groups participants by role with descriptive verdicts and dates, apart from the Decision makers', async () => {
    const person = (slug: string) => ({ person: decisionId(slug) });
    recordMock.mockResolvedValue(
      response({
        record: {
          ...response().record,
          profile: {
            log: { value: 'adr' },
            recordId: { value: '0007' },
            participants: [
              { ...person('grace'), role: 'PARTICIPANT_ROLE_INFORMED' },
              { ...person('ada'), role: 'PARTICIPANT_ROLE_AUTHOR' },
              {
                ...person('linus'),
                role: 'PARTICIPANT_ROLE_REVIEWER',
                verdict: 'REVIEW_VERDICT_APPROVED',
                verdictOn: { value: '2026-02-01' },
              },
              {
                team: decisionId('core'),
                role: 'PARTICIPANT_ROLE_REVIEWER',
                verdict: 'REVIEW_VERDICT_REJECTED',
                verdictOn: { value: '2026-02-03' },
              },
              { ...person('ada'), role: 'PARTICIPANT_ROLE_CONSULTED' },
            ],
          },
        },
      }),
    );
    renderRecord();
    const card = await screen.findByRole('region', { name: 'Structured Decision' });
    const people = within(card).getByRole('region', { name: 'People' });
    const groupNames = within(people)
      .getAllByRole('list')
      .map((list) => list.getAttribute('aria-label'));
    expect(groupNames).toEqual(['Authors', 'Reviewers', 'Consulted', 'Informed']);
    const reviewers = within(people).getByRole('list', { name: 'Reviewers' });
    const [approved, rejected] = within(reviewers).getAllByRole('listitem');
    expect(within(approved).getByText('Person platform/linus@1')).toBeDefined();
    expect(within(approved).getByText('Approved')).toBeDefined();
    expect(within(approved).getByText('on 2026-02-01')).toBeDefined();
    expect(within(rejected).getByText('Team platform/core@1')).toBeDefined();
    expect(within(rejected).getByText('Rejected')).toBeDefined();
    expect(within(rejected).getByText('on 2026-02-03')).toBeDefined();
    expect(within(within(people).getByRole('list', { name: 'Authors' })).getAllByRole('listitem')).toHaveLength(1);
    expect(within(people).getByText(/never sets or implies the native status/)).toBeDefined();
    expect(within(card).getByText('Decision makers')).toBeDefined();
    expect(screen.getByRole('list', { name: 'Record summary' })).toBeDefined();
    expect(screen.getByLabelText('Retained source text')).toBeDefined();
  });

  it('says plainly when no participant is recorded', async () => {
    recordMock.mockResolvedValue(response());
    renderRecord();
    const people = await screen.findByRole('region', { name: 'People' });
    expect(within(people).getByText(/No authors, reviewers or other participants recorded/)).toBeDefined();
  });

  it('shows an unknown role and verdict as unknown, never as a known one', async () => {
    recordMock.mockResolvedValue(
      response({
        record: {
          ...response().record,
          profile: {
            log: { value: 'adr' },
            recordId: { value: '0007' },
            participants: [
              {
                person: decisionId('ada'),
                role: 'PARTICIPANT_ROLE_FUTURE',
                verdict: 'REVIEW_VERDICT_FUTURE',
              },
            ],
          },
        },
      }),
    );
    renderRecord();
    const people = await screen.findByRole('region', { name: 'People' });
    expect(within(people).getByText('Unknown value (PARTICIPANT_ROLE_FUTURE)')).toBeDefined();
    expect(within(people).getByText('Unknown value (REVIEW_VERDICT_FUTURE)')).toBeDefined();
  });
});
