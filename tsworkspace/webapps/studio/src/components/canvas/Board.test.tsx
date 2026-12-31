import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { type Node, NodeChangeset, type OnNodesChange } from '@xyflow/react';
import { withNuqsTestingAdapter } from 'nuqs/adapters/testing';
import { type ReactNode, StrictMode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const flowProps = vi.hoisted(() => ({ current: undefined as Record<string, unknown> | undefined }));
const mockFitView = vi.hoisted(() => vi.fn());
const viewportState = vi.hoisted(() => ({ hasSavedViewport: false }));

vi.mock('@xyflow/react', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@xyflow/react')>();
  return {
    ...actual,
    ReactFlow: (props: { children?: ReactNode }) => {
      flowProps.current = props as unknown as Record<string, unknown>;
      return <div data-testid="react-flow">{props.children}</div>;
    },
    ReactFlowProvider: ({ children }: { children: ReactNode }) => <>{children}</>,
    useViewportStore: () => 600,
    useReactFlow: () => ({
      fitView: mockFitView,
      setCenter: vi.fn(),
      getNodes: vi.fn(() => []),
      getZoom: vi.fn(() => 1),
    }),
    Background: () => null,
    Controls: () => null,
    MiniMap: () => null,
  };
});

vi.mock('@/components/canvas/useFocusNode', () => ({
  useFocusNode: vi.fn(),
}));

vi.mock('@/components/canvas/usePersistedViewport', () => ({
  usePersistedViewport: (_key: string, enabled: boolean) => ({
    onMoveEnd: vi.fn(),
    restored: enabled && viewportState.hasSavedViewport,
  }),
}));

import { ReviewBoard, type ReviewSnapshot } from '@/components/ReviewBoard';
import { buildModel } from '@/lib/model';
import { Board } from './Board';
import { ContextMapBoard } from './ContextMapBoard';
import { DomainChartBoard } from './DomainChartBoard';
import { PlanBoard } from './PlanBoard';
import { ScreensBoard } from './ScreensBoard';
import { SequenceBoard } from './SequenceBoard';
import { kindStyle } from './StickyNode';

const emptyModel = buildModel([]);

const scenarioPicker = () => screen.getByRole('combobox', { name: 'Scenario overlay' });

async function pickScenario(name: string) {
  fireEvent.click(scenarioPicker());
  const item = await screen.findByRole('option', { name });
  fireEvent.pointerDown(item);
  fireEvent.click(item);
}

