import { act, cleanup, render as rtlRender, screen, waitFor } from '@testing-library/react';
import { NuqsAdapter } from 'nuqs/adapters/react';
import type { ReactElement } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EventModelPage } from './EventModelPage';

// The page reads ?asOf= through nuqs; the real adapter reads the jsdom URL each test sets.
function render(ui: ReactElement) {
  return rtlRender(ui, { wrapper: NuqsAdapter });
}

vi.mock('@/lib/api', () => ({
  api: {
    eventModel: vi.fn(),
    validate: vi.fn(),
  },
}));

let capturedOnRefetch: (() => void) | undefined;
let capturedIssues: IssueIndex | undefined;
let capturedShell: Record<string, unknown> = {};
const shellAsOfRenders: unknown[] = [];

vi.mock('@/components/ModelShell', () => ({
  ModelShell: (props: { scopedTitle?: string; issues?: IssueIndex; onRefetch?: () => void }) => {
    const { scopedTitle, issues, onRefetch } = props;
    capturedShell = props;
    shellAsOfRenders.push((props as { asOf?: unknown }).asOf);
    capturedOnRefetch = onRefetch;
    capturedIssues = issues;
    return <div data-testid="model-shell">{scopedTitle ?? 'shell'}</div>;
  },
}));

import { api } from '@/lib/api';
import type { IssueIndex } from '@/lib/issues';

describe('EventModelPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    capturedOnRefetch = undefined;
    capturedIssues = undefined;
    (api.validate as ReturnType<typeof vi.fn>).mockResolvedValue({ issues: [] });
    window.history.replaceState({}, '', '/em/shop/buy-flow');
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('shows a loading state while fetching', () => {
    (api.eventModel as ReturnType<typeof vi.fn>).mockReturnValue(new Promise(() => {}));
    render(<EventModelPage namespace="shop" slug="buy-flow" />);
    expect(screen.getByText(/Loading shop\/buy-flow/)).toBeDefined();
  });

  it('shows the ModelShell on success', async () => {
    (api.eventModel as ReturnType<typeof vi.fn>).mockResolvedValue({ entities: [] });
    render(<EventModelPage namespace="shop" slug="buy-flow" />);
    await waitFor(() => {
      expect(screen.getByTestId('model-shell')).toBeDefined();
    });
  });

  it('shows an error state when the fetch rejects', async () => {
    (api.eventModel as ReturnType<typeof vi.fn>).mockRejectedValue(new Error('not found'));
    render(<EventModelPage namespace="shop" slug="missing" />);
    await waitFor(() => {
      expect(screen.getByText('not found')).toBeDefined();
    });
    expect(screen.getByText('Could not load event model')).toBeDefined();
    expect(screen.getByRole('link', { name: /back to overview/i })).toBeDefined();
  });

  it('offers no overview link when a snapshot cannot load its board', async () => {
    (api.eventModel as ReturnType<typeof vi.fn>).mockRejectedValue(new Error('not in snapshot'));
    const { container } = render(
      <EventModelPage
        namespace="shop"
        slug="missing"
        snapshot={{ namespace: 'shop', capturedAt: '2026-10-13T00:00:00Z', branch: 'baseline', slug: 'checkout' }}
      />,
    );
    await waitFor(() => {
      expect(screen.getByText('not in snapshot')).toBeDefined();
    });
    expect(container.querySelector('a')).toBeNull();
  });

  it('keeps the captured branch and validation when a saved file has a live changeset in its URL', async () => {
    window.history.replaceState({}, '', '/saved.html?asOf=0192f000-0000-7000-8000-000000000003');
    vi.mocked(api.eventModel).mockResolvedValue({ entities: [] });
    render(
      <EventModelPage
        namespace="shop"
        slug="buy-flow"
        snapshot={{ namespace: 'shop', slug: 'buy-flow', branch: 'alex/review', capturedAt: '2026-10-13T00:00:00Z' }}
      />,
    );
    await screen.findByTestId('model-shell');
    expect(api.eventModel).toHaveBeenCalledWith('shop', 'buy-flow', {
      signal: expect.anything(),
      branch: 'alex/review',
    });
    expect(api.validate).toHaveBeenCalledWith(
      { namespace: 'shop', slug: 'buy-flow' },
      expect.objectContaining({ branch: 'alex/review' }),
    );
    expect(capturedShell.asOf).toBeUndefined();
    expect(capturedShell.onExportHtml).toBeUndefined();
    expect(capturedShell.onRefetch).toBeUndefined();
    expect(capturedShell.backHref).toBeUndefined();
  });

  it('does not update state after unmount (aborts in-flight fetch)', async () => {
    let resolveModel!: (v: { entities: unknown[] }) => void;
    (api.eventModel as ReturnType<typeof vi.fn>).mockReturnValue(
      new Promise<{ entities: unknown[] }>((r) => {
        resolveModel = r;
      }),
    );
    const { unmount } = render(<EventModelPage namespace="shop" slug="buy-flow" />);
    unmount();
    expect(() => resolveModel({ entities: [] })).not.toThrow();
  });

  // EventModelPage closes `branch` into `load` from a non-reactive
  // readBranchFromUrl() call. After BranchBar updates ?branch= (child
  // re-renders via nuqs; parent does not), the first onRefetch still
  // ships the stale branch. Assert the immediate call: a later
  // setModel-driven re-render may rebuild load and mask the bug.
  it('onRefetch uses a stale branch closure after ?branch= changes without remount', async () => {
    (api.eventModel as ReturnType<typeof vi.fn>).mockResolvedValue({ entities: [] });
    render(<EventModelPage namespace="shop" slug="buy-flow" />);
    await waitFor(() => {
      expect(screen.getByTestId('model-shell')).toBeDefined();
    });

    window.history.replaceState({}, '', '/em/shop/buy-flow?branch=alex/rework');
    (api.eventModel as ReturnType<typeof vi.fn>).mockClear();
    expect(capturedOnRefetch).toBeTypeOf('function');
    capturedOnRefetch!();

    expect(api.eventModel).toHaveBeenCalledTimes(1);
    expect(api.eventModel).toHaveBeenCalledWith('shop', 'buy-flow', expect.objectContaining({ branch: 'alex/rework' }));
  });
});

