// Pieces shared by the three decision log pages: the page shell, the failure and
// completeness notices, and the presentation of enums and source states.
//
// The notices exist so a page cannot show an incomplete or failed read as an
// empty log. Every page routes its read result through them.
import { ChevronRight, CircleAlert, RefreshCw, TriangleAlert } from 'lucide-react';
import type { ComponentType, ReactNode } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import type { EnumPresentation, WireCheckedScope, WireQueryFailure } from '@/lib/decision-log';
import type { ReadFailure } from '@/lib/useDecisionLogRead';
import { cn } from '@/lib/utils';

const FAILURE_COPY: Record<ReadFailure['kind'], { title: string; body: string } | undefined> = {
  unsupported: {
    title: 'This server does not support decision logs',
    body: 'Studio is newer than the Atlas server it is talking to. Upgrade the server to read decision logs. Nothing is wrong with your data.',
  },
  'not-found': {
    title: 'Not found, or not visible to you',
    body: 'The server has no such item in the scope you can read. A hidden item and a missing one look the same.',
  },
  forbidden: {
    title: 'Not permitted',
    body: 'Your credential is not allowed to read this.',
  },
  unauthenticated: {
    title: 'A credential is required',
    body: 'Enter a valid key to read decision logs.',
  },
  'as-of': { title: 'Past changesets are not supported here', body: '' },
  failed: undefined,
};

export function FailureNotice({ failure, onRetry }: { failure: ReadFailure; onRetry?: () => void }) {
  const copy = FAILURE_COPY[failure.kind];
  const title = copy?.title ?? 'Could not load decision logs';
  const body = failure.kind === 'as-of' ? failure.message : (copy?.body ?? failure.message);
  // A failed read is shown in full so it is never mistaken for "nothing there".
  const retryable = failure.kind === 'failed' || failure.kind === 'unauthenticated';
  return (
    <div
      role="alert"
      className="flex gap-3 rounded-lg border border-red-200 bg-red-50 p-4 text-sm text-red-900 shadow-sm"
    >
      <CircleAlert className="mt-0.5 size-5 shrink-0 text-red-600" aria-hidden="true" />
      <div className="flex min-w-0 flex-col gap-2">
        <h2 className="text-sm font-semibold">{title}</h2>
        {failure.kind === 'failed' ? <p className="break-words font-mono text-xs">{failure.message}</p> : <p>{body}</p>}
        {retryable && onRetry ? (
          <div>
            <Button variant="outline" size="sm" onClick={onRetry}>
              Retry
            </Button>
          </div>
        ) : null}
      </div>
    </div>
  );
}

export function LoadingNotice({ children }: { children: ReactNode }) {
  return (
    <div className="flex flex-col gap-4">
      <output aria-live="polite" className="text-sm text-muted-foreground">
        {children}
      </output>
      <div aria-hidden="true" className="flex flex-col gap-3">
        <div className="h-20 animate-pulse rounded-lg bg-muted" />
        <div className="h-40 animate-pulse rounded-lg bg-muted" />
      </div>
    </div>
  );
}

/**
 * Whether the server finished checking. An incomplete result is a prominent
 * amber alert. Callers use `incomplete` themselves to decide how to word an
 * empty result.
 */
export function CompletenessNotice({
  incomplete,
  failures,
  unusable = 0,
}: {
  incomplete?: boolean;
  failures?: WireQueryFailure[];
  /** Entries in the response that could not be shown. */
  unusable?: number;
}) {
  const failed = Array.isArray(failures) ? failures : [];
  if (!incomplete && failed.length === 0 && unusable <= 0) return null;
  return (
    <div className="flex flex-col gap-3">
      {incomplete || failed.length > 0 ? (
        <section
          role="alert"
          aria-label="Incomplete result"
          className="flex gap-3 rounded-lg border border-amber-300 bg-amber-50 p-4 text-sm text-amber-900 shadow-sm"
        >
          <TriangleAlert className="mt-0.5 size-5 shrink-0 text-amber-600" aria-hidden="true" />
          <div className="flex min-w-0 flex-col gap-2">
            <h2 className="text-sm font-semibold">Incomplete result</h2>
            <p>
              The server could not finish checking everything you can read. What is listed is real, but anything missing
              may exist, so do not read an empty or short list as proof of absence.
            </p>
            {failed.length > 0 ? (
              <ul className="flex list-disc flex-col gap-1 pl-4">
                {failed.map((failure, index) => (
                  // The server gives no stable id for a failure, so the position is the identity.
                  // oxlint-disable-next-line react/no-array-index-key
                  <li key={index}>
                    {failure.field ? <span className="font-mono">{failure.field}: </span> : null}
                    {failure.message ?? 'No detail given'}
                    {typeof failure.code === 'number' ? ` (code ${failure.code})` : ''}
                  </li>
                ))}
              </ul>
            ) : null}
          </div>
        </section>
      ) : null}
      {unusable > 0 ? (
        <div
          role="alert"
          className="flex items-center gap-3 rounded-lg border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-900 shadow-sm"
        >
          <TriangleAlert className="size-5 shrink-0 text-amber-600" aria-hidden="true" />
          <p>
            {unusable === 1 ? '1 entry' : `${unusable} entries`} in the response could not be shown because required
            fields were missing.
          </p>
        </div>
      ) : null}
    </div>
  );
}

