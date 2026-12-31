import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { TopBar } from './TopBar';

describe('TopBar', () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('renders without crashing', () => {
    render(<TopBar realtime={{ state: 'offline' }} onRefresh={vi.fn()} />);
    expect(screen.getByRole('banner')).toBeDefined();
  });

  it('shows "Connected" indicator when connected', () => {
    render(<TopBar realtime={{ state: 'live' }} onRefresh={vi.fn()} />);
    expect(screen.getAllByText('Connected').length).toBeGreaterThan(0);
  });

  it('shows "Disconnected" indicator when disconnected', () => {
    render(<TopBar realtime={{ state: 'offline' }} onRefresh={vi.fn()} />);
    expect(screen.getAllByText('Disconnected').length).toBeGreaterThan(0);
  });

  it('keeps Refresh behind the actions menu and calls onRefresh from there', async () => {
    const onRefresh = vi.fn();
    render(<TopBar realtime={{ state: 'offline' }} onRefresh={onRefresh} />);
    expect(screen.queryByRole('button', { name: 'Refresh' })).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Refresh' }));
    expect(onRefresh).toHaveBeenCalledTimes(1);
  });

  it('offers Export HTML in the menu only when the page can export', async () => {
    render(<TopBar realtime={{ state: 'offline' }} onRefresh={vi.fn()} />);
    fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
    await screen.findByRole('menuitem', { name: 'Refresh' });
    expect(screen.queryByRole('menuitem', { name: 'Export HTML' })).toBeNull();
    cleanup();

    const onExportHtml = vi.fn().mockResolvedValue(undefined);
    render(<TopBar realtime={{ state: 'offline' }} onRefresh={vi.fn()} onExportHtml={onExportHtml} />);
    fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Export HTML' }));
    expect(onExportHtml).toHaveBeenCalledTimes(1);
    expect(await screen.findByTitle('Saved')).toBeDefined();
  });

  it('shows why an export failed next to the menu', async () => {
    const onExportHtml = vi.fn().mockRejectedValue(new Error('Snapshot bundle missing'));
    render(<TopBar realtime={{ state: 'offline' }} onRefresh={vi.fn()} onExportHtml={onExportHtml} />);
    fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Export HTML' }));
    expect(await screen.findByText('Snapshot bundle missing')).toBeDefined();
  });

  it('displays the scoped title when provided', () => {
    render(<TopBar realtime={{ state: 'offline' }} onRefresh={vi.fn()} scopedTitle="My Model" />);
    expect(screen.getByText('My Model')).toBeDefined();
  });

  it('renders a back link when backHref is provided', () => {
    render(<TopBar realtime={{ state: 'offline' }} onRefresh={vi.fn()} backHref="/overview" />);
    const link = screen.getByRole('link', { name: /overview/i });
    expect((link as HTMLAnchorElement).href).toContain('/overview');
  });

  it('leaves the namespace registry to the overview instead of linking it from a model', () => {
    render(<TopBar realtime={{ state: 'offline' }} onRefresh={vi.fn()} />);
    expect(screen.queryByRole('link', { name: /namespaces/i })).toBeNull();
  });

  it('displays the error message when error is provided', () => {
    render(<TopBar realtime={{ state: 'offline' }} onRefresh={vi.fn()} error="Something went wrong" />);
    expect(screen.getByText('Something went wrong')).toBeDefined();
  });

  // BUG: BranchBar is shown whenever onSelectBranch is set, and Review always
  // called `onOpenBranchReview?.()`. With a branch active but no review
  // handler, Review was a dead button.
  it('does not render a dead Review action when onOpenBranchReview is omitted', () => {
    render(
      <TopBar realtime={{ state: 'offline' }} onRefresh={vi.fn()} branch="alex/rework" onSelectBranch={vi.fn()} />,
    );
    expect(screen.queryByRole('button', { name: 'Review' })).toBeNull();
  });

  it('renders Review when onOpenBranchReview is provided', () => {
    render(
      <TopBar
        realtime={{ state: 'offline' }}
        onRefresh={vi.fn()}
        branch="alex/rework"
        onSelectBranch={vi.fn()}
        onOpenBranchReview={vi.fn()}
      />,
    );
    expect(screen.getByRole('button', { name: 'Review' })).toBeDefined();
  });

  describe('snapshot', () => {
    const snapshot = { namespace: 'shop', capturedAt: '2026-10-13T17:10:00.000Z', branch: 'alex/x', slug: 'checkout' };

    it('replaces the live controls with when and where the snapshot was taken', () => {
      render(
        <TopBar
          realtime={{ state: 'live' }}
          onRefresh={vi.fn()}
          onSelectBranch={vi.fn()}
          backHref="/"
          scopedTitle="Checkout"
          snapshot={snapshot}
        />,
      );
      expect(screen.getByRole('heading', { level: 1, name: 'Checkout' })).toBeDefined();
      expect(screen.queryByRole('definition')).toBeNull();
      fireEvent.click(screen.getByRole('button', { name: 'Snapshot details', expanded: false }));
      expect(screen.getAllByRole('definition').map((el) => el.textContent)).toEqual([
        'shop/checkout',
        'alex/x',
        snapshot.capturedAt,
      ]);
      expect(screen.queryByRole('status', { name: 'Live updates' })).toBeNull();
      expect(screen.queryByRole('button', { name: 'More actions' })).toBeNull();
      expect(screen.queryByRole('link')).toBeNull();
    });

    it('labels a snapshot without a branch as the baseline', () => {
      render(
        <TopBar realtime={{ state: 'offline' }} onRefresh={vi.fn()} snapshot={{ ...snapshot, branch: undefined }} />,
      );
      fireEvent.click(screen.getByRole('button', { name: 'Snapshot details' }));
      expect(screen.getAllByRole('definition')[1].textContent).toBe('baseline');
    });

    it('offers Download YAML only when the snapshot carries manifests', () => {
      const { rerender } = render(<TopBar realtime={{ state: 'offline' }} onRefresh={vi.fn()} snapshot={snapshot} />);
      fireEvent.click(screen.getByRole('button', { name: 'Snapshot details' }));
      expect(screen.queryByRole('button', { name: /download yaml/i })).toBeNull();
      rerender(
        <TopBar
          realtime={{ state: 'offline' }}
          onRefresh={vi.fn()}
          snapshot={{ ...snapshot, manifests: { model: 'kind: EventModel\n', external: '' } }}
        />,
      );
      expect(screen.getByRole('button', { name: /download yaml/i })).toBeDefined();
      expect(screen.queryByRole('button', { name: /external yaml/i })).toBeNull();
    });

    it('offers the external entities as their own download, one file per click', () => {
      render(
        <TopBar
          realtime={{ state: 'offline' }}
          onRefresh={vi.fn()}
          snapshot={{ ...snapshot, manifests: { model: 'kind: EventModel\n', external: 'kind: Event\n' } }}
        />,
      );
      expect(screen.queryByRole('button', { name: /download yaml/i })).toBeNull();
      fireEvent.click(screen.getByRole('button', { name: 'Snapshot details' }));
      expect(screen.getByRole('button', { name: /download yaml/i })).toBeDefined();
      expect(screen.getByRole('button', { name: /external yaml/i })).toBeDefined();
    });
  });

  it('never offers the actions menu inside a snapshot, so Export HTML cannot export an export', () => {
    render(
      <TopBar
        realtime={{ state: 'offline' }}
        onRefresh={vi.fn()}
        onExportHtml={vi.fn(() => Promise.resolve())}
        snapshot={{ namespace: 'shop', capturedAt: '2026-10-13T17:10:00.000Z', slug: 'checkout' }}
      />,
    );
    expect(screen.queryByRole('button', { name: 'More actions' })).toBeNull();
  });
});