describe('Board', () => {
  afterEach(() => {
    cleanup();
  });

  it('renders without crashing with an empty model', () => {
    render(<Board model={emptyModel} selections={[]} onSelect={vi.fn()} onSelectEdge={vi.fn()} />);
    expect(screen.getAllByTestId('react-flow').length).toBeGreaterThan(0);
  });

  it('distinguishes matching scenarios and clears the rejection note when the overlay changes', async () => {
    const model = buildModel([
      {
        commandSlice: {
          id: wireId('capture-payment'),
          title: 'Capture payment',
          scenarios: [{ id: 'capture', title: 'Payment captured', reject: { reasonCode: 'ALREADY_CAPTURED' } }],
        },
      },
      {
        automationSlice: {
          id: wireId('capture-payment-auto'),
          title: 'Capture payment',
          scenarios: [{ id: 'capture', title: 'Payment captured' }],
        },
      },
    ] as never);
    render(<Board model={model} selections={[]} onSelect={vi.fn()} onSelectEdge={vi.fn()} />);

    await pickScenario('Capture payment (Command Slice): Payment captured');
    expect(scenarioPicker().textContent).toContain('Capture payment (Command Slice): Payment captured');
    expect(screen.getByText('rejects ALREADY_CAPTURED')).toBeDefined();

    await pickScenario('Capture payment (Automation Slice): Payment captured');
    expect(scenarioPicker().textContent).toContain('Capture payment (Automation Slice): Payment captured');
    expect(screen.queryByText('rejects ALREADY_CAPTURED')).toBeNull();

    await pickScenario('None');
    expect(scenarioPicker().textContent).toContain('None');
  });

  it('highlights a picked scenario and dims later steps that are not on that path', async () => {
    render(<Board model={overlayModel} selections={[]} onSelect={vi.fn()} onSelectEdge={vi.fn()} />);
    await pickScenario('Capture payment: Payment failed');
    expect(stickyByKey('command:demo/capture-payment@1')?.style?.opacity).toBeUndefined();
    expect(stickyByKey('event:demo/payment.failed@1')?.style?.opacity).toBeUndefined();
    expect(stickyByKey('event:demo/order.dispatched@1')?.style?.opacity).toBe(0.15);
  });

  it('offers scenarios from the latest slice version only', async () => {
    render(<Board model={twoVersionOverlayModel} selections={[]} onSelect={vi.fn()} onSelectEdge={vi.fn()} />);
    fireEvent.click(scenarioPicker());
    const options = (await screen.findAllByRole('option')).map((option) => option.textContent);
    expect(options).toContain('Capture payment: Payment captured');
    expect(options).not.toContain('Capture payment: Stale failure');
  });

  it('keeps the selected scenario when a live update inserts another scenario first', async () => {
    const { rerender } = render(
      <Board model={identityOverlayModel()} selections={[]} onSelect={vi.fn()} onSelectEdge={vi.fn()} />,
    );
    await pickScenario('Capture payment: Payment failed');
    expect(stickyByKey('event:demo/payment.failed@1')?.style?.opacity).toBeUndefined();
    expect(stickyByKey('event:demo/payment.captured@1')?.style?.opacity).toBe(0.15);

    rerender(
      <Board
        model={identityOverlayModel({ insertFirst: true })}
        selections={[]}
        onSelect={vi.fn()}
        onSelectEdge={vi.fn()}
      />,
    );
    expect(scenarioPicker().textContent).toContain('Capture payment: Payment failed');
    expect(stickyByKey('event:demo/payment.failed@1')?.style?.opacity).toBeUndefined();
    expect(stickyByKey('event:demo/payment.captured@1')?.style?.opacity).toBe(0.15);
  });

  it('keeps an untitled scenario overlay when the scenario list is unchanged', async () => {
    const model = untitledIdentityOverlayModel();
    const { rerender } = render(<Board model={model} selections={[]} onSelect={vi.fn()} onSelectEdge={vi.fn()} />);
    await pickScenario('Capture payment: scenario 2');
    expect(stickyByKey('event:demo/payment.failed@1')?.style?.opacity).toBeUndefined();
    expect(stickyByKey('event:demo/payment.captured@1')?.style?.opacity).toBe(0.15);

    rerender(
      <Board model={untitledIdentityOverlayModel()} selections={[]} onSelect={vi.fn()} onSelectEdge={vi.fn()} />,
    );
    expect(scenarioPicker().textContent).toContain('Capture payment: scenario 2');
    expect(stickyByKey('event:demo/payment.failed@1')?.style?.opacity).toBeUndefined();
    expect(stickyByKey('event:demo/payment.captured@1')?.style?.opacity).toBe(0.15);
  });

  it('clears an untitled scenario overlay when a live update inserts another scenario first', async () => {
    const { rerender } = render(
      <Board model={untitledIdentityOverlayModel()} selections={[]} onSelect={vi.fn()} onSelectEdge={vi.fn()} />,
    );
    await pickScenario('Capture payment: scenario 2');
    expect(stickyByKey('event:demo/payment.failed@1')?.style?.opacity).toBeUndefined();
    expect(stickyByKey('event:demo/payment.captured@1')?.style?.opacity).toBe(0.15);

    rerender(
      <Board
        model={untitledIdentityOverlayModel({ insertFirst: true })}
        selections={[]}
        onSelect={vi.fn()}
        onSelectEdge={vi.fn()}
      />,
    );
    expect(scenarioPicker().textContent).toContain('None');
    expect(stickyByKey('event:demo/payment.failed@1')?.style?.opacity).toBeUndefined();
    expect(stickyByKey('event:demo/payment.captured@1')?.style?.opacity).toBeUndefined();
  });

  it('opens the Scenarios tab from a slice header scenario count', () => {
    const onSelect = vi.fn();
    const onOpenSliceScenarios = vi.fn();
    render(
      <Board
        model={overlayModel}
        selections={[]}
        onSelect={onSelect}
        onSelectEdge={vi.fn()}
        onOpenSliceScenarios={onOpenSliceScenarios}
      />,
    );
    const onNodeClick = flowProps.current?.onNodeClick as (
      e: { target: EventTarget; metaKey: boolean; ctrlKey: boolean; shiftKey: boolean },
      node: { type: string; data: { entity: { key: string } } },
    ) => void;
    const button = document.createElement('button');
    button.setAttribute('data-open-scenarios', '');
    onNodeClick(
      { target: button, metaKey: false, ctrlKey: false, shiftKey: false },
      { type: 'sliceHeader', data: { entity: { key: 'commandSlice:demo/capture-payment-slice@1' } } },
    );
    expect(onSelect).toHaveBeenCalled();
    expect(onOpenSliceScenarios).toHaveBeenCalledWith('commandSlice:demo/capture-payment-slice@1');
  });

  it('keeps stickies non-draggable so positions stay owned by the layout engine', () => {
    render(<Board model={emptyModel} selections={[]} onSelect={vi.fn()} onSelectEdge={vi.fn()} />);
    expect(flowProps.current?.nodesDraggable).toBe(false);
    // Controlled React Flow still needs onNodesChange for its own changes
    // (measured dimensions, selection).
    expect(typeof flowProps.current?.onNodesChange).toBe('function');
  });

  it('retains measured bounds across branch updates until the layout changes size', () => {
    const board = (width: number) => (
      <Board
        model={emptyModel}
        layout={() => ({
          nodes: [{ id: 'lane', type: 'lane', data: {}, position: { x: 0, y: 0 }, width, height: 100 }],
          edges: [],
        })}
        selections={[]}
        onSelect={vi.fn()}
        onSelectEdge={vi.fn()}
      />
    );
    const { rerender } = render(board(400));
    const change = flowProps.current?.onNodesChange as OnNodesChange;
    const lane = () => (flowProps.current?.nodes as Node[] | undefined)?.[0];
    const dimensions = { width: 400, height: 100 };
    act(() => change(new NodeChangeset([{ id: 'lane', type: 'dimensions', dimensions }])));
    rerender(board(400));
    expect(lane()?.measured).toEqual(dimensions);
    rerender(board(600));
    expect(lane()?.measured).toBeUndefined();
  });
});

