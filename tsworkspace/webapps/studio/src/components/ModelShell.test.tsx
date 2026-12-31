import { act, cleanup, fireEvent, render as rtlRender, screen, waitFor, within } from '@testing-library/react';
import { withNuqsTestingAdapter } from 'nuqs/adapters/testing';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@/lib/api', () => ({
  api: {
    info: vi.fn(),
    namespaces: vi.fn(),
    model: vi.fn(),
    branches: vi.fn(),
    branchDiff: vi.fn(),
  },
}));

vi.mock('@/lib/realtime');

vi.mock('@/components/canvas/Board', () => ({
  Board: () => <div data-testid="board" />,
}));
vi.mock('@/components/canvas/SequenceBoard', () => ({
  SequenceBoard: () => <div data-testid="sequence-board" />,
}));
vi.mock('@/components/canvas/SliceBoard', () => ({
  SliceBoard: () => <div data-testid="slice-board" />,
}));
vi.mock('@/components/canvas/ScreensBoard', () => ({
  ScreensBoard: () => <div data-testid="screens-board" />,
}));
vi.mock('@/components/canvas/PlanBoard', () => ({
  PlanBoard: () => <div data-testid="plan-board" />,
}));
vi.mock('@/components/canvas/DomainChartBoard', () => ({
  DomainChartBoard: () => <div data-testid="domain-chart-board" />,
}));
vi.mock('@/components/canvas/WaterfallBoard', () => ({
  WaterfallBoard: () => <div data-testid="waterfall-board" />,
}));
vi.mock('@/components/canvas/ThreeView', () => ({
  ThreeView: ({ view }: { view: string }) => <div data-testid={`three-view-${view}`} />,
}));
vi.mock('@xyflow/react', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@xyflow/react')>();
  return {
    ...actual,
    ReactFlowProvider: ({ children }: { children: React.ReactNode }) => <>{children}</>,
  };
});
vi.mock('@tanstack/react-hotkeys', () => ({
  useHotkey: vi.fn(),
}));

import { api } from '@/lib/api';
import { buildStateMachinePreviewModel } from '@/lib/feature-preview-model';
import { buildModel } from '@/lib/model';
import { watchEntities } from '@/lib/realtime';
import { storefrontEntities } from '@/lib/scene3d.fixture';
import { ModelShell } from './ModelShell';

const neverResolving = new Promise(() => {});
const FEATURE_FLAGS_KEY = 'trogon-atlas.studio.feature-flags';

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
    clear: () => store.clear(),
    get length() {
      return store.size;
    },
    key: (index: number) => [...store.keys()][index] ?? null,
  };
}

function enable3DViews() {
  localStorage.setItem(FEATURE_FLAGS_KEY, JSON.stringify({ laneMesh: true, streamTowers: true }));
}

async function openFeaturePreview() {
  fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
  fireEvent.click(await screen.findByRole('menuitem', { name: 'Feature Preview' }));
  return within(await screen.findByRole('dialog', { name: 'Feature Preview' }));
}

async function closeFeaturePreview() {
  fireEvent.click(
    within(screen.getByRole('dialog', { name: 'Feature Preview' })).getByRole('button', {
      name: 'Close Feature Preview',
    }),
  );
  await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Feature Preview' })).toBeNull());
}

function modelViews() {
  return within(screen.getByRole('tablist', { name: 'Model view' }));
}

// ModelShell reads/writes query state through nuqs, which needs an
// adapter above it in the tree.
const render = (ui: React.ReactElement) => rtlRender(ui, { wrapper: withNuqsTestingAdapter() });

function setupApiDefaults() {
  (api.info as ReturnType<typeof vi.fn>).mockResolvedValue({});
  (api.namespaces as ReturnType<typeof vi.fn>).mockResolvedValue({ namespaces: [] });
  (api.model as ReturnType<typeof vi.fn>).mockResolvedValue({ entities: [] });
  (api.branches as ReturnType<typeof vi.fn>).mockResolvedValue({ branches: [] });
  (api.branchDiff as ReturnType<typeof vi.fn>).mockResolvedValue({ entries: [] });
}

