import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const recordsMock = vi.hoisted(() => vi.fn());
const modelMock = vi.hoisted(() => vi.fn());

vi.mock('@/lib/api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/lib/api')>();
  return { ...actual, api: { ...actual.api, model: modelMock }, listDecisionRecords: recordsMock };
});

import { ApiStatusError } from '@/lib/api';
import { selectOption } from '@/test/selectOption';
import { DecisionLogPage } from './DecisionLogPage';

const record = (id: string, over: Record<string, unknown> = {}) => ({
  decision: { id: { namespace: 'platform', slug: `adr-${id}`, version: '1' } },
  profile: { log: { value: 'adr' }, recordId: { value: id }, sourceStatus: { value: 'Accepted (source)' } },
  title: { value: `Title ${id}` },
  status: 'DECISION_STATUS_ACCEPTED',
  decidedOn: { value: '2026-03-01' },
  sourceState: 'SOURCE_STATE_CURRENT',
  ...over,
});

const requestOf = (call: number) => recordsMock.mock.calls[call][0] as Record<string, unknown>;

describe('DecisionLogPage', () => {
  beforeEach(() => {
    window.history.replaceState(null, '', '/decisions/platform/adr');
    recordsMock.mockReset();
    modelMock.mockReset();
    modelMock.mockResolvedValue({ entities: [] });
  });
  afterEach(cleanup);

  it('lists replaced, amended, stale and unavailable records in the server order', async () => {
    recordsMock.mockResolvedValue({
      records: [
        record('0009'),
        record('0002', {
          status: 'DECISION_STATUS_SUPERSEDED',
          profile: {
            log: { value: 'adr' },
            recordId: { value: '0002' },
            sourceStatus: { value: 'Superseded by 0009' },
          },
        }),
        record('0005', { sourceState: 'SOURCE_STATE_STALE' }),
        record('0001', { sourceState: 'SOURCE_STATE_UNAVAILABLE', decidedOn: undefined }),
        record('0003', { sourceState: 'SOURCE_STATE_UNDECLARED' }),
      ],
      scope: { authorizedNamespaces: ['platform'] },
    });
    render(<DecisionLogPage namespace="platform" log="adr" />);

    const table = await screen.findByRole('table');
    const headers = within(table)
      .getAllByRole('columnheader')
      .map((h) => h.textContent);
    expect(headers).toEqual([
      'Record',
      'Title',
      'Native status',
      'Source label (descriptive)',
      'Decision makers',
      'Decided',
      'Source state',
    ]);
    // Not sorted by the client: 0009 stays first even though 0001 sorts lower.
    const ids = within(table)
      .getAllByRole('rowheader')
      .map((cell) => cell.textContent);
    expect(ids).toEqual(['0009', '0002', '0005', '0001', '0003']);

    const row = (id: string) => within(table).getByRole('rowheader', { name: id }).closest('tr') as HTMLElement;
    expect(within(row('0002')).getByText('Superseded')).toBeDefined();
    expect(within(row('0002')).getByText('Superseded by 0009')).toBeDefined();
    expect(within(row('0005')).getByText('Stale')).toBeDefined();
    expect(within(row('0001')).getByText('Unavailable')).toBeDefined();
    expect(within(row('0001')).getByText('not decided')).toBeDefined();
    expect(within(row('0003')).getByText('Undeclared')).toBeDefined();
    expect(within(row('0009')).getByRole('link', { name: '0009' }).getAttribute('href')).toBe(
      '/decisions/platform/adr/0009',
    );
  });

  it('encodes unusual record ids in links and leaves an unaddressable one as text', async () => {
    recordsMock.mockResolvedValue({ records: [record('ADR/7 é'), record('..')] });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    expect((await screen.findByRole('link', { name: 'ADR/7 é' })).getAttribute('href')).toBe(
      '/decisions/platform/adr/ADR%2F7%20%C3%A9',
    );
    expect(screen.queryByRole('link', { name: '..' })).toBeNull();
    expect(screen.getByRole('rowheader', { name: '..' })).toBeDefined();
  });

  it('preserves the branch for the request and record links', async () => {
    window.history.replaceState(null, '', '/decisions/platform/adr?branch=review');
    recordsMock.mockResolvedValue({ records: [record('0001')] });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    await screen.findByRole('table');
    expect(screen.getByRole('link', { name: '0001' }).getAttribute('href')).toBe(
      '/decisions/platform/adr/0001?branch=review',
    );
    expect(recordsMock.mock.calls[0][1]).toMatchObject({ branch: 'review' });
  });

  it('maps every filter to the request, resets paging and mirrors them in the URL', async () => {
    recordsMock.mockResolvedValue({ records: [record('0001')], nextPageToken: 'p2' });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    await screen.findByRole('table');
    expect(requestOf(0)).toEqual({ namespace: 'platform', log: { value: 'adr' }, pageSize: 50 });

    fireEvent.click(screen.getByRole('button', { name: 'Next page' }));
    await waitFor(() => expect(requestOf(recordsMock.mock.calls.length - 1).pageToken).toBe('p2'));

    await selectOption('Native status', 'Superseded');
    await waitFor(() => expect(requestOf(recordsMock.mock.calls.length - 1).status).toBe('DECISION_STATUS_SUPERSEDED'));
    // A token only fits the request that produced it.
    expect(requestOf(recordsMock.mock.calls.length - 1).pageToken).toBeUndefined();
    await selectOption('Source state', 'Stale');
    fireEvent.change(screen.getByLabelText('Decided from'), { target: { value: '2026-01-01' } });
    fireEvent.change(screen.getByLabelText('Decided to'), { target: { value: '2026-12-31' } });
    await waitFor(() =>
      expect(requestOf(recordsMock.mock.calls.length - 1)).toEqual({
        namespace: 'platform',
        log: { value: 'adr' },
        status: 'DECISION_STATUS_SUPERSEDED',
        sourceState: 'SOURCE_STATE_STALE',
        decidedFrom: { value: '2026-01-01' },
        decidedTo: { value: '2026-12-31' },
        pageSize: 50,
      }),
    );
    const params = new URLSearchParams(window.location.search);
    expect(Object.fromEntries(params)).toEqual({
      status: 'DECISION_STATUS_SUPERSEDED',
      source: 'SOURCE_STATE_STALE',
      from: '2026-01-01',
      to: '2026-12-31',
    });
    expect(window.location.pathname).toBe('/decisions/platform/adr');
  });

  it('starts from filters in the URL and clears them', async () => {
    window.history.replaceState(null, '', '/decisions/platform/adr?status=DECISION_STATUS_ACCEPTED&from=2026-01-01');
    recordsMock.mockResolvedValue({ records: [] });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    await screen.findByText('No record matches these filters in the checked scope');
    expect(requestOf(0)).toMatchObject({ status: 'DECISION_STATUS_ACCEPTED', decidedFrom: { value: '2026-01-01' } });
    const status = screen.getByRole('combobox', { name: 'Native status' });
    expect(status.textContent).toBe('Accepted');
    fireEvent.click(screen.getByRole('button', { name: 'Clear filters' }));
    expect(status.textContent).toBe('Any status');
    await waitFor(() => expect(requestOf(recordsMock.mock.calls.length - 1).status).toBeUndefined());
    expect(window.location.search).toBe('');
  });

  it('names a reversed date range and does not query it', async () => {
    recordsMock.mockResolvedValue({ records: [record('0001')] });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    await screen.findByRole('table');
    const calls = recordsMock.mock.calls.length;
    fireEvent.change(screen.getByLabelText('Decided from'), { target: { value: '2026-06-01' } });
    await waitFor(() => expect(recordsMock.mock.calls.length).toBe(calls + 1));
    fireEvent.change(screen.getByLabelText('Decided to'), { target: { value: '2026-01-01' } });
    expect(await screen.findByText(/decided-from date is after the decided-to date/)).toBeDefined();
    expect(recordsMock.mock.calls.length).toBe(calls + 1);
    expect(screen.queryByText('No record matches these filters in the checked scope')).toBeNull();
  });

  it('pages forward and back with the server tokens', async () => {
    recordsMock.mockImplementation(async (request: { pageToken?: string }) => {
      if (request.pageToken === 'p3') return { records: [record('0003')] };
      if (request.pageToken === 'p2') return { records: [record('0002')], nextPageToken: 'p3' };
      return { records: [record('0001')], nextPageToken: 'p2' };
    });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    await screen.findByRole('link', { name: '0001' });
    const previous = screen.getByRole('button', { name: 'Previous page' }) as HTMLButtonElement;
    const next = screen.getByRole('button', { name: 'Next page' }) as HTMLButtonElement;
    expect(previous.disabled).toBe(true);
    fireEvent.click(next);
    await screen.findByRole('link', { name: '0002' });
    expect(screen.getByText('Page 2')).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Next page' }));
    await screen.findByRole('link', { name: '0003' });
    expect((screen.getByRole('button', { name: 'Next page' }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Previous page' }));
    await screen.findByRole('link', { name: '0002' });
    fireEvent.click(screen.getByRole('button', { name: 'Previous page' }));
    await screen.findByRole('link', { name: '0001' });
    expect(requestOf(recordsMock.mock.calls.length - 1).pageToken).toBeUndefined();
  });

  it('shows an incomplete notice with the records it did get, and never says the log is empty', async () => {
    recordsMock.mockResolvedValue({
      records: [record('0001')],
      incomplete: true,
      failures: [{ field: 'adr', message: 'budget exhausted' }],
    });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    await screen.findByRole('table');
    const notice = screen.getByRole('alert', { name: 'Incomplete result' });
    expect(within(notice).getByText(/budget exhausted/)).toBeDefined();
  });

  it('does not call an incomplete empty result an empty log', async () => {
    recordsMock.mockResolvedValue({ records: [], incomplete: true });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    expect(await screen.findByText('No records were returned, but the check was incomplete')).toBeDefined();
    expect(screen.queryByText('No records visible in this log')).toBeNull();
  });

  it('says a complete empty log has no visible records', async () => {
    recordsMock.mockResolvedValue({ records: [] });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    expect(await screen.findByText('No records visible in this log')).toBeDefined();
    expect(screen.queryByRole('navigation', { name: 'Pagination' })).toBeNull();
  });

  it('keeps a way back from an empty later page of filtered records', async () => {
    window.history.replaceState(null, '', '/decisions/platform/adr?status=DECISION_STATUS_ACCEPTED');
    recordsMock
      .mockResolvedValueOnce({ records: [record('0001')], nextPageToken: 'p2' })
      .mockResolvedValueOnce({ records: [] })
      .mockResolvedValueOnce({ records: [record('0001')] });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    fireEvent.click(await screen.findByRole('button', { name: 'Next page' }));
    expect(await screen.findByText('This page has no records')).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Previous page' }));
    expect(await screen.findByRole('link', { name: '0001' })).toBeDefined();
  });

  it('counts a record it cannot identify instead of hiding it', async () => {
    recordsMock.mockResolvedValue({ records: [record('0001'), { title: { value: 'orphan' } }] });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    await screen.findByRole('table');
    expect(screen.getByText(/1 entry in the response could not be shown/)).toBeDefined();
    expect(screen.getByText('no record id')).toBeDefined();
  });

  it('degrades unknown native status and source state to explicit unknowns', async () => {
    recordsMock.mockResolvedValue({
      records: [record('0001', { status: 'DECISION_STATUS_ON_HOLD', sourceState: 'SOURCE_STATE_QUARANTINED' })],
    });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    expect((await screen.findByText(/DECISION_STATUS_ON_HOLD/)).getAttribute('data-known')).toBe('false');
    expect(screen.getByText(/SOURCE_STATE_QUARANTINED/).getAttribute('data-known')).toBe('false');
  });

  it('says the server lacks decision logs on UNIMPLEMENTED', async () => {
    recordsMock.mockRejectedValue(new ApiStatusError('unknown service', 501));
    render(<DecisionLogPage namespace="platform" log="adr" />);
    expect(await screen.findByText('This server does not support decision logs')).toBeDefined();
  });

  it('says a missing log is not found or not visible, apart from an error', async () => {
    recordsMock.mockRejectedValue(new ApiStatusError('no such log', 404));
    render(<DecisionLogPage namespace="platform" log="adr" />);
    expect(await screen.findByText('Not found, or not visible to you')).toBeDefined();
  });

  it('shows a failure and recovers on retry', async () => {
    recordsMock.mockRejectedValueOnce(new Error('request timed out'));
    recordsMock.mockResolvedValue({ records: [record('0001')] });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    const alert = await screen.findByRole('alert');
    expect(screen.queryByText('Loading decision records…')).toBeNull();
    expect(within(alert).getByText('request timed out')).toBeDefined();
    fireEvent.click(within(alert).getByRole('button', { name: 'Retry' }));
    expect(await screen.findByRole('table')).toBeDefined();
  });

  it('aborts an in-flight fetch when the filters change', async () => {
    const signals: AbortSignal[] = [];
    recordsMock.mockImplementation((_request: unknown, opts: { signal: AbortSignal }) => {
      signals.push(opts.signal);
      return new Promise(() => {});
    });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    expect(screen.getByRole('status').textContent).toContain('Loading decision records…');
    await selectOption('Native status', 'Accepted');
    await waitFor(() => expect(signals).toHaveLength(2));
    expect(signals[0].aborted).toBe(true);
    expect(signals[1].aborted).toBe(false);
  });

  it('offers no control that changes a record', async () => {
    recordsMock.mockResolvedValue({ records: [record('0001')], nextPageToken: 'p2' });
    render(<DecisionLogPage namespace="platform" log="adr" />);
    await screen.findByRole('table');
    expect(screen.getAllByRole('button').map((b) => b.textContent)).toEqual(['Refresh', 'Previous page', 'Next page']);
  });

  describe('decision makers', () => {
    const people = {
      entities: [
        { person: { id: { namespace: 'platform', slug: 'ada', version: '3' }, title: { value: 'Ada Lovelace' } } },
        { team: { id: { namespace: 'platform', slug: 'core', version: '1' }, title: { value: 'Core Team' } } },
      ],
    };

    it('shows display names when known and the ref slug otherwise', async () => {
      modelMock.mockResolvedValue(people);
      recordsMock.mockResolvedValue({
        records: [
          record('0001', {
            decisionMakers: [
              { person: { id: { namespace: 'platform', slug: 'ada', version: '3' } } },
              { team: { id: { namespace: 'platform', slug: 'ghost', version: '1' } } },
            ],
          }),
          record('0002'),
        ],
      });
      render(<DecisionLogPage namespace="platform" log="adr" />);
      const table = await screen.findByRole('table');
      const row = within(table).getByRole('rowheader', { name: '0001' }).closest('tr') as HTMLElement;
      await waitFor(() => expect(within(row).getByText('Ada Lovelace')).toBeDefined());
      expect(within(row).getByText('ghost')).toBeDefined();
      const bare = within(table).getByRole('rowheader', { name: '0002' }).closest('tr') as HTMLElement;
      expect(within(bare).getByText('none')).toBeDefined();
      expect(modelMock.mock.calls[0][0]).toEqual(['platform']);
    });

    it('filters by an exact person or team through the request and the URL', async () => {
      modelMock.mockResolvedValue(people);
      recordsMock.mockResolvedValue({ records: [record('0001')] });
      render(<DecisionLogPage namespace="platform" log="adr" />);
      await screen.findByRole('table');
      await selectOption('Decision maker', 'Ada Lovelace (person)');
      await waitFor(() =>
        expect(requestOf(recordsMock.mock.calls.length - 1).decisionMaker).toEqual({
          person: { id: { namespace: 'platform', slug: 'ada', version: '3' } },
        }),
      );
      expect(window.location.search).toBe('?maker=person%3Aplatform%2Fada%403');

      await selectOption('Decision maker', 'Core Team (team)');
      await waitFor(() =>
        expect(requestOf(recordsMock.mock.calls.length - 1).decisionMaker).toEqual({
          team: { id: { namespace: 'platform', slug: 'core', version: '1' } },
        }),
      );
      expect(window.location.search).toBe('?maker=team%3Aplatform%2Fcore%401');

      await selectOption('Decision maker', 'Any decision maker');
      await waitFor(() => expect(requestOf(recordsMock.mock.calls.length - 1).decisionMaker).toBeUndefined());
      expect(window.location.search).toBe('');
    });

    it('starts from the URL, drops a malformed token, and still lists records when names fail to load', async () => {
      modelMock.mockRejectedValue(new Error('down'));
      window.history.replaceState(null, '', '/decisions/platform/adr?maker=team%3Aplatform%2Fcore%401');
      recordsMock.mockResolvedValue({ records: [record('0001')] });
      render(<DecisionLogPage namespace="platform" log="adr" />);
      await screen.findByRole('table');
      expect(requestOf(0).decisionMaker).toEqual({
        team: { id: { namespace: 'platform', slug: 'core', version: '1' } },
      });
      const maker = screen.getByRole('combobox', { name: 'Decision maker' });
      expect(maker.textContent).toBe('team:platform/core@1');
      fireEvent.click(maker);
      expect(await screen.findByRole('option', { name: 'team:platform/core@1', selected: true })).toBeDefined();
      cleanup();

      recordsMock.mockClear();
      window.history.replaceState(null, '', '/decisions/platform/adr?maker=nonsense');
      render(<DecisionLogPage namespace="platform" log="adr" />);
      await screen.findByRole('table');
      expect(requestOf(0).decisionMaker).toBeUndefined();
      expect(screen.getByRole('combobox', { name: 'Decision maker' })).toHaveProperty('disabled', true);
    });
  });
});