const wireId = (slug: string) => ({ namespace: 'demo', slug, version: '1' });

const overlayModel = buildModel([
  { command: { id: wireId('capture-payment'), title: 'Capture payment' } },
  { event: { id: wireId('payment.captured'), title: 'Payment captured' } },
  { event: { id: wireId('payment.failed'), title: 'Payment failed' } },
  { event: { id: wireId('order.dispatched'), title: 'Order dispatched' } },
  {
    commandSlice: {
      id: wireId('capture-payment-slice'),
      title: 'Capture payment',
      command: { command: { id: wireId('capture-payment') } },
      emittedEvents: [{ event: { id: wireId('payment.captured') } }, { event: { id: wireId('payment.failed') } }],
      scenarios: [
        {
          id: 'failed',
          title: 'Payment failed',
          when: { command: { id: wireId('capture-payment') } },
          emit: { events: [{ event: { id: wireId('payment.failed') } }] },
        },
      ],
    },
  },
  {
    commandSlice: {
      id: wireId('dispatch-slice'),
      title: 'Dispatch order',
      command: { command: { id: wireId('dispatch-order') } },
      emittedEvents: [{ event: { id: wireId('order.dispatched') } }],
    },
  },
  { command: { id: wireId('dispatch-order'), title: 'Dispatch order' } },
] as never);

