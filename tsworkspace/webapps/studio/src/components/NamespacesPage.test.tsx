import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const registryMock = vi.hoisted(() => vi.fn());

vi.mock('@/lib/api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/lib/api')>();
  return {
    ...actual,
    api: {
      ...actual.api,
      namespaceRegistry: registryMock,
    },
  };
});

import { NamespacesPage } from './NamespacesPage';

const row = (over: Partial<Record<string, unknown>> = {}) => ({
  id: 'ns_0192abcd',
  name: 'billing',
  parent: 'acme',
  entityCount: 4,
  registered: true,
  ...over,
});

describe('NamespacesPage', () => {
  afterEach(cleanup);

  beforeEach(() => {
    registryMock.mockReset();
    registryMock.mockResolvedValue({ namespaces: [] });
  });

  it('shows the id, because it is what an agent move needs and nothing else reports it', async () => {
    registryMock.mockResolvedValue({ namespaces: [row()] });
    render(<NamespacesPage />);
    await waitFor(() => expect(screen.getByText('ns_0192abcd')).toBeDefined());
    expect(screen.getByText('acme')).toBeDefined();
    expect(screen.getByText('4')).toBeDefined();
  });

  it('calls out a namespace that holds entities but has no owner', async () => {
    registryMock.mockResolvedValue({
      namespaces: [row({ id: '', parent: '', registered: false, name: 'orphan' })],
    });
    render(<NamespacesPage />);

    // The point of the banner: a scoped key does not see this namespace at
    // all, and no other screen in the studio can tell you that.
    await waitFor(() => expect(screen.getByText('1 namespace holds entities but has no registry row')).toBeDefined());
    expect(screen.getByText('unregistered')).toBeDefined();
  });

  it('pluralizes the unowned banner when more than one namespace is unregistered', async () => {
    registryMock.mockResolvedValue({
      namespaces: [
        row({ id: '', parent: '', registered: false, name: 'orphan' }),
        row({ id: '', parent: '', registered: false, name: 'stray' }),
      ],
    });
    render(<NamespacesPage />);
    await waitFor(() => expect(screen.getByText('2 namespaces hold entities but have no registry row')).toBeDefined());
  });

  it('says nothing about unowned namespaces when every row has an owner', async () => {
    registryMock.mockResolvedValue({ namespaces: [row()] });
    render(<NamespacesPage />);
    await waitFor(() => expect(screen.getByText('billing')).toBeDefined());
    expect(screen.queryByText(/no registry row/i)).toBeNull();
  });

  it('offers no control that registers, claims, or moves a namespace', async () => {
    registryMock.mockResolvedValue({
      namespaces: [row(), row({ id: '', parent: '', registered: false, name: 'orphan' })],
    });
    render(<NamespacesPage />);
    await waitFor(() => expect(screen.getByText('billing')).toBeDefined());

    expect(screen.queryByRole('button', { name: /register/i })).toBeNull();
    expect(screen.queryByRole('button', { name: /claim/i })).toBeNull();
    expect(screen.queryByRole('button', { name: /move/i })).toBeNull();
    expect(screen.queryByLabelText('namespace name')).toBeNull();
    expect(screen.queryByLabelText('owner')).toBeNull();
  });

  it('still refreshes the registry on request', async () => {
    registryMock
      .mockResolvedValueOnce({ namespaces: [row()] })
      .mockResolvedValueOnce({ namespaces: [row({ name: 'shipping' })] });
    render(<NamespacesPage />);
    expect(screen.getByRole('status').textContent).toContain('Loading namespaces…');
    await screen.findByText('billing');
    expect(screen.queryByRole('status')).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));

    expect(screen.getByRole('status').textContent).toContain('Refreshing namespaces…');
    expect(screen.getByText('billing')).toBeDefined();
    await screen.findByText('shipping');
    expect(screen.queryByRole('status')).toBeNull();
    expect(screen.queryByText('billing')).toBeNull();
    expect(registryMock).toHaveBeenCalledTimes(2);
  });

  it('filters on the id as well as the name, so a minted id is findable', async () => {
    registryMock.mockResolvedValue({
      namespaces: [row(), row({ id: 'ns_ffff', name: 'shipping', parent: 'beta' })],
    });
    render(<NamespacesPage />);
    await waitFor(() => expect(screen.getByText('shipping')).toBeDefined());

    fireEvent.change(screen.getByLabelText('filter namespaces'), { target: { value: 'ns_ffff' } });

    expect(screen.getByText('shipping')).toBeDefined();
    expect(screen.queryByText('billing')).toBeNull();
  });

  it('tells apart an empty registry from a filter that matches nothing', async () => {
    render(<NamespacesPage />);
    await waitFor(() => expect(screen.getByText('No namespaces yet')).toBeDefined());
    expect(screen.queryByLabelText('filter namespaces')).toBeNull();
    cleanup();

    registryMock.mockResolvedValue({ namespaces: [row(), row({ id: 'ns_ffff', name: 'shipping' })] });
    render(<NamespacesPage />);
    await waitFor(() => expect(screen.getByText('shipping')).toBeDefined());
    fireEvent.change(screen.getByLabelText('filter namespaces'), { target: { value: 'nope' } });

    expect(screen.getByText('No namespace matches that filter')).toBeDefined();
    expect(screen.getByText(/Clear it to see all 2 namespaces/)).toBeDefined();
    expect(screen.queryByText('No namespaces yet')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Clear filter' }));
    expect(screen.getByLabelText('filter namespaces')).toBe(document.activeElement);
    expect(screen.getByText('billing')).toBeDefined();
    expect(screen.getByText('shipping')).toBeDefined();
  });

  it('hides a previous empty result while the registry is refreshing and on failure', async () => {
    render(<NamespacesPage />);
    await screen.findByText('No namespaces yet');
    registryMock.mockRejectedValueOnce(new Error('Refresh failed'));
    fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    expect(screen.getByText('Loading namespaces…')).toBeDefined();
    expect(screen.queryByText('No namespaces yet')).toBeNull();
    expect(await screen.findByText('Refresh failed')).toBeDefined();
    expect(screen.queryByText('No namespaces yet')).toBeNull();
  });

  it('ignores an empty response superseded by a refresh', async () => {
    let finishFirstRead = () => {};
    registryMock
      .mockReturnValueOnce(
        new Promise((resolve) => {
          finishFirstRead = () => resolve({ namespaces: [] });
        }),
      )
      .mockResolvedValueOnce({ namespaces: [row()] });
    render(<NamespacesPage />);
    fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    await screen.findByText('billing');
    await act(async () => finishFirstRead());
    expect(screen.getByText('billing')).toBeDefined();
    expect(screen.queryByText('No namespaces yet')).toBeNull();
  });

  it('shows the load failure instead of an empty registry', async () => {
    registryMock.mockRejectedValue(new Error('upstream unavailable'));
    render(<NamespacesPage />);
    await waitFor(() => expect(screen.getByText(/upstream unavailable/)).toBeDefined());
  });

  it('stops saying it is loading once the load has failed', async () => {
    registryMock.mockRejectedValue(new Error('upstream unavailable'));
    render(<NamespacesPage />);
    expect(screen.getByText('Loading namespaces…')).toBeDefined();
    await waitFor(() => expect(screen.getByText(/upstream unavailable/)).toBeDefined());
    expect(screen.queryByRole('status')).toBeNull();
  });
});