/** What the server says it checked: quiet, because it is context and not the result. */
export function ScopeFooter({ scope }: { scope?: WireCheckedScope }) {
  const namespaces = Array.isArray(scope?.authorizedNamespaces) ? scope.authorizedNamespaces : [];
  return (
    <div className="flex flex-wrap items-baseline gap-x-4 gap-y-1 text-xs text-muted-foreground">
      <p>
        {scope
          ? `Checked scope: ${namespaces.length > 0 ? namespaces.join(', ') : 'no namespaces reported'}${scope.branch ? `, branch ${scope.branch}` : ', baseline'}.`
          : 'The server did not report what it checked.'}
      </p>
      {scope?.revision ? (
        <p className="flex min-w-0 max-w-full items-baseline gap-1">
          <span className="shrink-0">Revision</span>
          <span className="min-w-0 max-w-xs truncate font-mono" title={scope.revision}>
            {scope.revision}
          </span>
        </p>
      ) : null}
    </div>
  );
}

interface Tone {
  badge: string;
  dot: string;
}

const NEUTRAL_TONE: Tone = { badge: 'border-border bg-muted text-muted-foreground', dot: 'bg-zinc-400' };
const UNKNOWN_TONE: Tone = { badge: 'border-amber-300 bg-amber-50 text-amber-800', dot: 'bg-amber-500' };

const STATUS_TONE: Record<string, Tone> = {
  DECISION_STATUS_PROPOSED: { badge: 'border-sky-200 bg-sky-50 text-sky-800', dot: 'bg-sky-500' },
  DECISION_STATUS_ACCEPTED: { badge: 'border-emerald-200 bg-emerald-50 text-emerald-800', dot: 'bg-emerald-500' },
  DECISION_STATUS_REJECTED: { badge: 'border-rose-200 bg-rose-50 text-rose-800', dot: 'bg-rose-500' },
  DECISION_STATUS_WITHDRAWN: { badge: 'border-zinc-200 bg-zinc-100 text-zinc-700', dot: 'bg-zinc-400' },
  DECISION_STATUS_SUPERSEDED: { badge: 'border-violet-200 bg-violet-50 text-violet-800', dot: 'bg-violet-500' },
  DECISION_STATUS_DEPRECATED: { badge: 'border-stone-300 bg-stone-100 text-stone-700', dot: 'bg-stone-600' },
};

const SOURCE_STATE_TONE: Record<string, Tone> = {
  SOURCE_STATE_CURRENT: { badge: 'border-emerald-300 bg-emerald-50 text-emerald-800', dot: 'bg-emerald-500' },
  SOURCE_STATE_STALE: { badge: 'border-amber-300 bg-amber-50 text-amber-800', dot: 'bg-amber-500' },
  SOURCE_STATE_UNAVAILABLE: { badge: 'border-red-300 bg-red-50 text-red-800', dot: 'bg-red-500' },
  SOURCE_STATE_UNDECLARED: { badge: 'border-border bg-muted text-muted-foreground', dot: 'bg-zinc-400' },
};

const CONSEQUENCE_TONE: Record<string, Tone> = {
  KIND_BENEFIT: { badge: 'border-emerald-200 bg-emerald-50 text-emerald-800', dot: 'bg-emerald-500' },
  KIND_COST: { badge: 'border-amber-200 bg-amber-50 text-amber-800', dot: 'bg-amber-500' },
  KIND_RISK: { badge: 'border-red-200 bg-red-50 text-red-800', dot: 'bg-red-500' },
  KIND_NEUTRAL: { badge: 'border-slate-200 bg-slate-50 text-slate-700', dot: 'bg-slate-400' },
};

const VERDICT_TONE: Record<string, Tone> = {
  REVIEW_VERDICT_APPROVED: { badge: 'border-emerald-200 bg-emerald-50 text-emerald-800', dot: 'bg-emerald-500' },
  REVIEW_VERDICT_REJECTED: { badge: 'border-rose-200 bg-rose-50 text-rose-800', dot: 'bg-rose-500' },
};

function toneFor(presentation: EnumPresentation, tones: Record<string, Tone>): Tone {
  // A value this build does not know is amber, never styled as known.
  if (!presentation.known) return UNKNOWN_TONE;
  return presentation.value !== undefined && Object.hasOwn(tones, presentation.value)
    ? tones[presentation.value]
    : NEUTRAL_TONE;
}

/** The dot color for a native status, shared by badges, stat tiles and proportional bars. */
export function statusDotClass(status: EnumPresentation): string {
  return toneFor(status, STATUS_TONE).dot;
}