const twoVersionOverlayModel = buildModel([
  { command: { id: wireId('capture-payment'), title: 'Capture payment' } },
  { event: { id: wireId('payment.captured'), title: 'Payment captured' } },
  { event: { id: wireId('payment.failed'), title: 'Payment failed' } },
  {
    commandSlice: {
      id: { namespace: 'demo', slug: 'capture-payment-slice', version: '1' },
      title: 'Capture payment',
      command: { command: { id: wireId('capture-payment') } },
      emittedEvents: [{ event: { id: wireId('payment.failed') } }],
      scenarios: [
        {
          id: 'stale',
          title: 'Stale failure',
          when: { command: { id: wireId('capture-payment') } },
          emit: { events: [{ event: { id: wireId('payment.failed') } }] },
        },
      ],
    },
  },
  {
    commandSlice: {
      id: { namespace: 'demo', slug: 'capture-payment-slice', version: '2' },
      title: 'Capture payment',
      command: { command: { id: wireId('capture-payment') } },
      emittedEvents: [{ event: { id: wireId('payment.captured') } }],
      scenarios: [
        {
          id: 'captured',
          title: 'Payment captured',
          when: { command: { id: wireId('capture-payment') } },
          emit: { events: [{ event: { id: wireId('payment.captured') } }] },
        },
      ],
    },
  },
] as never);

function identityOverlayModel(opts: { insertFirst?: boolean } = {}) {
  const scenarios = [
    {
      id: 'captured',
      title: 'Payment captured',
      when: { command: { id: wireId('capture-payment') } },
      emit: { events: [{ event: { id: wireId('payment.captured') } }] },
    },
    {
      id: 'failed',
      title: 'Payment failed',
      when: { command: { id: wireId('capture-payment') } },
      emit: { events: [{ event: { id: wireId('payment.failed') } }] },
    },
  ];
  if (opts.insertFirst) {
    scenarios.unshift({
      id: 'started',
      title: 'Payment started',
      when: { command: { id: wireId('capture-payment') } },
      emit: { events: [{ event: { id: wireId('payment.started') } }] },
    });
  }
  return buildModel([
    { command: { id: wireId('capture-payment'), title: 'Capture payment' } },
    { event: { id: wireId('payment.started'), title: 'Payment started' } },
    { event: { id: wireId('payment.captured'), title: 'Payment captured' } },
    { event: { id: wireId('payment.failed'), title: 'Payment failed' } },
    {
      commandSlice: {
        id: wireId('capture-payment-slice'),
        title: 'Capture payment',
        command: { command: { id: wireId('capture-payment') } },
        emittedEvents: [
          { event: { id: wireId('payment.started') } },
          { event: { id: wireId('payment.captured') } },
          { event: { id: wireId('payment.failed') } },
        ],
        scenarios,
      },
    },
  ] as never);
}

function untitledIdentityOverlayModel(opts: { insertFirst?: boolean } = {}) {
  const scenarios = [
    {
      when: { command: { id: wireId('capture-payment') } },
      emit: { events: [{ event: { id: wireId('payment.captured') } }] },
    },
    {
      when: { command: { id: wireId('capture-payment') } },
      emit: { events: [{ event: { id: wireId('payment.failed') } }] },
    },
  ];
  if (opts.insertFirst) {
    scenarios.unshift({
      when: { command: { id: wireId('capture-payment') } },
      emit: { events: [{ event: { id: wireId('payment.started') } }] },
    });
  }
  return buildModel([
    { command: { id: wireId('capture-payment'), title: 'Capture payment' } },
    { event: { id: wireId('payment.started'), title: 'Payment started' } },
    { event: { id: wireId('payment.captured'), title: 'Payment captured' } },
    { event: { id: wireId('payment.failed'), title: 'Payment failed' } },
    {
      commandSlice: {
        id: wireId('capture-payment-slice'),
        title: 'Capture payment',
        command: { command: { id: wireId('capture-payment') } },
        emittedEvents: [
          { event: { id: wireId('payment.started') } },
          { event: { id: wireId('payment.captured') } },
          { event: { id: wireId('payment.failed') } },
        ],
        scenarios,
      },
    },
  ] as never);
}

