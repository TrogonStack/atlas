import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const logsMock = vi.hoisted(() => vi.fn());

vi.mock('@/lib/api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/lib/api')>();
  return { ...actual, listDecisionLogs: logsMock };
});

import { ApiStatusError } from '@/lib/api';
import { DecisionLogsPage } from './DecisionLogsPage';

const log = (namespace: string, name: string, recordCount: number, statusCounts: object[] = []) => ({
  namespace,
  log: { value: name },
  recordCount,
  statusCounts,
});

describe('DecisionLogsPage', () => {
  beforeEach(() => {
    window.history.replaceState(null, '', '/decisions');
    logsMock.mockReset();
  });
  afterEach(cleanup);

  it('groups logs by namespace with counts and a native status breakdown, linking each log', async () => {
    logsMock.mockResolvedValue({
      logs: [
        log('platform', 'adr', 3, [
          { status: 'DECISION_STATUS_ACCEPTED', count: 2 },
          { status: 'DECISION_STATUS_SUPERSEDED', count: 1 },
        ]),
        log('platform', 'Team ADRs', 1, [{ status: 'DECISION_STATUS_PROPOSED', count: 1 }]),
        log('payments', 'adr', 5),
      ],
      scope: { authorizedNamespaces: ['payments', 'platform'], revision: 'r1' },
    });
    render(<DecisionLogsPage />);

    const platform = await screen.findByRole('region', { name: /platform/ });
    expect(within(platform).getByText('2 logs · 4 records')).toBeDefined();
    expect(within(platform).getByRole('link', { name: 'adr' }).getAttribute('href')).toBe('/decisions/platform/adr');
    expect(within(platform).getByRole('link', { name: 'Team ADRs' }).getAttribute('href')).toBe(
      '/decisions/platform/Team%20ADRs',
    );
    const breakdown = within(platform).getByRole('list', { name: 'Records by native status in adr' });
    expect(within(breakdown).getByText('Accepted')).toBeDefined();
    expect(within(breakdown).getByText('Superseded')).toBeDefined();
    expect(screen.getByRole('region', { name: /payments/ })).toBeDefined();
    // Server order is kept: platform was returned before payments.
    const headings = screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent);
    expect(headings.findIndex((t) => t?.startsWith('platform'))).toBeLessThan(
      headings.findIndex((t) => t?.startsWith('payments')),
    );
  });

  it('has real table semantics', async () => {
    logsMock.mockResolvedValue({ logs: [log('platform', 'adr', 1)] });
    render(<DecisionLogsPage />);
    const table = await screen.findByRole('table', { name: /platform/ });
    expect(within(table).getAllByRole('columnheader')).toHaveLength(3);
    expect(within(table).getByRole('rowheader', { name: 'adr' })).toBeDefined();
  });

  it('forwards the branch in the request and log links', async () => {
    window.history.replaceState(null, '', '/decisions?branch=review');
    logsMock.mockResolvedValue({ logs: [log('platform', 'adr', 1)] });
    render(<DecisionLogsPage />);
    expect((await screen.findByRole('link', { name: 'adr' })).getAttribute('href')).toBe(
      '/decisions/platform/adr?branch=review',
    );
    expect(logsMock.mock.calls[0][1]).toMatchObject({ branch: 'review' });
  });

  it('says no logs are visible in the checked scope, and not that something failed', async () => {
    logsMock.mockResolvedValue({ logs: [], scope: { authorizedNamespaces: ['platform'], revision: 'r1' } });
    render(<DecisionLogsPage />);
    expect(screen.getByRole('status').textContent).toContain('Loading decision logs…');
    expect(await screen.findByText('No decision logs visible in the checked scope')).toBeDefined();
    expect(screen.queryByRole('status')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByText(/Checked scope: platform/)).toBeDefined();
  });

  it('does not present an incomplete empty result as an empty store', async () => {
    logsMock.mockResolvedValue({
      logs: [],
      incomplete: true,
      failures: [{ field: 'namespaces[payments]', message: 'lookup timed out', code: 4 }],
    });
    render(<DecisionLogsPage />);
    expect(await screen.findByText('No logs were returned, but the check was incomplete')).toBeDefined();
    expect(screen.queryByText('No decision logs visible in the checked scope')).toBeNull();
    const alert = screen.getByRole('alert', { name: 'Incomplete result' });
    expect(within(alert).getByText(/lookup timed out/)).toBeDefined();
    expect(within(alert).getByText(/code 4/)).toBeDefined();
  });

  it('shows what it did find next to an incomplete notice', async () => {
    logsMock.mockResolvedValue({ logs: [log('platform', 'adr', 1)], incomplete: true });
    render(<DecisionLogsPage />);
    expect(await screen.findByRole('link', { name: 'adr' })).toBeDefined();
    expect(screen.getByRole('alert', { name: 'Incomplete result' })).toBeDefined();
  });

  it('counts entries it could not show', async () => {
    logsMock.mockResolvedValue({ logs: [log('platform', 'adr', 1), { namespace: 'platform' }] });
    render(<DecisionLogsPage />);
    expect(await screen.findByText(/1 entry in the response could not be shown/)).toBeDefined();
  });

  it('distinguishes an unusable response from an empty scope', async () => {
    logsMock.mockResolvedValue({ logs: [{ namespace: 'platform' }] });
    render(<DecisionLogsPage />);
    expect(await screen.findByRole('heading', { name: 'Decision logs could not be displayed' })).toBeDefined();
    expect(screen.queryByText('No decision logs visible in the checked scope')).toBeNull();
  });

  it('shows the deprecated native status as a known badge', async () => {
    logsMock.mockResolvedValue({
      logs: [log('platform', 'adr', 1, [{ status: 'DECISION_STATUS_DEPRECATED', count: 1 }])],
    });
    render(<DecisionLogsPage />);
    const breakdown = await screen.findByRole('list', { name: 'Records by native status in adr' });
    expect(within(breakdown).getByText('Deprecated').getAttribute('data-known')).toBe('true');
  });

  it('degrades an unknown native status to an explicit unknown badge', async () => {
    logsMock.mockResolvedValue({
      logs: [log('platform', 'adr', 1, [{ status: 'DECISION_STATUS_ON_HOLD', count: 1 }])],
    });
    render(<DecisionLogsPage />);
    const badge = await screen.findByText(/Unknown value \(DECISION_STATUS_ON_HOLD\)/);
    expect(badge.getAttribute('data-known')).toBe('false');
  });

  it('says this server does not support decision logs on UNIMPLEMENTED', async () => {
    logsMock.mockRejectedValue(new ApiStatusError('unknown service', 501));
    render(<DecisionLogsPage />);
    const alert = await screen.findByRole('alert');
    expect(within(alert).getByText('This server does not support decision logs')).toBeDefined();
    // Not retryable: the deployment, not a transient fault, is the cause.
    expect(within(alert).queryByRole('button', { name: 'Retry' })).toBeNull();
  });

  it('shows a generic failure with its message and a working retry', async () => {
    logsMock.mockRejectedValueOnce(new ApiStatusError('upstream down', 502));
    logsMock.mockResolvedValue({ logs: [log('platform', 'adr', 1)] });
    render(<DecisionLogsPage />);
    const alert = await screen.findByRole('alert');
    expect(within(alert).getByText('upstream down')).toBeDefined();
    expect(screen.queryByText('No decision logs visible in the checked scope')).toBeNull();
    fireEvent.click(within(alert).getByRole('button', { name: 'Retry' }));
    expect(await screen.findByRole('link', { name: 'adr' })).toBeDefined();
  });

  it('shows a loading state, and aborts the fetch on unmount', async () => {
    let signal: AbortSignal | undefined;
    logsMock.mockImplementation((_request: unknown, opts: { signal: AbortSignal }) => {
      signal = opts.signal;
      return new Promise(() => {});
    });
    const view = render(<DecisionLogsPage />);
    expect(screen.getByText('Loading decision logs…')).toBeDefined();
    view.unmount();
    await waitFor(() => expect(signal?.aborted).toBe(true));
  });

  it('refuses a past changeset rather than showing current data as historical', async () => {
    window.history.replaceState(null, '', '/decisions?asOf=0192a7b0-0000-7000-8000-000000000000');
    render(<DecisionLogsPage />);
    expect(await screen.findByText('Past changesets are not supported here')).toBeDefined();
    expect(logsMock).not.toHaveBeenCalled();
  });

  it('offers no control that changes a log', async () => {
    logsMock.mockResolvedValue({ logs: [log('platform', 'adr', 1)] });
    render(<DecisionLogsPage />);
    await screen.findByRole('link', { name: 'adr' });
    const names = screen.getAllByRole('button').map((button) => button.textContent);
    expect(names).toEqual(['Refresh']);
  });
});