function ToneBadge({
  presentation,
  tones,
  className,
}: {
  presentation: EnumPresentation;
  tones: Record<string, Tone>;
  className?: string;
}) {
  const tone = toneFor(presentation, tones);
  return (
    <Badge
      variant="outline"
      className={cn('gap-1.5 px-2 py-0.5 text-xs', tone.badge, className)}
      data-known={presentation.known}
    >
      <span aria-hidden="true" className={cn('size-1.5 shrink-0 rounded-full', tone.dot)} />
      {presentation.label}
    </Badge>
  );
}

/** A badge for a native status. */
export function StatusBadge({ presentation, className }: { presentation: EnumPresentation; className?: string }) {
  return <ToneBadge presentation={presentation} tones={STATUS_TONE} className={className} />;
}

export function SourceStateBadge({ state }: { state: EnumPresentation }) {
  return <ToneBadge presentation={state} tones={SOURCE_STATE_TONE} />;
}

/** A reviewer's verdict. It is descriptive and never the Decision's native status. */
export function VerdictBadge({ verdict }: { verdict: EnumPresentation }) {
  return <ToneBadge presentation={verdict} tones={VERDICT_TONE} />;
}

export function ConsequenceKindBadge({ kind }: { kind: EnumPresentation }) {
  return <ToneBadge presentation={kind} tones={CONSEQUENCE_TONE} />;
}

export const captionClass = 'text-xs font-medium uppercase tracking-wide text-muted-foreground';

export const tableClass = {
  card: 'overflow-hidden rounded-lg border border-border bg-card shadow-sm',
  table: 'w-full border-collapse text-sm',
  head: 'bg-muted/40',
  th: 'px-4 py-2.5 text-left text-xs font-medium uppercase tracking-wide text-muted-foreground',
  row: 'border-b border-border/60 align-top last:border-b-0 hover:bg-accent/40',
  cell: 'px-4 py-3 text-sm',
  chip: 'inline-flex items-center rounded-md border border-border bg-muted/50 px-1.5 py-0.5 font-mono text-xs font-medium',
} as const;

export interface Crumb {
  label: ReactNode;
  /** Absent for the current page and for ancestors that have no page of their own. */
  href?: string;
}

function Breadcrumb({ crumbs }: { crumbs: Crumb[] }) {
  return (
    <nav aria-label="Breadcrumb">
      <ol className="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
        {crumbs.map((crumb, index) => {
          const current = index === crumbs.length - 1;
          return (
            // Breadcrumbs are positional by definition.
            // oxlint-disable-next-line react/no-array-index-key
            <li key={index} className="flex items-center gap-1">
              {index > 0 ? <ChevronRight className="size-3 shrink-0" aria-hidden="true" /> : null}
              {crumb.href && !current ? (
                <a href={crumb.href} className="hover:text-foreground hover:underline">
                  {crumb.label}
                </a>
              ) : (
                <span aria-current={current ? 'page' : undefined} className={cn(current && 'text-foreground')}>
                  {crumb.label}
                </span>
              )}
            </li>
          );
        })}
      </ol>
    </nav>
  );
}

export function PageShell({
  crumbs,
  icon: Icon,
  title,
  subtitle,
  meta,
  onRefresh,
  wide = false,
  footer,
  children,
}: {
  crumbs: Crumb[];
  icon?: ComponentType<{ className?: string; 'aria-hidden'?: boolean | 'true' | 'false' }>;
  title: ReactNode;
  subtitle?: ReactNode;
  /** Shown under the title, for the facts a reader scans first. */
  meta?: ReactNode;
  onRefresh?: () => void;
  wide?: boolean;
  footer?: ReactNode;
  children: ReactNode;
}) {
  const column = wide ? 'max-w-7xl' : 'max-w-6xl';
  return (
    <div className="flex min-h-screen flex-col bg-background">
      <header className="border-b border-border bg-card px-6 py-4">
        <div className={cn('mx-auto flex w-full flex-col gap-3', column)}>
          <Breadcrumb crumbs={crumbs} />
          <div className="flex flex-wrap items-start gap-4">
            {Icon ? <Icon className="mt-1 size-5 shrink-0 text-muted-foreground" aria-hidden="true" /> : null}
            <div className="flex min-w-0 flex-1 flex-col gap-1.5">
              <h1 className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 break-words text-xl font-semibold tracking-tight">
                {title}
              </h1>
              {subtitle ? <p className="text-sm text-muted-foreground">{subtitle}</p> : null}
              {meta}
            </div>
            {onRefresh ? (
              <Button variant="outline" size="sm" onClick={onRefresh}>
                <RefreshCw aria-hidden="true" />
                Refresh
              </Button>
            ) : null}
          </div>
        </div>
      </header>
      <main className={cn('mx-auto flex w-full flex-1 flex-col gap-6 p-6', column)}>{children}</main>
      {footer ? (
        <footer className={cn('mx-auto w-full px-6 pb-6', column)}>
          <div className="border-t border-border pt-4">{footer}</div>
        </footer>
      ) : null}
    </div>
  );
}