// Two disjoint event→read-model pairs: selecting one pair's read model
// must leave the pair lit and dim the other pair entirely.
const focusModel = buildModel([
  { event: { id: wireId('thing.published'), title: 'Thing published' } },
  {
    readModel: {
      id: wireId('things'),
      title: 'Things',
      sourceEvents: [{ id: wireId('thing.published') }],
    },
  },
  { event: { id: wireId('other.published'), title: 'Other published' } },
  {
    readModel: {
      id: wireId('others'),
      title: 'Others',
      sourceEvents: [{ id: wireId('other.published') }],
    },
  },
] as never);

type FlowNode = {
  id: string;
  type?: string;
  style?: { opacity?: number };
  data: { entity?: { key: string }; branchStatus?: string };
};
type FlowEdge = { id: string; source: string; target: string; style?: { opacity?: number } };

function stickyByKey(key: string): FlowNode | undefined {
  const nodes = flowProps.current?.nodes as FlowNode[];
  return nodes.find((n) => n.type === 'sticky' && n.data.entity?.key === key);
}

describe('Board sticky focus', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    mockFitView.mockClear();
    viewportState.hasSavedViewport = false;
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('dims stickies and connections not directly connected to the selected sticky', () => {
    render(
      <Board
        model={focusModel}
        selections={[{ type: 'entity', key: 'readModel:demo/things@1' }]}
        onSelect={vi.fn()}
        onSelectEdge={vi.fn()}
      />,
    );
    const selected = stickyByKey('readModel:demo/things@1');
    const neighbor = stickyByKey('event:demo/thing.published@1');
    const unrelatedEvent = stickyByKey('event:demo/other.published@1');
    const unrelatedRm = stickyByKey('readModel:demo/others@1');
    expect(selected?.style?.opacity).toBeUndefined();
    expect(neighbor?.style?.opacity).toBeUndefined();
    expect(unrelatedEvent?.style?.opacity).toBe(0.15);
    expect(unrelatedRm?.style?.opacity).toBe(0.15);

    const edges = flowProps.current?.edges as FlowEdge[];
    const connected = edges.filter((e) => e.source === neighbor?.id && e.target === selected?.id);
    const unrelated = edges.filter((e) => e.source === unrelatedEvent?.id);
    expect(connected.length).toBeGreaterThan(0);
    expect(unrelated.length).toBeGreaterThan(0);
    for (const e of connected) expect(e.style?.opacity).toBeUndefined();
    for (const e of unrelated) expect(e.style?.opacity).toBe(0.15);
  });

  it('keeps stickies undimmed for a connection-only selection', () => {
    const { unmount } = render(<Board model={focusModel} selections={[]} onSelect={vi.fn()} onSelectEdge={vi.fn()} />);
    const allEdges = flowProps.current?.edges as FlowEdge[];
    const target = allEdges[0];
    unmount();

    render(
      <Board
        model={focusModel}
        selections={[
          {
            type: 'edge',
            id: target.id,
            data: { relation: '', doc: '', metadata: [], source: undefined, target: undefined } as never,
          },
        ]}
        onSelect={vi.fn()}
        onSelectEdge={vi.fn()}
      />,
    );
    const nodes = flowProps.current?.nodes as FlowNode[];
    for (const n of nodes.filter((n) => n.type === 'sticky')) expect(n.style?.opacity).toBeUndefined();
    const edges = flowProps.current?.edges as FlowEdge[];
    for (const e of edges) {
      if (e.id === target.id) expect(e.style?.opacity).toBeUndefined();
      else expect(e.style?.opacity).toBe(0.15);
    }
  });

  it.each([false, true])('does not overwrite a new jump when a saved viewport exists: %s', (hasSavedViewport) => {
    viewportState.hasSavedViewport = hasSavedViewport;
    const props = { model: focusModel, selections: [], onSelect: vi.fn(), onSelectEdge: vi.fn() };
    const { rerender } = render(<Board {...props} />);
    rerender(<Board {...props} focus={{ key: 'readModel:demo/things@1', n: 1 }} />);
    act(() => {
      vi.runAllTimers();
    });
    expect(mockFitView).not.toHaveBeenCalled();
    expect(flowProps.current?.fitView).toBe(false);
  });

  it('preserves a resolved focus request when the board mounts', () => {
    render(
      <Board
        model={focusModel}
        selections={[]}
        onSelect={vi.fn()}
        onSelectEdge={vi.fn()}
        focus={{ key: 'readModel:demo/things@1', n: 1 }}
      />,
    );
    act(() => {
      vi.runAllTimers();
    });
    expect(mockFitView).not.toHaveBeenCalled();
    expect(flowProps.current?.fitView).toBe(false);
  });

  it('preserves the initial jump when StrictMode replays effects', () => {
    render(
      <StrictMode>
        <Board
          model={focusModel}
          selections={[]}
          onSelect={vi.fn()}
          onSelectEdge={vi.fn()}
          focus={{ key: 'readModel:demo/things@1', n: 1 }}
        />
      </StrictMode>,
    );
    act(() => {
      vi.runAllTimers();
    });
    expect(mockFitView).not.toHaveBeenCalled();
  });

  it('does not refit for an equivalent focus request without a graph change', () => {
    const props = { model: focusModel, selections: [], onSelect: vi.fn(), onSelectEdge: vi.fn() };
    const { rerender } = render(<Board {...props} focus={{ key: 'readModel:demo/things@1', n: 1 }} />);
    rerender(<Board {...props} focus={{ key: 'readModel:demo/things@1', n: 1 }} />);
    act(() => {
      vi.runAllTimers();
    });
    expect(mockFitView).not.toHaveBeenCalled();
  });

  it('does not refit after an equivalent model reload following a jump', () => {
    const focus = { key: 'readModel:demo/things@1', n: 1 };
    const props = { selections: [], onSelect: vi.fn(), onSelectEdge: vi.fn(), focus };
    const { rerender } = render(<Board {...props} model={focusModel} />);
    rerender(<Board {...props} model={{ ...focusModel, entities: [...focusModel.entities] }} />);
    act(() => {
      vi.runAllTimers();
    });
    expect(mockFitView).not.toHaveBeenCalled();
  });

  it('refits when the board graph changes after a completed (non-pending) focus', () => {
    // Comment in Board.tsx says only pending focus should suppress fitView;
    // a lingering FocusRequest from ModelShell must not permanently disable it.
    const modelA = focusModel;
    const modelB = buildModel([
      { event: { id: wireId('solo.published'), title: 'Solo published' } },
      {
        readModel: {
          id: wireId('solos'),
          title: 'Solos',
          sourceEvents: [{ id: wireId('solo.published') }],
        },
      },
    ] as never);

    const { rerender } = render(
      <Board
        model={modelA}
        selections={[]}
        onSelect={vi.fn()}
        onSelectEdge={vi.fn()}
        focus={{ key: 'readModel:demo/things@1', n: 1 }}
      />,
    );
    act(() => {
      vi.runAllTimers();
    });
    mockFitView.mockClear();

    rerender(
      <Board
        model={modelB}
        selections={[]}
        onSelect={vi.fn()}
        onSelectEdge={vi.fn()}
        focus={{ key: 'readModel:demo/things@1', n: 1 }}
      />,
    );
    act(() => {
      vi.runAllTimers();
    });
    expect(mockFitView).toHaveBeenCalled();
  });
});