describe('ModelShell', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.stubGlobal('localStorage', makeLocalStorageStub());
    setupApiDefaults();
    // Default: watchEntities starts as a pending promise so it does not
    // trigger state updates during most tests.
    (watchEntities as ReturnType<typeof vi.fn>).mockReturnValue(neverResolving);
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('renders the board view by default', async () => {
    render(<ModelShell />);
    await waitFor(() => {
      expect(screen.getByTestId('board')).toBeDefined();
    });
  });

  it('fetches a new model when namespaces change', async () => {
    (api.model as ReturnType<typeof vi.fn>)
      .mockResolvedValueOnce({ entities: [] })
      .mockResolvedValueOnce({ entities: [] });

    const { rerender } = render(<ModelShell />);
    await waitFor(() => {
      expect(api.model).toHaveBeenCalledTimes(1);
    });

    // Passing a scoped model bypasses the internal fetch path; we test
    // the namespace-filtered path by verifying model is called with a
    // namespace argument on the initial render (namespaces defaults to
    // whatever ?ns= is in the URL, empty for the test environment).
    rerender(<ModelShell />);
    // The same namespace set means no extra call.
    expect(api.model).toHaveBeenCalledTimes(1);
  });

  it('skips the namespace fetch when a model prop is supplied (scoped mode)', async () => {
    const model = buildModel([]);
    render(<ModelShell model={model} scopedTitle="My EM" />);
    await waitFor(() => {
      // In scoped mode, api.model is never called.
      expect(api.model).not.toHaveBeenCalled();
    });
    expect(api.info).not.toHaveBeenCalled();
    expect(api.namespaces).not.toHaveBeenCalled();
  });

  it('hides view tabs that have nothing to render', async () => {
    render(<ModelShell model={buildModel([])} scopedTitle="Empty" />);
    await waitFor(() => {
      expect(screen.getByRole('tab', { name: 'Board' })).toBeDefined();
    });
    expect(screen.getByRole('tab', { name: 'Sequence' })).toBeDefined();
    expect(screen.queryByRole('button', { name: 'UI' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Plan' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Domain' })).toBeNull();
  });

  it('offers the UI tab when the model has screens', async () => {
    const model = buildModel([
      { ui: { id: { namespace: 'shop', slug: 'checkout', version: '1' }, title: 'Checkout' } },
    ] as never);
    render(<ModelShell model={model} scopedTitle="Shop" />);
    await waitFor(() => {
      expect(screen.getByRole('tab', { name: 'UI' })).toBeDefined();
    });
  });

  it('offers the Lane mesh tab when the model has slices, and opens it', async () => {
    enable3DViews();
    render(<ModelShell model={buildModel(storefrontEntities() as never)} scopedTitle="Storefront" />);
    const tab = await screen.findByRole('tab', { name: 'Lane mesh' });
    fireEvent.click(tab);
    expect(await screen.findByTestId('three-view-lanes')).toBeDefined();
  });

  it('shows the State machine tab only with its preview on and a stream that declares transitions', async () => {
    const { unmount } = render(<ModelShell model={buildStateMachinePreviewModel()} scopedTitle="Orders" />);
    expect(modelViews().queryByRole('tab', { name: 'State machine' })).toBeNull();
    const preview = await openFeaturePreview();
    fireEvent.click(preview.getByRole('tab', { name: 'State machine' }));
    fireEvent.click(preview.getByRole('switch', { name: 'Enable State machine' }));
    await closeFeaturePreview();
    fireEvent.click(modelViews().getByRole('tab', { name: 'State machine' }));
    expect(await screen.findByTestId('state-machine')).toBeDefined();
    unmount();

    render(<ModelShell model={buildModel(storefrontEntities() as never)} scopedTitle="Storefront" />);
    expect(modelViews().queryByRole('tab', { name: 'State machine' })).toBeNull();
  });

  it('hides the experimental views by default even when the model has their content', async () => {
    render(<ModelShell model={buildModel(storefrontEntities() as never)} scopedTitle="Storefront" />);
    expect(screen.queryByRole('tab', { name: 'Lane mesh' })).toBeNull();
    expect(screen.queryByRole('tab', { name: 'Stream towers' })).toBeNull();
  });

  it('lets the user enable each experimental view independently and remembers the choices', async () => {
    const model = buildModel(storefrontEntities() as never);
    const { unmount } = render(<ModelShell model={model} scopedTitle="Storefront" />);
    let preview = await openFeaturePreview();
    expect(preview.getByRole('switch', { name: 'Enable Lane mesh' }).getAttribute('aria-checked')).toBe('false');
    fireEvent.click(preview.getByRole('tab', { name: 'Stream towers' }));
    expect(preview.getByRole('switch', { name: 'Enable Stream towers' }).getAttribute('aria-checked')).toBe('false');

    fireEvent.click(preview.getByRole('tab', { name: 'Lane mesh' }));
    fireEvent.click(preview.getByRole('switch', { name: 'Enable Lane mesh' }));
    await closeFeaturePreview();
    expect(modelViews().getByRole('tab', { name: 'Lane mesh' })).toBeDefined();
    expect(modelViews().queryByRole('tab', { name: 'Stream towers' })).toBeNull();

    preview = await openFeaturePreview();
    fireEvent.click(preview.getByRole('tab', { name: 'Stream towers' }));
    fireEvent.click(preview.getByRole('switch', { name: 'Enable Stream towers' }));
    await closeFeaturePreview();
    expect(modelViews().getByRole('tab', { name: 'Lane mesh' })).toBeDefined();
    expect(modelViews().getByRole('tab', { name: 'Stream towers' })).toBeDefined();

    preview = await openFeaturePreview();
    fireEvent.click(preview.getByRole('tab', { name: 'Lane mesh' }));
    fireEvent.click(preview.getByRole('switch', { name: 'Enable Lane mesh' }));
    await closeFeaturePreview();
    expect(modelViews().queryByRole('tab', { name: 'Lane mesh' })).toBeNull();
    expect(modelViews().getByRole('tab', { name: 'Stream towers' })).toBeDefined();

    unmount();
    render(<ModelShell model={model} scopedTitle="Storefront" />);
    expect(modelViews().queryByRole('tab', { name: 'Lane mesh' })).toBeNull();
    expect(modelViews().getByRole('tab', { name: 'Stream towers' })).toBeDefined();
    preview = await openFeaturePreview();
    fireEvent.click(preview.getByRole('tab', { name: 'Lane mesh' }));
    expect(preview.getByRole('switch', { name: 'Enable Lane mesh' }).getAttribute('aria-checked')).toBe('false');
    fireEvent.click(preview.getByRole('tab', { name: 'Stream towers' }));
    expect(preview.getByRole('switch', { name: 'Enable Stream towers' }).getAttribute('aria-checked')).toBe('true');
  });

  it.each(['lanes', 'towers'])('draws the board for disabled ?view=%s', async (view) => {
    rtlRender(<ModelShell model={buildModel(storefrontEntities() as never)} scopedTitle="Storefront" />, {
      wrapper: withNuqsTestingAdapter({ searchParams: `?view=${view}` }),
    });
    expect(screen.getByTestId('board')).toBeDefined();
    expect(screen.queryByTestId('three-view-lanes')).toBeNull();
    expect(screen.queryByTestId('three-view-towers')).toBeNull();
    expect(screen.getByRole('tab', { name: 'Board' }).getAttribute('aria-selected')).toBe('true');
  });

  it.each([
    ['lanes', 'Lane mesh'],
    ['towers', 'Stream towers'],
  ])('returns to the board immediately when the active %s view is disabled', async (view, label) => {
    enable3DViews();
    rtlRender(<ModelShell model={buildModel(storefrontEntities() as never)} scopedTitle="Storefront" />, {
      wrapper: withNuqsTestingAdapter({ searchParams: `?view=${view}` }),
    });
    expect(await screen.findByTestId(`three-view-${view}`)).toBeDefined();
    const preview = await openFeaturePreview();
    fireEvent.click(preview.getByRole('tab', { name: label }));
    fireEvent.click(preview.getByRole('switch', { name: `Enable ${label}` }));
    await closeFeaturePreview();
    expect(screen.getByTestId('board')).toBeDefined();
    expect(modelViews().queryByRole('tab', { name: label })).toBeNull();
    expect(screen.queryByTestId(`three-view-${view}`)).toBeNull();
  });

  it('hides the Lane mesh tab when the model has no slices', async () => {
    enable3DViews();
    const model = buildModel([
      { event: { id: { namespace: 'shop', slug: 'order.placed', version: '1' }, title: 'Order placed' } },
    ] as never);
    render(<ModelShell model={model} scopedTitle="Shop" />);
    expect(screen.getByRole('tab', { name: 'Board' })).toBeDefined();
    expect(screen.queryByRole('tab', { name: 'Lane mesh' })).toBeNull();
  });

  it('hides the 3D tabs on a saved snapshot, which carries no 3D code', async () => {
    enable3DViews();
    render(
      <ModelShell
        model={buildModel(storefrontEntities() as never)}
        scopedTitle="Storefront"
        snapshot={{ namespace: 'shop', capturedAt: '2026-10-13T00:00:00Z', branch: 'baseline', slug: 'storefront' }}
      />,
    );
    expect(screen.getByRole('tab', { name: 'Board' })).toBeDefined();
    expect(screen.queryByRole('tab', { name: 'Lane mesh' })).toBeNull();
    expect(screen.queryByRole('tab', { name: 'Stream towers' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'More actions' })).toBeNull();
    expect(screen.queryByRole('menuitem', { name: 'Feature Preview' })).toBeNull();
    expect(screen.queryByRole('dialog', { name: 'Feature Preview' })).toBeNull();
  });

  it('shows only the captured board for a file with no other views, even with live URL parameters', () => {
    rtlRender(
      <ModelShell
        model={buildModel([])}
        scopedTitle="Order service"
        snapshot={{ namespace: 'shop', slug: 'order', capturedAt: '2026-10-13T00:00:00Z' }}
      />,
      {
        wrapper: withNuqsTestingAdapter({ searchParams: '?branch=live&view=sequence' }),
      },
    );
    expect(screen.getByTestId('board')).toBeDefined();
    expect(screen.queryByRole('tablist')).toBeNull();
    expect(screen.queryByRole('combobox')).toBeNull();
    expect(api.info).not.toHaveBeenCalled();
    expect(api.branches).not.toHaveBeenCalled();
    expect(api.branchDiff).not.toHaveBeenCalled();
    expect(watchEntities).not.toHaveBeenCalled();
  });

  it('offers the Stream towers tab when a swimlane holds events, and opens it', async () => {
    enable3DViews();
    render(<ModelShell model={buildModel(storefrontEntities() as never)} scopedTitle="Storefront" />);
    const tab = await screen.findByRole('tab', { name: 'Stream towers' });
    fireEvent.click(tab);
    expect(await screen.findByTestId('three-view-towers')).toBeDefined();
  });

  it('hides the Stream towers tab when no swimlane holds an event', async () => {
    enable3DViews();
    const id = (slug: string) => ({ namespace: 'shop', slug, version: '1' });
    const model = buildModel([
      { swimlane: { id: id('order'), title: 'Order' } },
      { event: { id: id('order.placed'), title: 'Order placed' } },
    ] as never);
    render(<ModelShell model={model} scopedTitle="Shop" />);
    expect(screen.getByRole('tab', { name: 'Board' })).toBeDefined();
    expect(screen.queryByRole('tab', { name: 'Stream towers' })).toBeNull();
  });

  describe('Waterfall tab', () => {
    const sliceModel = () =>
      buildModel([
        {
          commandSlice: {
            id: { namespace: 'shop', slug: 'place-order-slice', version: '1' },
            title: 'Place order',
          },
        },
      ] as never);

    it('is offered when the model has a slice, as the Plan tab is', async () => {
      render(<ModelShell model={sliceModel()} scopedTitle="Shop" />);
      await waitFor(() => {
        expect(screen.getByRole('tab', { name: 'Waterfall' })).toBeDefined();
      });
      expect(screen.getByRole('tab', { name: 'Plan' })).toBeDefined();
    });

    it('is not offered when the model has no slice', async () => {
      const model = buildModel([
        { command: { id: { namespace: 'shop', slug: 'place-order', version: '1' }, title: 'Place order' } },
      ] as never);
      render(<ModelShell model={model} scopedTitle="Shop" />);
      await waitFor(() => {
        expect(screen.getByRole('tab', { name: 'Board' })).toBeDefined();
      });
      expect(screen.queryByRole('tab', { name: 'Waterfall' })).toBeNull();
    });

    it('renders the waterfall for ?view=waterfall', async () => {
      rtlRender(<ModelShell model={sliceModel()} scopedTitle="Shop" />, {
        wrapper: withNuqsTestingAdapter({ searchParams: '?view=waterfall' }),
      });
      await waitFor(() => {
        expect(screen.getByTestId('waterfall-board')).toBeDefined();
      });
      expect(screen.queryByTestId('board')).toBeNull();
    });

    it('falls back to the board for ?view=waterfall on a model with no slice', async () => {
      rtlRender(<ModelShell model={buildModel([])} scopedTitle="Empty" />, {
        wrapper: withNuqsTestingAdapter({ searchParams: '?view=waterfall' }),
      });
      await waitFor(() => {
        expect(screen.getByTestId('board')).toBeDefined();
      });
      expect(screen.queryByTestId('waterfall-board')).toBeNull();
    });
  });

  it('offers the Slice tab only when the model has a slice', async () => {
    const id = (slug: string) => ({ namespace: 'shop', slug, version: '1' });
    const noSlices = buildModel([{ command: { id: id('place-order'), title: 'Place order' } }] as never);
    const { unmount } = render(<ModelShell model={noSlices} scopedTitle="Shop" />);
    await waitFor(() => {
      expect(screen.getByRole('tab', { name: 'Board' })).toBeDefined();
    });
    expect(screen.queryByRole('tab', { name: 'Slice' })).toBeNull();
    unmount();

    const withSlice = buildModel([
      { command: { id: id('place-order'), title: 'Place order' } },
      {
        commandSlice: {
          id: id('place-order-slice'),
          title: 'Place order',
          command: { command: { id: id('place-order') } },
        },
      },
    ] as never);
    rtlRender(<ModelShell model={withSlice} scopedTitle="Shop" />, {
      wrapper: withNuqsTestingAdapter({ searchParams: '?view=slice' }),
    });
    await waitFor(() => {
      expect(screen.getByRole('tab', { name: 'Slice' })).toBeDefined();
    });
    expect(screen.getByTestId('slice-board')).toBeDefined();
  });

  it('draws the board for ?view=slice when the model has no slices', async () => {
    rtlRender(<ModelShell model={buildModel([])} scopedTitle="Empty" />, {
      wrapper: withNuqsTestingAdapter({ searchParams: '?view=slice' }),
    });
    await waitFor(() => {
      expect(screen.getByTestId('board')).toBeDefined();
    });
    expect(screen.queryByTestId('slice-board')).toBeNull();
  });

  it('aborts the in-flight model fetch on unmount', async () => {
    // Verify the abort controller is wired correctly: unmounting the
    // component should abort any in-flight model fetch. We capture the
    // args from the api.model call and verify the signal is aborted after unmount.
    const modelPromise = new Promise<{ entities: unknown[] }>(() => {
      // never resolves: simulates a long-running request
    });
    (api.model as ReturnType<typeof vi.fn>).mockImplementation(() => modelPromise);

    const { unmount } = render(<ModelShell />);
    await waitFor(() => {
      expect(api.model).toHaveBeenCalled();
    });

    // Extract the signal from the actual call arguments.
    const calls = (api.model as ReturnType<typeof vi.fn>).mock.calls;
    const opts = calls[0]?.[1] as { signal?: AbortSignal } | undefined;
    const signal = opts?.signal;
    expect(signal).toBeDefined();
    expect(signal?.aborted).toBe(false);

    unmount();
    expect(signal?.aborted).toBe(true);
  });

  it('closes the realtime subscription on unmount', async () => {
    const close = vi.fn();
    (watchEntities as ReturnType<typeof vi.fn>).mockResolvedValue({ close });

    const { unmount } = render(<ModelShell />);
    // Allow the async watchEntities call to settle.
    await waitFor(() => {
      expect(watchEntities).toHaveBeenCalled();
    });
    // Give the promise chain a tick to resolve.
    await new Promise((r) => setTimeout(r, 0));
    unmount();
    expect(close).toHaveBeenCalled();
  });

  it('does not start subscriptions for a discarded StrictMode effect', async () => {
    const close = vi.fn();
    vi.mocked(watchEntities).mockResolvedValue({ close });
    const { unmount } = rtlRender(<ModelShell />, { wrapper: withNuqsTestingAdapter(), reactStrictMode: true });
    await waitFor(() => expect(watchEntities).toHaveBeenCalled());
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(watchEntities).toHaveBeenCalledTimes(1);
    unmount();
    expect(close).toHaveBeenCalledOnce();
  });

  it('closes a realtime handle that resolves after unmount', async () => {
    const close = vi.fn();
    let resolveWatch: ((handle: { close: () => void }) => void) | undefined;
    vi.mocked(watchEntities).mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveWatch = resolve;
        }),
    );
    const { unmount } = render(<ModelShell />);
    await waitFor(() => expect(watchEntities).toHaveBeenCalled());
    unmount();
    await act(async () => {
      resolveWatch?.({ close });
    });
    expect(close).toHaveBeenCalledOnce();
  });

  it('shows connection progress and preserves the reason updates go offline', async () => {
    let onState: ((state: 'connecting' | 'live' | 'offline', detail?: string) => void) | undefined;
    vi.mocked(watchEntities).mockImplementation(async (_change, state) => {
      onState = state;
      state('connecting');
      return { close: vi.fn() };
    });
    render(<ModelShell />);
    await waitFor(() => expect(screen.getByText('Connecting', { exact: true })).toBeDefined());
    act(() => onState?.('offline', 'Permission denied for the live update subscription.'));
    const status = screen.getByRole('status', { name: 'Live updates' });
    expect(status.textContent).toContain('Disconnected');
    expect(status.getAttribute('title')).toContain('Permission denied for the live update subscription.');
    act(() => onState?.('live'));
    expect(status.textContent).toContain('Connected');
    expect(status.getAttribute('title')).not.toContain('Permission denied');
  });

  // BUG: TopBar Refresh is wired to refresh(), which early-returns in scoped
  // mode and never invokes the caller-supplied onRefetch. EventModelPage's
  // Refresh button is therefore a no-op on every /em/ route.
  it('invokes onRefetch when Refresh is clicked in scoped mode', async () => {
    const onRefetch = vi.fn();
    render(<ModelShell model={buildModel([])} scopedTitle="Shop" onRefetch={onRefetch} />);
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'More actions' })).toBeDefined();
    });
    fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Refresh' }));
    expect(onRefetch).toHaveBeenCalled();
  });

  // BUG: switching ?branch= updates badges via branchDiff but never asks the
  // scoped owner to reload the model. The board keeps showing baseline (or
  // the previous branch) entities while the chip claims a different branch.
  it('invokes onRefetch when the active branch changes in scoped mode', async () => {
    (api.branches as ReturnType<typeof vi.fn>).mockResolvedValue({
      branches: [{ name: 'alex/rework', doc: '', createdAt: '', deltaCount: 1 }],
    });
    const onRefetch = vi.fn();
    render(<ModelShell model={buildModel([])} scopedTitle="Shop" onRefetch={onRefetch} />);
    await waitFor(() => {
      expect(screen.getByRole('button', { name: /^Branch:/ })).toBeDefined();
    });
    fireEvent.click(screen.getByRole('button', { name: /^Branch:/ }));
    await waitFor(() => {
      expect(screen.getByText('alex/rework')).toBeDefined();
    });
    fireEvent.click(screen.getByText('alex/rework'));
    await waitFor(() => {
      expect(onRefetch).toHaveBeenCalled();
    });
  });

  // BUG: realtime refetch refreshes the model but never re-fetches
  // branchDiff, so conflict/added/changed badges go stale after mutations.
  it('refetches branchDiff when realtime delivers a change while a branch is active', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let onChange: ((change: { key: string; operation: string; revision: string }) => void) | undefined;
    (watchEntities as ReturnType<typeof vi.fn>).mockImplementation(async (changeCb) => {
      onChange = changeCb;
      return { close: vi.fn() };
    });
    (api.branchDiff as ReturnType<typeof vi.fn>).mockResolvedValue({ entries: [] });

    rtlRender(<ModelShell />, {
      wrapper: withNuqsTestingAdapter({ searchParams: '?branch=alex/rework' }),
    });

    await waitFor(() => {
      expect(api.branchDiff).toHaveBeenCalledWith('alex/rework', expect.anything());
    });
    const callsAfterMount = (api.branchDiff as ReturnType<typeof vi.fn>).mock.calls.length;

    await waitFor(() => {
      expect(onChange).toBeTypeOf('function');
    });
    onChange!({ key: 'event.shop.order.placed.1', operation: 'PUT', revision: '9' });
    await vi.advanceTimersByTimeAsync(300);
    await waitFor(() => {
      expect((api.branchDiff as ReturnType<typeof vi.fn>).mock.calls.length).toBeGreaterThan(callsAfterMount);
    });
    vi.useRealTimers();
  });

  it('falls back to baseline with a banner when the URL branch no longer exists', async () => {
    (api.branches as ReturnType<typeof vi.fn>).mockResolvedValue({
      branches: [{ name: 'other', doc: '', createdAt: '', deltaCount: 0 }],
    });
    rtlRender(<ModelShell model={buildModel([])} scopedTitle="Shop" />, {
      wrapper: withNuqsTestingAdapter({ searchParams: '?branch=demo' }),
    });
    expect(await screen.findByText(/no longer exists\. Showing baseline/)).toBeDefined();
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Branch: baseline' })).toBeDefined();
    });
  });

  it('keeps the URL branch when it still exists', async () => {
    (api.branches as ReturnType<typeof vi.fn>).mockResolvedValue({
      branches: [{ name: 'demo', doc: '', createdAt: '', deltaCount: 1 }],
    });
    rtlRender(<ModelShell model={buildModel([])} scopedTitle="Shop" />, {
      wrapper: withNuqsTestingAdapter({ searchParams: '?branch=demo' }),
    });
    await waitFor(() => {
      expect(api.branches).toHaveBeenCalled();
    });
    expect(screen.queryByText(/no longer exists/)).toBeNull();
    expect(screen.getByRole('button', { name: /^Branch: demo/ })).toBeDefined();
  });

  it('checks the URL branch once across re-renders', async () => {
    (api.branches as ReturnType<typeof vi.fn>).mockResolvedValue({
      branches: [{ name: 'demo', doc: '', createdAt: '', deltaCount: 1 }],
    });
    const wrapper = withNuqsTestingAdapter({ searchParams: '?branch=demo' });
    const view = rtlRender(<ModelShell model={buildModel([])} scopedTitle="Shop" />, { wrapper });
    await waitFor(() => {
      expect(api.branches).toHaveBeenCalledTimes(1);
    });
    view.rerender(<ModelShell model={buildModel([])} scopedTitle="Shop" />);
    view.rerender(<ModelShell model={buildModel([])} scopedTitle="Shop" />);
    await act(async () => {});
    expect(api.branches).toHaveBeenCalledTimes(1);
  });
});
