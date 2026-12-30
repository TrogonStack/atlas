// No react-router dependency; the pathname + history API are sufficient
// for the navigation depth we have today.
import { lazy, Suspense, useEffect, useState } from 'react';
import { CredentialPrompt } from '@/components/CredentialPrompt';
import { ErrorBoundary } from '@/components/ErrorBoundary';
import { buttonVariants } from '@/components/ui/button';
import { subscribeUnauthenticated } from '@/lib/api';
import { readBranchFromUrl, withBranchQuery } from '@/lib/branch';
import { loadedSignedOut, usesOidc } from '@/lib/credential';
import { useStudioFeatureFlags } from '@/lib/feature-flags';
import { type DecisionRoute, parseDecisionsPath } from '@/lib/decision-log';
import { isSafeNamespace } from '../shared/safe-namespace.mjs';

// Route-level code-splitting: each page lands in its own chunk so the
// landing route does not ship the bytes for EventModel pages.
const OverviewPage = lazy(() => import('@/components/OverviewPage').then((m) => ({ default: m.OverviewPage })));
const EventModelPage = lazy(() => import('@/components/EventModelPage').then((m) => ({ default: m.EventModelPage })));
const NamespacesPage = lazy(() => import('@/components/NamespacesPage').then((m) => ({ default: m.NamespacesPage })));
const GlossaryPage = lazy(() => import('@/components/GlossaryPage').then((m) => ({ default: m.GlossaryPage })));
const VocabularyExplorerPage = lazy(() =>
  import('@/components/VocabularyExplorerPage').then((m) => ({ default: m.VocabularyExplorerPage })),
);

const DecisionLogsPage = lazy(() =>
  import('@/components/DecisionLogsPage').then((m) => ({ default: m.DecisionLogsPage })),
);
const DecisionLogPage = lazy(() =>
  import('@/components/DecisionLogPage').then((m) => ({ default: m.DecisionLogPage })),
);
const DecisionRecordPage = lazy(() =>
  import('@/components/DecisionRecordPage').then((m) => ({ default: m.DecisionRecordPage })),
);

interface Route {
  kind: 'overview' | 'event-model' | 'namespaces' | 'glossary' | 'vocabularies' | 'decisions';
  namespace?: string;
  slug?: string;
  decisions?: Exclude<DecisionRoute, { view: 'invalid' }>;
}

function parseLocation(): Route {
  const path = window.location.pathname;
  if (/^\/vocabularies\/?$/.test(path)) {
    return { kind: 'vocabularies' };
  }
  const decisions = parseDecisionsPath(path);
  if (decisions) {
    // A malformed or unsafe segment falls back like the other routes: the
    // pages never fetch with a token the bridge would only reject.
    return decisions.view === 'invalid' ? { kind: 'overview' } : { kind: 'decisions', decisions };
  }
  if (/^\/glossary\/?$/.test(path)) {
    return { kind: 'glossary' };
  }
  if (/^\/namespaces\/?$/.test(path)) {
    return { kind: 'namespaces' };
  }
  // /em/<namespace>/<slug> (allow trailing slash)
  const m = path.match(/^\/em\/([^/]+)\/([^/]+)\/?$/);
  if (m) {
    // `decodeURIComponent` throws `URIError` on a malformed `%xx` sequence
    // like `/em/%ZZ/foo`. Falling back to the legacy route keeps the
    // useState initializer total, so a hostile or typo'd URL never lands
    // the app in the ErrorBoundary on the very first paint.
    // The same fallback applies when a decoded segment fails
    // `isSafeNamespace` (leading dot, `;`, etc.): routing those to
    // EventModelPage only surfaces a 400 from the bridge.
    try {
      const namespace = decodeURIComponent(m[1]);
      const slug = decodeURIComponent(m[2]);
      if (!isSafeNamespace(namespace) || !isSafeNamespace(slug)) {
        return { kind: 'overview' };
      }
      return {
        kind: 'event-model',
        namespace,
        slug,
      };
    } catch {
      return { kind: 'overview' };
    }
  }
  return { kind: 'overview' };
}

function VocabularyRoute() {
  const [flags] = useStudioFeatureFlags();
  if (flags.vocabularyExplorer) return <VocabularyExplorerPage />;
  return (
    <main className="mx-auto flex max-w-xl flex-col items-start gap-4 p-6">
      <h1 className="text-xl font-semibold">Vocabulary explorer is turned off</h1>
      <p>Open Feature Preview on the Overview page to enable Vocabulary explorer in this browser.</p>
      <a href={withBranchQuery('/', readBranchFromUrl())} className={buttonVariants({ variant: 'outline' })}>
        Open Overview
      </a>
    </main>
  );
}

function RouteLoading() {
  return (
    <output
      aria-live="polite"
      style={{
        display: 'block',
        padding: 32,
        fontFamily: 'system-ui',
        fontSize: 14,
        color: '#52525b',
      }}
    >
      Loading…
    </output>
  );
}