// The validator's findings existed server-side long before anything in the
// Studio asked for them. This page is where the ask lives, because
// ValidateEventModel is scoped to one EventModel id and only the /em/ route
// knows which one is open.
describe('EventModelPage: validation', () => {
  // This file registers no global auto-cleanup, so a leftover render from an
  // earlier test makes getByTestId ambiguous rather than failing loudly.
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
    capturedIssues = undefined;
    window.history.replaceState({}, '', '/em/registry/changeset-review-flow');
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  const finding = {
    severity: 'SEVERITY_WARNING',
    code: 'RM_EVENT_NOT_PROJECTED',
    message: 'no in-model read-model slice projects it',
    subject: {
      kind: 'ENTITY_KIND_READ_MODEL',
      id: { namespace: 'registry', slug: 'changesets-awaiting-review', version: '1' },
    },
    subjectField: 'source_events',
    ruleTitle: 'Read model declares an event nothing projects',
    ruleCategory: 'model',
    ruleDefaultSeverity: 'SEVERITY_WARNING',
  };

  it('validates the open event model and hands the findings to the shell', async () => {
    (api.eventModel as ReturnType<typeof vi.fn>).mockResolvedValue({ entities: [] });
    (api.validate as ReturnType<typeof vi.fn>).mockResolvedValue({ issues: [finding] });
    render(<EventModelPage namespace="registry" slug="changeset-review-flow" />);

    await waitFor(() => {
      expect(capturedIssues?.all.length).toBe(1);
    });
    expect(api.validate).toHaveBeenCalledWith(
      { namespace: 'registry', slug: 'changeset-review-flow' },
      expect.objectContaining({ signal: expect.anything() }),
    );
    expect(
      capturedIssues?.for({
        kind: 'readModel',
        id: { namespace: 'registry', slug: 'changesets-awaiting-review', version: '1' },
      })[0].code,
    ).toBe('RM_EVENT_NOT_PROJECTED');
  });

  it('still renders the board when validation fails, and reports why', async () => {
    (api.eventModel as ReturnType<typeof vi.fn>).mockResolvedValue({ entities: [] });
    (api.validate as ReturnType<typeof vi.fn>).mockRejectedValue(new Error('validate: 503'));
    render(<EventModelPage namespace="registry" slug="changeset-review-flow" />);

    await waitFor(() => {
      expect(screen.getByTestId('model-shell')).toBeDefined();
    });
    await waitFor(() => {
      expect(capturedIssues?.error).toBe('validate: 503');
    });
  });

  it('does not block the board on a validator that never answers', async () => {
    (api.eventModel as ReturnType<typeof vi.fn>).mockResolvedValue({ entities: [] });
    (api.validate as ReturnType<typeof vi.fn>).mockReturnValue(new Promise(() => {}));
    render(<EventModelPage namespace="registry" slug="changeset-review-flow" />);
    await waitFor(() => {
      expect(screen.getByTestId('model-shell')).toBeDefined();
    });
  });
});

