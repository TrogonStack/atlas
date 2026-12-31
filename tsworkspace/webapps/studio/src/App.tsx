// No react-router dependency; the pathname + history API are sufficient
// for the navigation depth we have today.
import { Compass } from 'lucide-react';
import { lazy, Suspense, useEffect, useState } from 'react';
import { CredentialPrompt } from '@/components/CredentialPrompt';
import { ErrorBoundary } from '@/components/ErrorBoundary';
import { StudioPage, StudioSectionLoading, StudioShell } from '@/components/StudioPage';
import { Button, buttonVariants } from '@/components/ui/button';
import { PageEmptyState } from '@/components/ui/empty-state';
import { ModelLoading } from '@/components/ui/loading-state';
import { subscribeUnauthenticated } from '@/lib/api';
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

type Route =
  | { kind: 'overview' | 'namespaces' | 'glossary' | 'vocabularies' }
  | { kind: 'event-model'; namespace: string; slug: string }
  | { kind: 'decisions'; decisions: Exclude<DecisionRoute, { view: 'invalid' }> };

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
    <StudioPage section="vocabularies">
      <PageEmptyState icon={Compass} title="Vocabulary explorer is turned off">
        Open Feature Preview from {usesOidc() ? 'your Account menu' : 'the Atlas Studio menu'} to enable it in this
        browser.
      </PageEmptyState>
    </StudioPage>
  );
}

function RouteContent({ route }: { route: Route }) {
  switch (route.kind) {
    case 'overview':
      return <OverviewPage />;
    case 'event-model':
      return <EventModelPage namespace={route.namespace} slug={route.slug} />;
    case 'namespaces':
      return <NamespacesPage />;
    case 'glossary':
      return <GlossaryPage />;
    case 'vocabularies':
      return <VocabularyRoute />;
    case 'decisions': {
      const decision = route.decisions;
      if (decision.view === 'record') {
        return <DecisionRecordPage namespace={decision.namespace} log={decision.log} recordId={decision.recordId} />;
      }
      if (decision.view === 'log') {
        return <DecisionLogPage namespace={decision.namespace} log={decision.log} />;
      }
      return <DecisionLogsPage />;
    }
  }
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
  const outdated = isChunkLoadError(error);
  return (
    <main className="flex grow items-center justify-center p-6">
      <div role="alert" className="flex max-w-md min-w-0 flex-col items-center gap-3 text-center">
        <h1 className="text-lg font-semibold">This page couldn’t load</h1>
        <p className="text-sm wrap-anywhere text-muted-foreground">
          {outdated ? 'Studio may have been updated. Reload to get the latest version.' : error.message}
        </p>
        <Button onClick={outdated ? () => window.location.reload() : reset}>{outdated ? 'Reload' : 'Try again'}</Button>
      </div>
    </main>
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
  const [{ route, visit }, setLocation] = useState(() => ({ route: parseLocation(), visit: 0 }));
  const [signedOut, setSignedOut] = useState(false);
  const [authFailure, setAuthFailure] = useState<string | null>(null);

  function readLocation() {
    const next = parseLocation();
    setLocation((current) => ({ route: next, visit: current.visit + 1 }));
  }

  useEffect(() => {
    window.addEventListener('popstate', readLocation);
    return () => window.removeEventListener('popstate', readLocation);
  }, []);

  function navigate(href: string) {
    if (href !== window.location.href) window.history.pushState(null, '', href);
    readLocation();
    window.scrollTo({ top: 0, left: 0, behavior: 'instant' });
  }

  useEffect(() => subscribeUnauthenticated((message) => setAuthFailure(message)), []);

  const oidc = usesOidc();
  if (loadedSignedOut()) return <SignInPage reason="arrived" />;
  if (oidc && signedOut) return <SignInPage reason="signedOut" />;
  if (oidc && authFailure !== null) return <SignInPage reason="expired" />;

  // A Studio visit resets URL-derived page state. Board query changes stay inside the live model.
  const content = (
    <ErrorBoundary
      key={route.kind === 'event-model' ? 'event-model' : visit}
      fallback={(props) => <ChunkLoadFallback {...props} />}
    >
      <Suspense
        fallback={
          route.kind === 'event-model' ? (
            <ModelLoading namespace={route.namespace} slug={route.slug} />
          ) : (
            <StudioSectionLoading section={route.kind} />
          )
        }
      >
        <RouteContent route={route} />
      </Suspense>
    </ErrorBoundary>
  );
  return (
    <>
      {authFailure !== null ? <CredentialPrompt message={authFailure} onDismiss={() => setAuthFailure(null)} /> : null}
      {route.kind === 'event-model' ? (
        content
      ) : (
        <ErrorBoundary fallback={ChunkLoadFallback}>
          <StudioShell
            section={route.kind}
            detail={route.kind === 'decisions' && route.decisions.view !== 'dashboard'}
            onNavigate={navigate}
            onSignedOut={oidc ? () => setSignedOut(true) : undefined}
          >
            {content}
          </StudioShell>
        </ErrorBoundary>
      )}
    </>
  );
}
