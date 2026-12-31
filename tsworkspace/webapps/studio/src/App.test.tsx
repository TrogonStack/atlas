import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { NuqsAdapter } from 'nuqs/adapters/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@/components/FeaturePreviewIllustration', () => ({ FeaturePreviewIllustration: () => null }));
vi.mock('@/components/OverviewPage', () => ({
  OverviewPage: () => <div data-testid="overview-page">Overview</div>,
}));
vi.mock('@/components/EventModelPage', () => ({
  EventModelPage: ({ namespace, slug }: { namespace: string; slug: string }) => (
    <div data-testid="em-page">
      {namespace}/{slug}
    </div>
  ),
}));

vi.mock('@/components/NamespacesPage', () => ({
  NamespacesPage: () => <div data-testid="namespaces-page">Namespaces</div>,
}));

vi.mock('@/components/GlossaryPage', () => ({
  GlossaryPage: () => <div data-testid="glossary-page">Glossary</div>,
}));

vi.mock('@/components/VocabularyExplorerPage', () => ({
  VocabularyExplorerPage: () => <h1>Vocabulary explorer</h1>,
}));
vi.mock('@/components/DecisionLogsPage', () => ({
  DecisionLogsPage: () => <div data-testid="decision-logs-page">Decision logs</div>,
}));
vi.mock('@/components/DecisionLogPage', () => ({
  DecisionLogPage: ({ namespace, log }: { namespace: string; log: string }) => (
    <div data-testid="decision-log-page">
      {namespace}|{log}
    </div>
  ),
}));
vi.mock('@/components/DecisionRecordPage', () => ({
  DecisionRecordPage: ({ namespace, log, recordId }: { namespace: string; log: string; recordId: string }) => (
    <div data-testid="decision-record-page">
      {namespace}|{log}|{recordId}
    </div>
  ),
}));

import App from './App';
import { reportUnauthenticated } from '@/lib/api';
import { authHeaders, setCredential } from '@/lib/credential';
import { resetFeatureFlagsForTests } from '@/lib/feature-flags';

function renderApp() {
  return render(
    <NuqsAdapter>
      <App />
    </NuqsAdapter>,
  );
}

function studioNavigation() {
  return screen.getByRole('navigation', { name: 'Studio navigation' });
}

