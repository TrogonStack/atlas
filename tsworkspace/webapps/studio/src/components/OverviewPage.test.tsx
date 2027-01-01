import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@/lib/api', () => ({
  api: {
    overview: vi.fn(),
    search: vi.fn(),
    namespaceRegistry: vi.fn(),
    validateProject: vi.fn(),
  },
}));

vi.mock('@/components/canvas/DomainChartBoard', async () => {
  const { useIssues } = await import('@/components/IssuesProvider');
  return {
    DomainChartBoard: ({ onSelect }: { onSelect: (key: string) => void }) => (
      <button
        type="button"
        data-testid="domain-chart-board"
        data-findings={useIssues()
          .all.map((i) => i.code)
          .join(',')}
        onClick={() => onSelect('domain:market/trading@1')}
      >
        chart
      </button>
    ),
  };
});
vi.mock('@/components/canvas/ContextMapBoard', () => ({
  ContextMapBoard: () => <div data-testid="context-map-board" />,
}));

import { api } from '@/lib/api';
import { OverviewPage } from './OverviewPage';

const EMPTY_OVERVIEW = { entities: [] };

const registryWith = (entityCount: number) => ({
  namespaces: [{ id: '', name: 'shop', parent: '', entityCount, registered: false }],
});

const TWO_DOMAINS_OVERVIEW = {
  entities: [
    {
      domain: { id: { namespace: 'market', slug: 'trading', version: 1 }, title: 'Trading' },
    },
    {
      domain: { id: { namespace: 'market', slug: 'risk', version: 1 }, title: 'Risk' },
    },
  ],
};

// Simple in-memory localStorage stub to isolate test state.
function makeLocalStorageStub() {
  const store = new Map<string, string>();
  return {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => {
      store.set(key, value);
    },
    removeItem: (key: string) => {
      store.delete(key);
    },
    clear: () => {
      store.clear();
    },
    get length() {
      return store.size;
    },
    key: (index: number) => [...store.keys()][index] ?? null,
  };
}