describe('SequenceBoard', () => {
  it('renders without crashing with an empty model', () => {
    render(
      <SequenceBoard model={emptyModel} selections={[]} onSelect={vi.fn()} onSelectEdge={vi.fn()} />,
      // The ?rm= read-model filter lives in nuqs query state.
      { wrapper: withNuqsTestingAdapter() },
    );
    expect(screen.getAllByTestId('react-flow').length).toBeGreaterThan(0);
  });
});

describe('ScreensBoard', () => {
  it('renders without crashing with an empty model', () => {
    render(<ScreensBoard model={emptyModel} selections={[]} onSelect={vi.fn()} onSelectEdge={vi.fn()} />);
    expect(screen.getAllByTestId('react-flow').length).toBeGreaterThan(0);
  });
});

describe('PlanBoard', () => {
  it('renders without crashing with an empty model', () => {
    render(<PlanBoard model={emptyModel} selections={[]} onSelect={vi.fn()} />);
    expect(screen.getAllByTestId('react-flow').length).toBeGreaterThan(0);
  });

  it('keeps artifacts non-draggable so positions stay owned by the layout engine', () => {
    render(<PlanBoard model={emptyModel} selections={[]} onSelect={vi.fn()} />);
    expect(flowProps.current?.nodesDraggable).toBe(false);
    expect(typeof flowProps.current?.onNodesChange).toBe('function');
  });
});