// A past changeset is a read-only board: GetEventModelProjection rewinds it,
// nothing refetches it, and the validator, which reads the live model, stays out.
describe('EventModelPage: as of a changeset', () => {
  const AS_OF = '0192f000-0000-7000-8000-000000000003';

  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
    capturedShell = {};
    capturedIssues = undefined;
    (api.eventModel as ReturnType<typeof vi.fn>).mockResolvedValue({ entities: [] });
    (api.validate as ReturnType<typeof vi.fn>).mockResolvedValue({ issues: [] });
  });

  afterEach(() => {
    cleanup();
    window.history.replaceState({}, '', '/');
  });

  it('loads the board as of ?asOf= and freezes it', async () => {
    window.history.replaceState({}, '', `/em/acme/checkout?asOf=${AS_OF}`);
    render(<EventModelPage namespace="acme" slug="checkout" />);
    await waitFor(() => {
      expect(screen.getByTestId('model-shell')).toBeDefined();
    });
    expect(api.eventModel).toHaveBeenCalledWith(
      'acme',
      'checkout',
      expect.objectContaining({ asOf: AS_OF, branch: undefined }),
    );
    expect(api.validate).not.toHaveBeenCalled();
    expect(capturedShell.asOf).toBe(AS_OF);
    expect(capturedShell.onRefetch).toBeUndefined();
    expect(capturedShell.onExportHtml).toBeUndefined();
    expect(capturedIssues?.error).toMatch(/past changeset/);
  });

  it('marks the as-of board partial when the server clipped it', async () => {
    (api.eventModel as ReturnType<typeof vi.fn>).mockResolvedValue({ entities: [], incomplete: true });
    window.history.replaceState({}, '', `/em/acme/checkout?asOf=${AS_OF}`);
    render(<EventModelPage namespace="acme" slug="checkout" />);
    await waitFor(() => {
      expect(capturedShell.asOfIncomplete).toBe(true);
    });
  });

  it('moves a live board to a past changeset and drops the branch', async () => {
    window.history.replaceState({}, '', '/em/acme/checkout?branch=alex/rework');
    render(<EventModelPage namespace="acme" slug="checkout" />);
    await waitFor(() => {
      expect(capturedShell.onRefetch).toBeTypeOf('function');
    });
    expect(capturedShell.asOf).toBeUndefined();

    await act(async () => (capturedShell.onAsOfChange as (id: string) => void)(AS_OF));
    await waitFor(() => {
      expect(api.eventModel).toHaveBeenLastCalledWith(
        'acme',
        'checkout',
        expect.objectContaining({ asOf: AS_OF, branch: undefined }),
      );
    });
    expect(new URLSearchParams(window.location.search).get('asOf')).toBe(AS_OF);
    expect(new URLSearchParams(window.location.search).has('branch')).toBe(false);
    await waitFor(() => {
      expect(capturedShell.onRefetch).toBeUndefined();
    });
  });

  it('loads baseline history before the URL update flushes', async () => {
    vi.useFakeTimers();
    try {
      window.history.replaceState({}, '', '/em/acme/checkout?branch=alex/rework');
      await act(async () => {
        render(<EventModelPage namespace="acme" slug="checkout" />);
      });
      expect(capturedShell.onAsOfChange).toBeTypeOf('function');

      await act(async () => {
        (capturedShell.onAsOfChange as (id: string) => void)(AS_OF);
      });

      expect(new URLSearchParams(window.location.search).get('branch')).toBe('alex/rework');
      expect(api.eventModel).toHaveBeenLastCalledWith(
        'acme',
        'checkout',
        expect.objectContaining({ asOf: AS_OF, branch: undefined }),
      );
      await act(async () => vi.runAllTimersAsync());
      expect(new URLSearchParams(window.location.search).get('asOf')).toBe(AS_OF);
      expect(new URLSearchParams(window.location.search).has('branch')).toBe(false);
    } finally {
      await act(async () => vi.runAllTimersAsync());
      vi.useRealTimers();
    }
  });

  it('never renders the previous board against the new as-of while it loads', async () => {
    render(<EventModelPage namespace="acme" slug="checkout" />);
    await waitFor(() => {
      expect(screen.getByTestId('model-shell')).toBeDefined();
    });

    let resolvePast!: (v: { entities: unknown[] }) => void;
    (api.eventModel as ReturnType<typeof vi.fn>).mockReturnValue(
      new Promise<{ entities: unknown[] }>((r) => {
        resolvePast = r;
      }),
    );
    shellAsOfRenders.length = 0;
    await act(async () => (capturedShell.onAsOfChange as (id: string) => void)(AS_OF));

    expect(shellAsOfRenders).toEqual([]);
    expect(screen.queryByTestId('model-shell')).toBeNull();
    expect(screen.getByText(/Loading acme\/checkout/)).toBeDefined();

    await act(async () => resolvePast({ entities: [] }));
    expect(screen.getByTestId('model-shell')).toBeDefined();
    expect(shellAsOfRenders).toEqual([AS_OF]);

    (api.eventModel as ReturnType<typeof vi.fn>).mockReturnValue(new Promise(() => {}));
    shellAsOfRenders.length = 0;
    await act(async () => (capturedShell.onAsOfChange as (id: string | undefined) => void)(undefined));

    expect(shellAsOfRenders).toEqual([]);
    expect(screen.queryByTestId('model-shell')).toBeNull();
  });

  it('drops the as-of validation note the moment the board returns to live', async () => {
    let resolveModel!: (value: { entities: unknown[] }) => void;
    (api.eventModel as ReturnType<typeof vi.fn>).mockImplementation(
      () =>
        new Promise<{ entities: unknown[] }>((resolve) => {
          resolveModel = resolve;
        }),
    );
    window.history.replaceState({}, '', `/em/acme/checkout?asOf=${AS_OF}`);
    render(<EventModelPage namespace="acme" slug="checkout" />);
    expect(capturedIssues).toBeUndefined();
    expect(capturedShell.onAsOfChange).toBeUndefined();
    await act(async () => resolveModel({ entities: [] }));
    await waitFor(() => {
      expect(capturedIssues?.error).toMatch(/past changeset/);
    });

    (api.eventModel as ReturnType<typeof vi.fn>).mockResolvedValue({ entities: [] });
    (api.validate as ReturnType<typeof vi.fn>).mockReturnValue(new Promise(() => {}));
    await act(async () => (capturedShell.onAsOfChange as (id: string | undefined) => void)(undefined));

    await waitFor(() => {
      expect(capturedShell.asOf).toBeUndefined();
    });
    expect(capturedIssues?.error).toBeUndefined();
  });
});