function isChunkLoadError(err: Error): boolean {
  return (
    err.name === 'ChunkLoadError' ||
    /Failed to fetch dynamically imported module/.test(err.message) ||
    /Loading chunk/.test(err.message) ||
    /Importing a module script failed/.test(err.message)
  );
}

function ChunkLoadFallback({ error, reset }: { error: Error; reset: () => void }) {
  return (
    <div
      role="alert"
      style={{
        padding: 32,
        fontFamily: 'system-ui',
        fontSize: 14,
        color: '#52525b',
      }}
    >
      {isChunkLoadError(error) ? (
        <>
          <p style={{ marginTop: 0 }}>A page chunk failed to load. This usually means the app was redeployed.</p>
          <button
            type="button"
            onClick={() => window.location.reload()}
            style={{
              marginTop: 12,
              padding: '6px 12px',
              borderRadius: 6,
              border: '1px solid #d1d5db',
              background: 'white',
              cursor: 'pointer',
            }}
          >
            Reload
          </button>
        </>
      ) : (
        <>
          <p style={{ marginTop: 0 }}>Something went wrong loading this page.</p>
          <pre
            style={{
              background: '#fef2f2',
              padding: 12,
              borderRadius: 6,
              overflow: 'auto',
              fontSize: 12,
            }}
          >
            {error.message}
          </pre>
          <button
            type="button"
            onClick={reset}
            style={{
              marginTop: 12,
              padding: '6px 12px',
              borderRadius: 6,
              border: '1px solid #d1d5db',
              background: 'white',
              cursor: 'pointer',
            }}
          >
            Try again
          </button>
        </>
      )}
    </div>
  );
}

const SIGN_IN_PROMPTS = {
  arrived: { title: 'Sign in to Studio', detail: 'Continue with your identity provider.', action: 'Sign in' },
  signedOut: {
    title: 'Signed out of Studio',
    detail: 'Your identity provider may still have an active session.',
    action: 'Sign in again',
  },
  expired: {
    title: 'Sign in to continue',
    detail: 'Studio could not verify your session.',
    action: 'Sign in again',
  },
};

function SignInPage({ reason }: { reason: keyof typeof SIGN_IN_PROMPTS }) {
  const { title, detail, action } = SIGN_IN_PROMPTS[reason];
  const destination = encodeURIComponent(window.location.pathname + window.location.search);
  return (
    <main className="flex min-h-screen flex-col items-center justify-center gap-4 bg-background p-6 text-foreground">
      <h1 className="text-lg font-semibold">{title}</h1>
      <p className="text-sm text-muted-foreground">{detail}</p>
      <a href={`/auth/login?return_to=${destination}`} className={buttonVariants()}>
        {action}
      </a>
    </main>
  );
}

export default function App() {
  const [route, setRoute] = useState<Route>(parseLocation);
  const [signedOut, setSignedOut] = useState(false);
  const [authFailure, setAuthFailure] = useState<string | null>(null);

  useEffect(() => {
    const onPop = () => setRoute(parseLocation());
    window.addEventListener('popstate', onPop);
    return () => window.removeEventListener('popstate', onPop);
  }, []);

  useEffect(() => subscribeUnauthenticated((message) => setAuthFailure(message)), []);

  const oidc = usesOidc();
  if (loadedSignedOut()) return <SignInPage reason="arrived" />;
  if (oidc && signedOut) return <SignInPage reason="signedOut" />;
  if (oidc && authFailure !== null) return <SignInPage reason="expired" />;

  return (
    <ErrorBoundary fallback={(props) => <ChunkLoadFallback {...props} />}>
      {authFailure !== null ? <CredentialPrompt message={authFailure} onDismiss={() => setAuthFailure(null)} /> : null}
      <Suspense fallback={<RouteLoading />}>
        {route.kind === 'vocabularies' ? (
          <VocabularyRoute />
        ) : route.kind === 'glossary' ? (
          <GlossaryPage />
        ) : route.kind === 'decisions' && route.decisions ? (
          route.decisions.view === 'record' ? (
            <DecisionRecordPage
              key={`${route.decisions.namespace}/${route.decisions.log}/${route.decisions.recordId}`}
              namespace={route.decisions.namespace}
              log={route.decisions.log}
              recordId={route.decisions.recordId}
            />
          ) : route.decisions.view === 'log' ? (
            <DecisionLogPage
              key={`${route.decisions.namespace}/${route.decisions.log}`}
              namespace={route.decisions.namespace}
              log={route.decisions.log}
            />
          ) : (
            <DecisionLogsPage />
          )
        ) : route.kind === 'namespaces' ? (
          <NamespacesPage />
        ) : route.kind === 'event-model' && route.namespace && route.slug ? (
          <EventModelPage namespace={route.namespace} slug={route.slug} />
        ) : (
          <OverviewPage onSignedOut={oidc ? () => setSignedOut(true) : undefined} />
        )}
      </Suspense>
    </ErrorBoundary>
  );
}
