import {
  cleanup,
  fireEvent,
  type RenderOptions,
  render as rtlRender,
  screen,
  waitFor,
  within,
} from '@testing-library/react';
import { withNuqsTestingAdapter } from 'nuqs/adapters/testing';
import type { ReactElement } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const recordMock = vi.hoisted(() => vi.fn());
const overviewMock = vi.hoisted(() => vi.fn());

vi.mock('@/lib/api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/lib/api')>();
  return { ...actual, getDecisionRecord: recordMock, api: { ...actual.api, overview: overviewMock } };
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

const render = (ui: ReactElement, options?: Omit<RenderOptions, 'queries'>) =>
  rtlRender(ui, { wrapper: withNuqsTestingAdapter(), ...options });

function renderRecord() {
  return render(<DecisionRecordPage namespace="platform" log="adr" recordId="0007" />);
}

describe('DecisionRecordPage', () => {
  beforeEach(() => {
    window.history.replaceState(null, '', '/decisions/platform/adr/0007');
    recordMock.mockReset();
    overviewMock.mockReset();
    overviewMock.mockResolvedValue({ entities: [] });
    (window as unknown as { __pwned?: boolean }).__pwned = undefined;
  });
  afterEach(cleanup);

  it('requests the record by its exact identifiers', async () => {
    recordMock.mockResolvedValue(response());
    render(<DecisionRecordPage namespace="platform" log="Team ADRs" recordId="ADR/7 é" />);
    await screen.findByRole('heading', { name: /Structured Decision/ });
    expect(screen.queryByText('Loading decision record…')).toBeNull();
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
    expect(screen.getByRole('status').textContent).toContain('Loading decision record…');
    view.unmount();
    await waitFor(() => expect(signal?.aborted).toBe(true));
  });

  it('offers no control that changes the record', async () => {
    recordMock.mockResolvedValue(response());
    renderRecord();
    await screen.findByRole('region', { name: 'Structured Decision' });
    expect(screen.getAllByRole('button').map((b) => b.textContent)).toEqual(['Refresh', 'Raw', 'Rendered']);
  });

  describe('retained source view', () => {
    const pressed = (name: string) => screen.getByRole('button', { name }).getAttribute('aria-pressed');

    it('defaults to raw and shows script source text verbatim without creating an element', async () => {
      recordMock.mockResolvedValue(response());
      renderRecord();
      const source = await screen.findByLabelText('Retained source text');
      expect(pressed('Raw')).toBe('true');
      expect(pressed('Rendered')).toBe('false');
      expect(source.textContent).toContain('<script>window.__pwned = true</script>');
      expect(source.querySelector('script')).toBeNull();
      expect(document.querySelector('script')).toBeNull();
      expect(screen.queryByLabelText('Rendered retained source')).toBeNull();
    });

    it('renders Markdown on request without creating script, img or iframe elements', async () => {
      const content = [
        '# Heading one',
        '',
        '- first item',
        '- second item',
        '',
        '<script>window.__pwned = true</script>',
        '',
        '<iframe src="https://evil.example"></iframe>',
        '',
        '<img src=x onerror="window.__pwned = true">',
        '',
        '![diagram](https://evil.example/x.png)',
        '',
        '[js](javascript:alert(1))',
      ].join('\n');
      recordMock.mockResolvedValue(response({ sourceDocument: { document: { retained: { content } } } }));
      renderRecord();
      await screen.findByLabelText('Retained source text');
      fireEvent.click(screen.getByRole('button', { name: 'Rendered' }));
      const rendered = await screen.findByLabelText('Rendered retained source');
      expect(pressed('Rendered')).toBe('true');
      expect(screen.queryByLabelText('Retained source text')).toBeNull();
      expect(rendered.querySelector('script, img, iframe')).toBeNull();
      expect(document.querySelector('script, iframe, img[src="x"]')).toBeNull();
      expect(rendered.querySelector('[data-markdown="h1"]')?.textContent).toBe('Heading one');
      expect(rendered.querySelectorAll('li')).toHaveLength(2);
      expect(rendered.textContent).toContain('[image: diagram]');
      expect(within(rendered).queryByRole('link', { name: 'js' })).toBeNull();
      expect((window as unknown as { __pwned?: boolean }).__pwned).toBeUndefined();
    });

    it('toggles back to raw', async () => {
      recordMock.mockResolvedValue(response());
      renderRecord();
      await screen.findByLabelText('Retained source text');
      fireEvent.click(screen.getByRole('button', { name: 'Rendered' }));
      await screen.findByLabelText('Rendered retained source');
      fireEvent.click(screen.getByRole('button', { name: 'Raw' }));
      expect((await screen.findByLabelText('Retained source text')).textContent).toBe(HOSTILE);
    });

    it('opens in rendered mode from the URL', async () => {
      recordMock.mockResolvedValue(response());
      render(<DecisionRecordPage namespace="platform" log="adr" recordId="0007" />, {
        wrapper: withNuqsTestingAdapter({ searchParams: '?source=rendered' }),
      });
      expect(await screen.findByLabelText('Rendered retained source')).toBeDefined();
    });
  });

  describe('board links', () => {
    const boardModel = (members: unknown[]) => ({
      entities: [{ eventModel: { id: decisionId('orders-board').id, title: 'Orders', members } }],
    });
    const member = (kind: string, slug: string) => ({ kind, id: decisionId(slug).id });
    const body = (documents: unknown[]) => {
      const base = response();
      return response({
        decision: { decision: { ...base.decision.decision, documents } },
        record: {
          ...base.record,
          profile: {
            ...base.record.profile,
            source: { document: { id: { namespace: 'platform', slug: 'src-doc', version: '2' } } },
          },
        },
      });
    };
    const supporting = (slug: string) => ({ document: { document: decisionId(slug) } });

    it('links the Decision and its Documents to the board with the Inspector focus', async () => {
      overviewMock.mockResolvedValue(
        boardModel([
          member('ENTITY_KIND_DECISION', 'adr-0007'),
          member('ENTITY_KIND_DOCUMENT', 'src-doc'),
          member('ENTITY_KIND_DOCUMENT', 'extra-doc'),
        ]),
      );
      recordMock.mockResolvedValue(body([supporting('extra-doc'), supporting('lost-doc')]));
      renderRecord();
      const decisionLink = await screen.findByRole('link', { name: 'Decision' });
      expect(decisionLink.getAttribute('href')).toBe('/em/platform/orders-board?focus=decision%3Aplatform%2Fadr-0007');
      expect(screen.getByRole('link', { name: 'Source Document' }).getAttribute('href')).toBe(
        '/em/platform/orders-board?focus=document%3Aplatform%2Fsrc-doc',
      );
      const supportingList = screen.getByRole('list', { name: 'Supporting Documents' });
      const links = within(supportingList).getAllByRole('link');
      expect(links).toHaveLength(1);
      expect(links[0].getAttribute('href')).toBe('/em/platform/orders-board?focus=document%3Aplatform%2Fextra-doc');
      expect(within(supportingList).getByText('(not on any visible event model board)')).toBeDefined();
    });

    it('keeps the branch in board links', async () => {
      window.history.replaceState(null, '', '/decisions/platform/adr/0007?branch=review');
      overviewMock.mockResolvedValue(boardModel([member('ENTITY_KIND_DECISION', 'adr-0007')]));
      recordMock.mockResolvedValue(response());
      renderRecord();
      const link = await screen.findByRole('link', { name: 'Decision' });
      expect(link.getAttribute('href')).toBe(
        '/em/platform/orders-board?focus=decision%3Aplatform%2Fadr-0007&branch=review',
      );
      expect(overviewMock.mock.calls[0][0]).toMatchObject({ branch: 'review' });
    });

    it('says plainly when no board lists the Decision, and when boards cannot be read', async () => {
      overviewMock.mockResolvedValue(boardModel([]));
      recordMock.mockResolvedValue(response());
      renderRecord();
      expect(await screen.findByText('(not on any visible event model board)')).toBeDefined();
      expect(screen.queryByRole('link', { name: 'Decision' })).toBeNull();
      cleanup();
      overviewMock.mockRejectedValue(new Error('down'));
      renderRecord();
      expect(await screen.findByText('(boards could not be read)')).toBeDefined();
    });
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