describe('DomainChartBoard', () => {
  it('offers setup guidance without mounting a blank canvas', () => {
    const { container } = render(<DomainChartBoard model={emptyModel} selections={[]} onSelect={vi.fn()} />);
    expect(within(container).getByRole('heading', { name: 'No domains mapped yet' })).toBeDefined();
    expect(within(container).queryByTestId('react-flow')).toBeNull();
  });
});

describe('ContextMapBoard', () => {
  it('offers setup guidance without mounting a blank canvas', () => {
    const { container } = render(<ContextMapBoard model={emptyModel} selections={[]} onSelect={vi.fn()} />);
    expect(within(container).getByRole('heading', { name: 'No bounded contexts yet' })).toBeDefined();
    expect(within(container).queryByTestId('react-flow')).toBeNull();
  });
});

describe('kindStyle', () => {
  it('returns a fallback for unknown kinds', () => {
    const style = kindStyle('unknownKind' as never);
    expect(style.label).toBe('unknownKind');
  });
});

describe('Offline Event Model review', () => {
  afterEach(() => {
    cleanup();
    viewportState.hasSavedViewport = false;
  });

  const review: ReviewSnapshot = {
    version: 1,
    domain: 'demo/shop@1',
    model: 'demo/orders@1',
    base: 'a'.repeat(40),
    head: 'b'.repeat(40),
    before: [
      { event: { id: wireId('placed'), title: 'Order submitted', schema: { fields: [{ name: 'quantity' }] } } },
      { command: { id: wireId('cancel'), title: 'Cancel order' } },
    ],
    after: [
      { event: { id: wireId('placed'), title: 'Order placed', schema: { fields: [{ name: 'units' }] } } },
      { event: { id: { ...wireId('placed'), version: '2' }, title: 'Order placed v2' } },
      { readModel: { id: wireId('inbox'), title: 'Inbox' } },
      {
        readModelSlice: {
          id: wireId('show'),
          title: 'Show order',
          readModel: { readModel: { id: wireId('inbox') } },
          sourceEvents: [{ event: { id: wireId('placed') } }],
        },
      },
      {
        storyboard: {
          id: wireId('story'),
          title: 'Review orders',
          slices: [{ id: wireId('show') }, { id: wireId('show') }],
        },
      },
    ],
    changes: [
      { key: 'event:demo/placed@1', status: 'changed' },
      { key: 'command:demo/cancel@1', status: 'deleted' },
      { key: 'readModel:demo/inbox@1', status: 'added' },
      { key: 'storyboard:demo/story@1', status: 'conflict' },
    ],
  };
  const click = (name: string) => fireEvent.click(screen.getByRole('button', { name }));
  const details = () => within(screen.getByRole('region', { name: 'Selection details' }));

  it('leaves the full canvas available until inspection when there are no changes', () => {
    const revision = [{ eventModel: { id: wireId('orders'), title: 'Orders' } }, ...review.after];
    render(<ReviewBoard review={{ ...review, before: revision, after: revision, changes: [] }} />);
    expect(screen.getByText('No changes in this Event Model.')).toBeDefined();
    expect(screen.queryByRole('complementary')).toBeNull();
    fireEvent.click(screen.getByTitle('Inspect Event Model members'));
    expect(details().getByRole('heading', { level: 2 })).toBeDefined();
    click('Clear selection');
    expect(screen.queryByRole('complementary')).toBeNull();
  });

  it('keeps exact review identifiers available without opening the inspector', () => {
    render(<ReviewBoard review={review} />);
    expect(screen.getByRole('button', { name: 'Review details', expanded: false })).toBeDefined();
    expect(screen.queryByRole('region', { name: 'Selection details' })).toBeNull();
    click('Review details');
    expect(screen.getAllByRole('definition').map((item) => item.textContent)).toEqual([
      review.domain,
      review.model,
      review.base,
      review.head,
    ]);
    click('Review details');
    expect(screen.queryByRole('definition')).toBeNull();
  });

  it('marks exact versions, preserves repeated storyboard steps and links each step to its pinned member', () => {
    viewportState.hasSavedViewport = true;
    render(<ReviewBoard review={review} />);
    expect(flowProps.current?.fitView).toBe(true);
    const canvas = within(screen.getByRole('region', { name: 'Event Model board' }));
    expect(canvas.queryByRole('combobox', { name: 'Scenario overlay' })).toBeNull();
    expect(stickyByKey('event:demo/placed@1')?.data.branchStatus).toBe('changed');
    expect(stickyByKey('event:demo/placed@2')?.data.entity?.key).toBe('event:demo/placed@2');
    expect(stickyByKey('event:demo/placed@2')?.data.branchStatus).toBeUndefined();
    const nodes = flowProps.current?.nodes as FlowNode[];
    expect(nodes.filter((n) => n.type === 'storyboardHeader')[0].data.branchStatus).toBe('conflict');
    const steps = nodes.filter((n) => n.type === 'sliceHeader');
    expect(steps.map((n) => n.data.entity?.key)).toEqual(['readModelSlice:demo/show@1', 'readModelSlice:demo/show@1']);
    expect(new Set(steps.map((n) => n.id)).size).toBe(2);
    expect(
      nodes.filter((n) => n.data.entity?.key === 'readModel:demo/inbox@1').map((n) => n.data.branchStatus),
    ).toEqual(['added', 'added']);
    click('Conflict · Review orders');
    const links = details().getAllByRole('button', { name: 'Show order v1' });
    expect(links).toHaveLength(2);
    fireEvent.click(links[1]);
    click('Order placed v1');
    expect(details().getByText('event:demo/placed@1')).toBeDefined();
  });

  it('compares titles and fields across revisions and navigates to a change on its available side', () => {
    render(<ReviewBoard review={review} />);
    click('Changed · Order placed');
    expect(details().getByText('Order placed')).toBeDefined();
    expect(details().getByText('Baseline title · Order submitted')).toBeDefined();
    expect(details().getByText('+ units')).toBeDefined();
    expect(details().getByText('− quantity')).toBeDefined();
    click('Baseline');
    expect(details().getByText('Order submitted')).toBeDefined();
    expect(details().getByText('+ units')).toBeDefined();
    click('Added · Inbox');
    expect(screen.getByRole('button', { name: 'Proposed', pressed: true })).toBeDefined();
    click('Deleted · Cancel order');
    expect(screen.getByRole('button', { name: 'Baseline', pressed: true })).toBeDefined();
    expect(details().getByText('command:demo/cancel@1')).toBeDefined();
    expect(stickyByKey('command:demo/cancel@1')?.data.branchStatus).toBe('deleted');
    click('Proposed');
    expect(screen.queryByRole('region', { name: 'Selection details' })).toBeNull();
  });

  it('can inspect connections and their exact endpoints in the read-only board', () => {
    render(<ReviewBoard review={review} />);
    const edges = flowProps.current?.edges as FlowEdge[];
    const select = flowProps.current?.onEdgeClick as (event: object, edge: FlowEdge) => void;
    act(() => select({}, edges[0]));
    expect(details().getByText('updates')).toBeDefined();
    click('Order placed v1');
    expect(details().getByText('event:demo/placed@1')).toBeDefined();
    click('Clear selection');
    expect(screen.queryByRole('region', { name: 'Selection details' })).toBeNull();
  });

  it('starts on the baseline when the entire board was removed and explains the absent revision', () => {
    render(<ReviewBoard review={{ ...review, after: [], changes: [review.changes[1]] }} />);
    expect(screen.getByRole('button', { name: 'Baseline', pressed: true })).toBeDefined();
    click('Proposed');
    expect(screen.getByText(/absent from the domain/)).toBeDefined();
    click('Deleted · Cancel order');
    expect(details().getByText('Cancel order')).toBeDefined();
  });
});
