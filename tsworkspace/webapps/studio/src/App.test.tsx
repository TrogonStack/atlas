import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { NuqsAdapter } from 'nuqs/adapters/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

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

describe('App routing', () => {
  beforeEach(() => {
    window.localStorage.clear();
    resetFeatureFlagsForTests();
    window.history.replaceState(null, '', '/');
  });

  afterEach(() => {
    cleanup();
    window.history.replaceState(null, '', '/');
    vi.restoreAllMocks();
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

  it('renders Overview on /', async () => {
    renderApp();
    await waitFor(() => {
      expect(screen.getByTestId('overview-page')).toBeDefined();
    });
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
    expect(screen.getByRole('link', { name: 'Open Overview' }).getAttribute('href')).toBe('/?branch=review');
    const key = 'trogon-atlas.studio.feature-flags';
    for (const enabled of [true, false]) {
      act(() => {
        window.localStorage.setItem(key, JSON.stringify({ vocabularyExplorer: enabled }));
        window.dispatchEvent(new StorageEvent('storage', { key }));
      });
      await screen.findByRole('heading', {
        name: enabled ? 'Vocabulary explorer' : 'Vocabulary explorer is turned off',
      });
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