describe('App routing', () => {
  beforeEach(() => {
    vi.stubGlobal('scrollTo', vi.fn());
    window.localStorage.clear();
    resetFeatureFlagsForTests();
    window.history.replaceState(null, '', '/');
  });

  afterEach(() => {
    cleanup();
    window.history.replaceState(null, '', '/');
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('keeps navigation mounted and preserves the branch when switching sections', async () => {
    window.history.replaceState(null, '', '/?branch=review');
    renderApp();
    const nav = studioNavigation();
    await screen.findByTestId('overview-page');
    expect(within(nav).getByRole('link', { current: 'page' }).textContent).toBe('Overview');

    for (const [name, path, destination] of [
      ['Glossary', '/glossary', 'glossary-page'],
      ['Decision logs', '/decisions', 'decision-logs-page'],
      ['Namespaces', '/namespaces', 'namespaces-page'],
      ['Overview', '/', 'overview-page'],
    ]) {
      const link = within(nav).getByRole('link', { name });
      expect(link.getAttribute('href')).toBe(`${path}?branch=review`);
      fireEvent.click(link);
      expect(studioNavigation()).toBe(nav);
      await screen.findByTestId(destination);
      expect(studioNavigation()).toBe(nav);
      expect(within(nav).getByRole('link', { current: 'page' })).toBe(link);
      expect(window.location.pathname + window.location.search).toBe(`${path}?branch=review`);
    }
  });

  it('offers the account menu for OIDC sessions and hides navigation on sign-out', async () => {
    const mode = Object.assign(document.createElement('meta'), { name: 'atlas-auth-mode', content: 'oidc' });
    document.head.append(mode);
    try {
      vi.stubGlobal(
        'fetch',
        vi.fn(async (path: string) =>
          path === '/auth/logout' ? new Response(null, { status: 204 }) : Response.json({ name: 'Ada Viewer' }),
        ),
      );
      window.history.replaceState(null, '', '/namespaces?branch=review');
      renderApp();
      expect(screen.queryByRole('button', { name: 'Studio menu' })).toBeNull();
      expect(screen.queryByText('Feature Preview')).toBeNull();
      fireEvent.click(await screen.findByRole('button', { name: 'Account: Ada Viewer' }));
      expect(await screen.findByRole('menuitem', { name: 'Feature Preview' })).toBeDefined();
      fireEvent.click(await screen.findByRole('menuitem', { name: 'Sign out' }));
      expect(await screen.findByRole('heading', { name: 'Signed out of Studio' })).toBeDefined();
      expect(screen.queryByRole('navigation', { name: 'Studio navigation' })).toBeNull();
    } finally {
      mode.remove();
    }
  });

  it('adds the explorer to navigation when enabled through Feature Preview', async () => {
    window.history.replaceState(null, '', '/glossary?branch=review');
    renderApp();
    await screen.findByTestId('glossary-page');
    expect(screen.queryByRole('link', { name: 'Vocabulary explorer' })).toBeNull();
    expect(screen.queryByText('Feature Preview')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Studio menu' }));
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Feature Preview' }));
    fireEvent.click(await screen.findByRole('tab', { name: 'Vocabulary explorer' }));
    fireEvent.click(screen.getByRole('switch', { name: 'Enable Vocabulary explorer' }));
    fireEvent.click(screen.getByRole('button', { name: 'Close Feature Preview' }));

    const nav = studioNavigation();
    const explorer = within(nav).getByRole('link', { name: 'Vocabulary explorer' });
    expect(explorer.getAttribute('href')).toBe('/vocabularies?branch=review');
    fireEvent.click(explorer);
    await screen.findByRole('heading', { name: 'Vocabulary explorer' });
    expect(within(nav).getByRole('link', { current: 'page' })).toBe(explorer);
    expect(within(nav).getByRole('link', { name: 'Overview' }).getAttribute('href')).toBe('/?branch=review');
  });

  it('requests a fresh browser session instead of prompting for a key when OIDC expires', async () => {
    const mode = document.createElement('meta');
    mode.name = 'atlas-auth-mode';
    mode.content = 'oidc';
    document.head.append(mode);
    try {
      setCredential('stale');
      expect(authHeaders()).toEqual({});
      window.history.replaceState(null, '', '/em/shop/checkout?branch=review');
      renderApp();
      await screen.findByTestId('em-page');
      act(() => reportUnauthenticated('unauthenticated'));
      expect(screen.queryByTestId('em-page')).toBeNull();
      expect(screen.queryByLabelText('API key')).toBeNull();
      const link = screen.getByRole('link', { name: 'Sign in again' });
      expect(link.getAttribute('href')).toBe('/auth/login?return_to=%2Fem%2Fshop%2Fcheckout%3Fbranch%3Dreview');
    } finally {
      mode.remove();
    }
  });

  it('waits for the person to sign in when the server sends the page without a session', () => {
    const metas = Object.entries({ 'atlas-auth-mode': 'oidc', 'atlas-auth-state': 'signed-out' }).map(
      ([name, content]) => Object.assign(document.createElement('meta'), { name, content }),
    );
    document.head.append(...metas);
    try {
      window.history.replaceState(null, '', '/em/shop/checkout?branch=review');
      renderApp();
      expect(screen.getByRole('heading', { name: 'Sign in to Studio' })).toBeDefined();
      expect(screen.queryByTestId('em-page')).toBeNull();
      const link = screen.getByRole('link', { name: 'Sign in' });
      expect(link.getAttribute('href')).toBe('/auth/login?return_to=%2Fem%2Fshop%2Fcheckout%3Fbranch%3Dreview');
    } finally {
      for (const meta of metas) meta.remove();
    }
  });

  it('renders Overview on / without the account menu in API key mode', async () => {
    renderApp();
    await screen.findByTestId('overview-page');
    expect(screen.queryByRole('button', { name: /^Account/ })).toBeNull();
    expect(within(studioNavigation()).getByRole('link', { name: 'Namespaces' }).getAttribute('href')).toBe(
      '/namespaces',
    );
  });

  it.each(['/vocabularies', '/vocabularies/?branch=review'])(
    'opens the enabled vocabulary explorer at %s',
    async (url) => {
      window.localStorage.setItem('trogon-atlas.studio.feature-flags', JSON.stringify({ vocabularyExplorer: true }));
      window.history.replaceState(null, '', url);
      renderApp();
      expect(await screen.findByRole('heading', { name: 'Vocabulary explorer' })).toBeDefined();
    },
  );

  it('gates a vocabulary bookmark and responds to preference changes in another tab', async () => {
    window.history.replaceState(null, '', '/vocabularies?branch=review');
    renderApp();
    expect(screen.getByRole('link', { name: 'Overview' }).getAttribute('href')).toBe('/?branch=review');
    expect(screen.getByText('Vocabulary explorer is turned off')).toBeDefined();
    const key = 'trogon-atlas.studio.feature-flags';
    for (const enabled of [true, false]) {
      act(() => {
        window.localStorage.setItem(key, JSON.stringify({ vocabularyExplorer: enabled }));
        window.dispatchEvent(new StorageEvent('storage', { key }));
      });
      if (enabled) {
        await waitFor(() => expect(screen.queryByText('Vocabulary explorer is turned off')).toBeNull());
        expect(await screen.findByRole('heading', { name: 'Vocabulary explorer' })).toBeDefined();
        expect(screen.getByRole('link', { name: 'Vocabulary explorer', current: 'page' })).toBeDefined();
      } else {
        expect(await screen.findByText('Vocabulary explorer is turned off')).toBeDefined();
        expect(screen.queryByRole('link', { name: 'Vocabulary explorer' })).toBeNull();
      }
    }
  });

  it.each(['/glossary', '/glossary/?namespace=sales&slug=order&version=7'])(
    'renders glossary review on %s',
    async (url) => {
      window.history.replaceState(null, '', url);
      renderApp();
      expect(await screen.findByTestId('glossary-page')).toBeDefined();
      expect(screen.queryByTestId('overview-page')).toBeNull();
    },
  );

  it('does not route a deeper glossary path to the review page', async () => {
    window.history.replaceState(null, '', '/glossary/unrecognized');
    renderApp();
    expect(await screen.findByTestId('overview-page')).toBeDefined();
    expect(screen.queryByTestId('glossary-page')).toBeNull();
  });

  it('renders EventModelPage for /em/<namespace>/<slug>', async () => {
    window.history.replaceState(null, '', '/em/shop/checkout');
    renderApp();
    await waitFor(() => {
      expect(screen.getByTestId('em-page')).toBeDefined();
    });
    expect(screen.getByText('shop/checkout')).toBeDefined();
    expect(screen.queryByRole('navigation', { name: 'Studio navigation' })).toBeNull();
  });

  it('decodes percent-encoded path segments', async () => {
    window.history.replaceState(null, '', '/em/my%2Dns/buy%2Dflow');
    renderApp();
    await waitFor(() => {
      expect(screen.getByText('my-ns/buy-flow')).toBeDefined();
    });
  });

  // BUG: decodeURIComponent throws URIError on malformed %xx; without a
  // try/catch the useState initializer crashes the first paint into the
  // ErrorBoundary. Falling back to Overview keeps routing total.
  it('falls back to Overview when a path segment is a malformed percent-encoding', async () => {
    window.history.replaceState(null, '', '/em/%ZZ/checkout');
    renderApp();
    await waitFor(() => {
      expect(screen.getByTestId('overview-page')).toBeDefined();
    });
    expect(screen.queryByTestId('em-page')).toBeNull();
  });

  // BUG: decode succeeds for ".hidden", "foo;bar", etc., but those fail
  // isSafeNamespace. Routing them to EventModelPage only to show a 400
  // error screen is worse than falling back to Overview the same way
  // malformed percent-encoding already does.
  // Note: "%2e%2e" ("..") is a bad prove-case in jsdom/browsers; the
  // path is normalized away before parseLocation runs.
  it('falls back to Overview when a decoded path segment fails isSafeNamespace', async () => {
    window.history.replaceState(null, '', '/em/.hidden/checkout');
    renderApp();
    await waitFor(() => {
      expect(screen.getByTestId('overview-page')).toBeDefined();
    });
    expect(screen.queryByTestId('em-page')).toBeNull();
  });

  it('falls back to Overview when a path segment contains shell metacharacters', async () => {
    window.history.replaceState(null, '', '/em/foo%3Bbar/checkout');
    renderApp();
    await waitFor(() => {
      expect(screen.getByTestId('overview-page')).toBeDefined();
    });
    expect(screen.queryByTestId('em-page')).toBeNull();
  });

  it('renders NamespacesPage on /namespaces', async () => {
    window.history.replaceState(null, '', '/namespaces');
    renderApp();
    await waitFor(() => {
      expect(screen.getByTestId('namespaces-page')).toBeDefined();
    });
  });

  it('accepts /namespaces with a trailing slash', async () => {
    window.history.replaceState(null, '', '/namespaces/');
    renderApp();
    await waitFor(() => {
      expect(screen.getByTestId('namespaces-page')).toBeDefined();
    });
  });

  it('does not route a deeper path under /namespaces to the registry', async () => {
    window.history.replaceState(null, '', '/namespaces/acme');
    renderApp();
    await waitFor(() => {
      expect(screen.getByTestId('overview-page')).toBeDefined();
    });
  });

  it.each(['/decisions', '/decisions/'])('renders the decision dashboard on %s', async (url) => {
    window.history.replaceState(null, '', url);
    renderApp();
    expect(await screen.findByTestId('decision-logs-page')).toBeDefined();
  });

  it('renders a decision log and decodes its encoded log name', async () => {
    window.history.replaceState(null, '', '/decisions/platform/Decisions%202026');
    renderApp();
    expect((await screen.findByTestId('decision-log-page')).textContent).toBe('platform|Decisions 2026');
  });

  it('renders a record and keeps an encoded slash inside the record id', async () => {
    window.history.replaceState(null, '', '/decisions/platform/adr/ADR%2F7');
    renderApp();
    expect((await screen.findByTestId('decision-record-page')).textContent).toBe('platform|adr|ADR/7');
  });

  it.each(['/decisions/platform/adr', '/decisions/platform/adr/0001'])(
    'marks Decision logs as the current section on %s and links to the branch dashboard',
    async (path) => {
      window.history.replaceState(null, '', `${path}?branch=review`);
      renderApp();
      const nav = studioNavigation();
      const dashboard = within(nav).getByRole('link', { name: 'Decision logs', current: 'location' });
      expect(dashboard.getAttribute('href')).toBe('/decisions?branch=review');
      expect(within(nav).queryByRole('link', { current: 'page' })).toBeNull();
      fireEvent.click(dashboard);
      await screen.findByTestId('decision-logs-page');
      expect(within(nav).getByRole('link', { current: 'page' })).toBe(dashboard);
    },
  );

  // Each of these would otherwise reach the bridge with a token it rejects, or
  // throw from decodeURIComponent on first paint.
  it.each([
    '/decisions/%ZZ/adr',
    '/decisions/.hidden/adr',
    '/decisions/platform%3Bx/adr',
    '/decisions/platform',
    '/decisions/platform/a%2Fb',
    '/decisions/platform/adr/bad%00id',
    '/decisions/platform/adr/%E0%A4%A',
    '/decisions/platform/adr/id/extra',
    '/decisions/platform/%20%20',
  ])('falls back to Overview for hostile decisions path %s', async (url) => {
    window.history.replaceState(null, '', url);
    renderApp();
    expect(await screen.findByTestId('overview-page')).toBeDefined();
    expect(screen.queryByTestId('decision-log-page')).toBeNull();
    expect(screen.queryByTestId('decision-record-page')).toBeNull();
  });

  it('does not treat a lookalike prefix as the decisions section', async () => {
    window.history.replaceState(null, '', '/decisionsx');
    renderApp();
    expect(await screen.findByTestId('overview-page')).toBeDefined();
  });

  it('updates the route on popstate (browser back/forward)', async () => {
    window.history.replaceState(null, '', '/em/shop/checkout');
    renderApp();
    await waitFor(() => {
      expect(screen.getByTestId('em-page')).toBeDefined();
    });

    window.history.pushState(null, '', '/');
    window.dispatchEvent(new PopStateEvent('popstate'));

    await waitFor(() => {
      expect(screen.getByTestId('overview-page')).toBeDefined();
    });
  });
});

describe('App credential prompt', () => {
  beforeEach(() => {
    window.history.replaceState(null, '', '/');
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('stays out of the way until something is refused', async () => {
    renderApp();
    await waitFor(() => {
      expect(screen.getByTestId('overview-page')).toBeDefined();
    });
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('asks for a key when any request comes back unauthenticated', async () => {
    renderApp();
    await waitFor(() => {
      expect(screen.getByTestId('overview-page')).toBeDefined();
    });
    const { api } = await import('@/lib/api');
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue(
        new Response(JSON.stringify({ error: 'unauthenticated' }), {
          status: 401,
          statusText: 'Unauthorized',
          headers: { 'Content-Type': 'application/json' },
        }),
      ),
    );
    await expect(api.info()).rejects.toThrow('unauthenticated');
    vi.unstubAllGlobals();
    await waitFor(() => {
      expect(screen.getByRole('dialog')).toBeDefined();
    });
    expect(screen.getByRole('alert').textContent).toContain('unauthenticated');
    // The page behind it is still mounted: the next fetch just carries the
    // new key, so there is nothing to reload.
    expect(screen.getByTestId('overview-page')).toBeDefined();
  });
});