describe('OverviewPage', () => {
  let localStorageStub: ReturnType<typeof makeLocalStorageStub>;

  beforeEach(() => {
    vi.clearAllMocks();
    localStorageStub = makeLocalStorageStub();
    vi.stubGlobal('localStorage', localStorageStub);
    // Reset the URL so state from a prior test's persistDomains call does not
    // leak into the next test's readUrlDomains() initialization.
    window.history.replaceState(null, '', '/');
    (api.overview as ReturnType<typeof vi.fn>).mockResolvedValue(EMPTY_OVERVIEW);
    (api.search as ReturnType<typeof vi.fn>).mockResolvedValue({ results: [] });
    (api.namespaceRegistry as ReturnType<typeof vi.fn>).mockResolvedValue(registryWith(1));
    (api.validateProject as ReturnType<typeof vi.fn>).mockResolvedValue({ reports: [] });
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    cleanup();
  });

  describe('search with nothing to find', () => {
    const search = () => screen.queryByPlaceholderText('Search models and entities');

    it('hides search when no namespace holds an entity', async () => {
      vi.mocked(api.namespaceRegistry).mockResolvedValue(registryWith(0));
      render(<OverviewPage />);
      await screen.findByText('No event models yet');
      await waitFor(() => expect(search()).toBeNull());
    });

    it('offers search for entities the overview does not list', async () => {
      render(<OverviewPage />);
      await screen.findByText('No event models yet');
      expect(search()).not.toBeNull();
    });

    it('keeps search when the counts cannot be read or belong to another branch', async () => {
      vi.mocked(api.namespaceRegistry).mockRejectedValue(new Error('forbidden'));
      render(<OverviewPage />);
      await screen.findByText('No event models yet');
      expect(search()).not.toBeNull();
      cleanup();

      vi.mocked(api.namespaceRegistry).mockResolvedValue(registryWith(0));
      window.history.replaceState(null, '', '/?branch=review');
      render(<OverviewPage />);
      await screen.findByText('No event models yet');
      expect(search()).not.toBeNull();
    });
  });

  describe('search debounce', () => {
    beforeEach(() => {
      vi.useFakeTimers();
    });

    it('does not fire a search before the debounce delay', () => {
      render(<OverviewPage />);
      const input = screen.getByPlaceholderText('Search models and entities');

      fireEvent.change(input, { target: { value: 'or' } });
      expect(api.search).not.toHaveBeenCalled();

      fireEvent.change(input, { target: { value: 'ord' } });
      expect(api.search).not.toHaveBeenCalled();
    });

    it('only reports no matches after the active search finishes', async () => {
      vi.mocked(api.search).mockImplementationOnce(
        () => new Promise((resolve) => setTimeout(() => resolve({ results: [] }), 100)),
      );
      render(<OverviewPage />);
      const input = screen.getByPlaceholderText('Search models and entities');

      fireEvent.change(input, { target: { value: 'order' } });
      expect(screen.getByRole('status').textContent).toContain('Searching models and entities…');
      expect(screen.queryByText(/No matches/)).toBeNull();

      await act(async () => {
        await vi.advanceTimersByTimeAsync(200);
      });
      expect(api.search).toHaveBeenCalledTimes(1);
      expect(screen.queryByText(/No matches/)).toBeNull();

      await act(async () => {
        await vi.advanceTimersByTimeAsync(100);
      });
      expect(screen.getByText('No matches for “order”')).toBeDefined();
      expect(screen.queryByRole('status')).toBeNull();
      expect(screen.queryByText(/Search Results/)).toBeNull();

      fireEvent.change(input, { target: { value: 'orders' } });
      expect(screen.queryByText(/No matches/)).toBeNull();
      expect(screen.getByText('Searching models and entities…')).toBeDefined();
    });

    it('searches the current branch after the 200 ms debounce window', async () => {
      window.history.replaceState(null, '', '/?branch=review');
      render(<OverviewPage />);
      const input = screen.getByPlaceholderText('Search models and entities');

      fireEvent.change(input, { target: { value: 'order' } });
      expect(api.search).not.toHaveBeenCalled();

      await act(async () => {
        await vi.runAllTimersAsync();
      });

      expect(api.search).toHaveBeenCalledWith(
        'order',
        undefined,
        expect.objectContaining({ signal: expect.any(AbortSignal), branch: 'review' }),
      );
    });

    it('links results to their model on the current branch and leaves unmapped results as text', async () => {
      window.history.replaceState(null, '', '/?branch=review');
      const placed = { namespace: 'shop', slug: 'order.placed', version: 1 };
      (api.overview as ReturnType<typeof vi.fn>).mockResolvedValue({
        entities: [
          {
            eventModel: {
              id: { namespace: 'shop', slug: 'orders', version: 1 },
              title: 'Orders',
              members: [{ kind: 'ENTITY_KIND_EVENT', id: placed }],
            },
          },
        ],
      });
      (api.search as ReturnType<typeof vi.fn>).mockResolvedValue({
        results: [
          { entity: { event: { id: placed, title: 'Order Placed' } } },
          { entity: { event: { id: { ...placed, slug: 'order.expired' }, title: 'Order Expired' } } },
        ],
      });
      render(<OverviewPage />);
      fireEvent.change(screen.getByPlaceholderText('Search models and entities'), { target: { value: 'order' } });
      await act(async () => {
        await vi.advanceTimersByTimeAsync(200);
      });

      const link = screen.getByRole('link', { name: /Order Placed/ });
      expect(link.getAttribute('href')).toBe('/em/shop/orders?focus=event%3Ashop%2Forder.placed&branch=review');
      expect(within(link).getByText('shop/order.placed@v1')).toBeDefined();
      expect(within(link).getByText('in Orders')).toBeDefined();
      expect(screen.getByText('Order Expired')).toBeDefined();
      expect(screen.queryByRole('link', { name: /Order Expired/ })).toBeNull();
    });

    it('resets the debounce timer when the input changes quickly', async () => {
      render(<OverviewPage />);
      const input = screen.getByPlaceholderText('Search models and entities');

      fireEvent.change(input, { target: { value: 'ord' } });
      await act(async () => {
        await vi.advanceTimersByTimeAsync(100);
      });

      fireEvent.change(input, { target: { value: 'order' } });
      await act(async () => {
        await vi.advanceTimersByTimeAsync(100);
      });

      // First debounce was cancelled; still no call.
      expect(api.search).not.toHaveBeenCalled();

      await act(async () => {
        await vi.runAllTimersAsync();
      });

      expect(api.search).toHaveBeenCalledTimes(1);
      expect(api.search).toHaveBeenCalledWith('order', undefined, expect.anything());
    });

    it('clears search results when the query drops below 2 characters', async () => {
      (api.search as ReturnType<typeof vi.fn>).mockResolvedValue({
        results: [
          {
            entity: {
              event: {
                id: { namespace: 'shop', slug: 'order.placed', version: 1 },
                title: 'Order Placed',
              },
            },
          },
        ],
      });

      render(<OverviewPage />);
      const input = screen.getByPlaceholderText('Search models and entities');

      fireEvent.change(input, { target: { value: 'order' } });

      await act(async () => {
        await vi.runAllTimersAsync();
        await Promise.resolve();
      });

      expect(screen.getByText(/Search Results/)).toBeDefined();

      fireEvent.change(input, { target: { value: '' } });
      await act(async () => {
        await vi.runAllTimersAsync();
      });

      expect(screen.queryByText(/Search Results/)).toBeNull();
    });

    it('drops a failed search error as soon as the query moves on', async () => {
      (api.search as ReturnType<typeof vi.fn>).mockRejectedValueOnce(new Error('search backend down'));
      render(<OverviewPage />);
      const input = screen.getByPlaceholderText('Search models and entities');

      fireEvent.change(input, { target: { value: 'order' } });
      await act(async () => {
        await vi.runAllTimersAsync();
      });
      expect(screen.getByRole('alert').textContent).toBe('search backend down');
      expect(screen.queryByText(/No matches/)).toBeNull();
      expect(screen.queryByText(/Searching/)).toBeNull();

      fireEvent.change(input, { target: { value: 'o' } });
      fireEvent.change(input, { target: { value: 'orders' } });
      expect(screen.getByText('Searching models and entities…')).toBeDefined();
      expect(screen.queryByRole('alert')).toBeNull();

      await act(async () => {
        await vi.runAllTimersAsync();
      });
      expect(api.search).toHaveBeenCalledTimes(2);
      expect(screen.queryByRole('alert')).toBeNull();
    });
  });

  describe('domain filter behavior', () => {
    // These tests use real timers; the overview fetch is resolved via act + flushPromises.
    async function renderWithDomains() {
      (api.overview as ReturnType<typeof vi.fn>).mockResolvedValue(TWO_DOMAINS_OVERVIEW);
      render(<OverviewPage />);
      // Flush the overview useEffect promise.
      await act(async () => {
        await new Promise<void>((resolve) => setTimeout(resolve, 0));
      });
    }

    it('shows domain filter buttons when multiple domains are loaded', async () => {
      await renderWithDomains();
      const domains = within(screen.getByRole('group', { name: 'Domains' }));
      expect(domains.getByRole('button', { name: 'Trading', pressed: false })).toBeDefined();
      expect(domains.getByRole('button', { name: 'Risk', pressed: false })).toBeDefined();
    });

    it('activates domain filter and shows a clear button', async () => {
      await renderWithDomains();
      expect(screen.queryByRole('button', { name: 'Clear' })).toBeNull();
      fireEvent.click(screen.getByRole('button', { name: 'Trading' }));
      expect(screen.getByRole('button', { name: 'Trading', pressed: true })).toBeDefined();
      expect(screen.getByRole('button', { name: 'Risk', pressed: false })).toBeDefined();
      expect(screen.getByRole('button', { name: 'Clear' })).toBeDefined();
      expect(window.location.search).toBe('?domain=trading');
    });

    it('clears a filter with no matching models from the empty state', async () => {
      vi.mocked(api.overview).mockResolvedValue({
        entities: [
          ...TWO_DOMAINS_OVERVIEW.entities,
          { eventModel: { id: { namespace: 'shop', slug: 'orders', version: 1 }, title: 'Orders' } },
        ],
      });
      render(<OverviewPage />);
      fireEvent.click(await screen.findByRole('button', { name: 'Trading' }));
      expect(screen.getByText('No event models in the selected domain')).toBeDefined();
      expect(screen.queryByText('No event models yet')).toBeNull();
      expect(screen.queryByText('trogon-atlas apply')).toBeNull();
      expect(screen.queryByRole('heading', { name: /Event Models/ })).toBeNull();

      fireEvent.click(screen.getByRole('button', { name: 'Clear filters' }));
      expect(screen.getByRole('region', { name: 'Event models' })).toBeDefined();
      expect(screen.queryByRole('heading', { name: /Event models \(/i })).toBeNull();
      expect(screen.getByRole('link', { name: /Orders/ }).getAttribute('href')).toBe('/em/shop/orders');
      expect(window.location.search).toBe('');
    });

    it('drops stale domain filters when the overview has no domains', async () => {
      window.history.replaceState(null, '', '/?domain=removed&branch=review');
      vi.mocked(api.overview).mockResolvedValue({
        entities: [{ eventModel: { id: { namespace: 'shop', slug: 'orders', version: 1 }, title: 'Orders' } }],
      });
      render(<OverviewPage />);
      expect(await screen.findByRole('link', { name: /Orders/ })).toBeDefined();
      expect(window.location.search).toBe('?branch=review');
      expect(screen.queryByText('No event models in the selected domain')).toBeNull();
    });

    it('toggles a domain off on second click', async () => {
      await renderWithDomains();
      fireEvent.click(screen.getByRole('button', { name: 'Trading' }));
      fireEvent.click(screen.getByRole('button', { name: 'Trading', pressed: true }));
      expect(screen.getByRole('button', { name: 'Trading', pressed: false })).toBeDefined();
      expect(screen.queryByRole('button', { name: 'Clear' })).toBeNull();
      expect(window.location.search).toBe('');
    });

    it('clears all domain filters via the clear button', async () => {
      await renderWithDomains();

      fireEvent.click(screen.getByRole('button', { name: 'Trading' }));
      fireEvent.click(screen.getByRole('button', { name: 'Risk' }));
      expect(screen.getAllByRole('button', { pressed: true })).toHaveLength(2);
      fireEvent.click(screen.getByRole('button', { name: 'Clear' }));
      expect(screen.getAllByRole('button', { pressed: false })).toHaveLength(2);
      expect(screen.queryByRole('button', { name: 'Clear' })).toBeNull();
      expect(window.location.search).toBe('');
    });
  });

  describe('one view at a time', () => {
    async function renderOverview() {
      render(<OverviewPage />);
      await act(async () => {
        await new Promise<void>((resolve) => setTimeout(resolve, 0));
      });
    }

    it('lands on the model list, with no board above it', async () => {
      await renderOverview();
      expect(screen.getByRole('tab', { name: 'Models', selected: true })).toBeDefined();
      expect(screen.getByRole('heading', { level: 2, name: 'No event models yet' })).toBeDefined();
      expect(screen.getByText('EventModel')).toBeDefined();
      expect(screen.getByText('trogon-atlas apply')).toBeDefined();
      expect(screen.queryByRole('heading', { name: /Event Models/ })).toBeNull();
      expect(screen.queryByTestId('domain-chart-board')).toBeNull();
      expect(screen.queryByTestId('context-map-board')).toBeNull();
    });

    it('swaps the list for the chosen board instead of stacking them', async () => {
      await renderOverview();

      fireEvent.click(screen.getByRole('tab', { name: 'Domain chart' }));
      expect(screen.getByTestId('domain-chart-board')).toBeDefined();
      expect(screen.queryByText('No event models yet')).toBeNull();
      expect(window.location.search).toBe('?mode=chart');

      fireEvent.click(screen.getByRole('tab', { name: 'Contexts' }));
      expect(screen.getByTestId('context-map-board')).toBeDefined();
      expect(screen.queryByTestId('domain-chart-board')).toBeNull();
      expect(screen.queryByText('No event models yet')).toBeNull();

      fireEvent.click(screen.getByRole('tab', { name: 'Models' }));
      expect(screen.getByText('No event models yet')).toBeDefined();
      expect(screen.queryByRole('heading', { name: /Event Models/ })).toBeNull();
      expect(screen.queryByTestId('context-map-board')).toBeNull();
      expect(window.location.search).toBe('');
    });

    it('says the store has no event models only once the overview has loaded', async () => {
      let resolveOverview: (value: { entities: unknown[] }) => void = () => {};
      (api.overview as ReturnType<typeof vi.fn>).mockReturnValue(
        new Promise((resolve) => {
          resolveOverview = resolve;
        }),
      );
      render(<OverviewPage />);
      expect(screen.queryByText('No event models yet')).toBeNull();

      await act(async () => {
        resolveOverview(EMPTY_OVERVIEW);
        await new Promise<void>((resolve) => setTimeout(resolve, 0));
      });
      expect(screen.getByText('No event models yet')).toBeDefined();
    });

    it.each(['models', 'chart', 'contexts'])(
      'shows a load failure without loading or empty content in %s',
      async (mode) => {
        window.history.replaceState(null, '', `/?mode=${mode}`);
        vi.mocked(api.overview).mockRejectedValueOnce(new Error('cannot read overview'));
        render(<OverviewPage />);
        expect(screen.getByRole('status').textContent).toContain('Loading overview…');
        expect((await screen.findByRole('alert')).textContent).toBe('cannot read overview');
        expect(screen.queryByText(/Loading/)).toBeNull();
        expect(screen.queryByText('No event models yet')).toBeNull();
      },
    );

    it('names the query when a search finds nothing and returns focus on clear', async () => {
      vi.useFakeTimers();
      render(<OverviewPage />);
      fireEvent.change(screen.getByPlaceholderText('Search models and entities'), { target: { value: 'order' } });
      await act(async () => {
        await vi.runAllTimersAsync();
      });
      expect(screen.getByText('No matches for “order”')).toBeDefined();
      expect(screen.getByText(/get back to the models view/)).toBeDefined();
      expect(screen.queryByText('trogon-atlas apply')).toBeNull();

      fireEvent.click(screen.getByRole('button', { name: 'Clear search' }));
      expect(screen.getByText('No event models yet')).toBeDefined();
      expect(screen.getByText('trogon-atlas apply')).toBeDefined();
      expect(document.activeElement).toBe(screen.getByPlaceholderText('Search models and entities'));
    });

    it('shows search results in place of a board, and picking a view clears the search', async () => {
      vi.useFakeTimers();
      render(<OverviewPage />);
      await act(async () => {
        await vi.runAllTimersAsync();
      });
      fireEvent.click(screen.getByRole('tab', { name: 'Domain chart' }));
      const input = screen.getByPlaceholderText('Search models and entities');

      fireEvent.change(input, { target: { value: 'order' } });
      await act(async () => {
        await vi.runAllTimersAsync();
      });
      expect(screen.getByText('No matches for “order”')).toBeDefined();
      expect(screen.queryByTestId('domain-chart-board')).toBeNull();

      fireEvent.click(screen.getByRole('tab', { name: 'Contexts' }));
      expect(screen.queryByText('No matches for “order”')).toBeNull();
      expect((input as HTMLInputElement).value).toBe('');
      expect(screen.getByTestId('context-map-board')).toBeDefined();
    });
  });

  describe('models grouped by owner', () => {
    const em = (namespace: string, slug: string) => ({
      eventModel: { id: { namespace, slug, version: 1 }, title: slug },
    });
    const reg = (name: string, parent: string) => ({ id: name, name, parent, entityCount: 1, registered: true });

    beforeEach(() => {
      (api.overview as ReturnType<typeof vi.fn>).mockResolvedValue({
        entities: [em('acme-orders', 'checkout'), em('acme-probe', 'probe'), em('other-ns', 'misc')],
      });
    });

    it('puts namespaces that share a registry parent under one owner section', async () => {
      (api.namespaceRegistry as ReturnType<typeof vi.fn>).mockResolvedValue({
        namespaces: [reg('acme-orders', 'acme'), reg('acme-probe', 'acme'), reg('other-ns', '')],
      });
      const { container } = render(<OverviewPage />);
      await act(async () => {
        await new Promise<void>((resolve) => setTimeout(resolve, 0));
      });
      const sections = [...container.querySelectorAll('details')];
      expect(sections).toHaveLength(2);
      const acme = within(sections[0]);
      expect(acme.getByText('acme')).toBeDefined();
      expect(acme.getByText('2 namespaces · 2 models')).toBeDefined();
      expect(acme.getByRole('heading', { name: 'acme-orders 1 model' })).toBeDefined();
      expect(acme.getByRole('heading', { name: 'acme-probe 1 model' })).toBeDefined();
      expect(acme.getByRole('link', { name: /checkout/ }).getAttribute('href')).toBe('/em/acme-orders/checkout');
      expect(within(sections[1]).getByText('default')).toBeDefined();
      expect(within(sections[1]).getByRole('heading', { name: 'other-ns 1 model' })).toBeDefined();
    });

    it('still lists every namespace when the registry cannot be read', async () => {
      (api.namespaceRegistry as ReturnType<typeof vi.fn>).mockRejectedValue(new Error('forbidden'));
      const { container } = render(<OverviewPage />);
      await act(async () => {
        await new Promise<void>((resolve) => setTimeout(resolve, 0));
      });
      expect(container.querySelectorAll('details')).toHaveLength(0);
      expect([...container.querySelectorAll('h2')].map((h) => h.firstChild?.textContent)).toEqual([
        'acme-orders',
        'acme-probe',
        'other-ns',
      ]);
    });
  });

  it('surfaces a domain charter when a domain chart node is selected', async () => {
    (api.overview as ReturnType<typeof vi.fn>).mockResolvedValue({
      entities: [
        {
          domain: {
            id: { namespace: 'market', slug: 'trading', version: 1 },
            title: 'Trading',
            doc: 'The trading charter.',
          },
        },
        {
          domain: { id: { namespace: 'market', slug: 'risk', version: 1 }, title: 'Risk' },
        },
      ],
    });
    render(<OverviewPage />);
    await act(async () => {
      await new Promise<void>((resolve) => setTimeout(resolve, 0));
    });
    fireEvent.click(screen.getByRole('tab', { name: 'Domain chart' }));
    fireEvent.click(screen.getByTestId('domain-chart-board'));
    expect(await screen.findByText('The trading charter.')).toBeDefined();
  });

  describe('domain chart findings', () => {
    const PROJECT_OVERVIEW = {
      entities: [
        {
          domain: {
            id: { namespace: 'market', slug: 'trading', version: 1 },
            title: 'Trading',
            project: { id: { namespace: 'acme', slug: 'acme', version: 1 } },
          },
        },
        { domain: { id: { namespace: 'market', slug: 'risk', version: 1 }, title: 'Risk' } },
      ],
    };
    const STRATEGIC_REPORT = {
      reports: [
        {
          issues: [
            {
              severity: 'SEVERITY_WARNING',
              code: 'DOMAIN_IN_CONTEXT_NAMESPACE',
              message: 'misplaced',
              subject: { kind: 'ENTITY_KIND_DOMAIN', id: { namespace: 'market', slug: 'trading', version: '1' } },
            },
          ],
        },
      ],
    };

    async function openChart() {
      render(<OverviewPage />);
      await act(async () => {
        await new Promise<void>((resolve) => setTimeout(resolve, 0));
      });
      fireEvent.click(screen.getByRole('tab', { name: 'Domain chart' }));
      await act(async () => {
        await new Promise<void>((resolve) => setTimeout(resolve, 0));
      });
    }

    it('validates each project once, each domain without a project by itself and by namespace, on the current branch', async () => {
      window.history.replaceState(null, '', '/?branch=feature-x');
      (api.overview as ReturnType<typeof vi.fn>).mockResolvedValue(PROJECT_OVERVIEW);
      await openChart();

      const calls = (api.validateProject as ReturnType<typeof vi.fn>).mock.calls;
      expect(calls.map(([scope]) => scope)).toEqual([
        { projectNamespace: 'acme', projectSlug: 'acme', projectVersion: '1' },
        { domainNamespace: 'market', domainSlug: 'risk', domainVersion: '1' },
        { namespace: 'market' },
      ]);
      for (const [, opts] of calls) expect(opts).toEqual(expect.objectContaining({ branch: 'feature-x' }));
    });

    it('loads findings when opening Contexts directly and reuses them on the Domain chart', async () => {
      window.history.replaceState(null, '', '/?mode=contexts');
      vi.mocked(api.overview).mockResolvedValue(PROJECT_OVERVIEW);
      vi.mocked(api.validateProject).mockResolvedValue(STRATEGIC_REPORT);
      render(<OverviewPage />);
      await screen.findByTestId('context-map-board');
      await waitFor(() => expect(api.validateProject).toHaveBeenCalledTimes(3));
      fireEvent.click(screen.getByRole('tab', { name: 'Domain chart' }));
      await waitFor(() =>
        expect(screen.getByTestId('domain-chart-board').getAttribute('data-findings')).toBe(
          'DOMAIN_IN_CONTEXT_NAMESPACE',
        ),
      );
      expect(api.validateProject).toHaveBeenCalledTimes(3);
    });

    it('hands the server findings to the chart', async () => {
      (api.overview as ReturnType<typeof vi.fn>).mockResolvedValue(PROJECT_OVERVIEW);
      (api.validateProject as ReturnType<typeof vi.fn>).mockResolvedValue(STRATEGIC_REPORT);
      await openChart();
      expect(screen.getByTestId('domain-chart-board').getAttribute('data-findings')).toBe(
        'DOMAIN_IN_CONTEXT_NAMESPACE',
      );
    });

    it('renders the chart without findings when validation fails', async () => {
      (api.overview as ReturnType<typeof vi.fn>).mockResolvedValue(PROJECT_OVERVIEW);
      (api.validateProject as ReturnType<typeof vi.fn>).mockRejectedValue(new Error('unavailable'));
      await openChart();
      expect(screen.getByTestId('domain-chart-board').getAttribute('data-findings')).toBe('');
    });
  });
});
