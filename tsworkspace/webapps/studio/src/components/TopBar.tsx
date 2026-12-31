import type { Ref } from 'react';
import { ChevronLeft, History, Network } from 'lucide-react';
import { ArtifactHeader } from '@/components/ArtifactHeader';
import { AsOfTag } from '@/components/AsOfTag';
import { BranchBar } from '@/components/BranchBar';
import { DownloadYamlButton } from '@/components/DownloadYamlButton';
import { TopBarMenu } from '@/components/TopBarMenu';
import { Button } from '@/components/ui/button';
import type { StudioFeatureFlag, StudioFeatureFlags } from '@/lib/feature-flags';
import type { RealtimeStatus } from '@/lib/realtime';
import type { SnapshotStamp } from '@/lib/snapshot';
import { cn } from '@/lib/utils';

export function TopBar({
  realtime,
  error,
  onRefresh,
  scopedTitle,
  backHref,
  snapshot,
  onExportHtml,
  featureFlags,
  onFeatureFlagChange,
  branch,
  onSelectBranch,
  onOpenBranchReview,
  onOpenHistory,
  asOf,
  asOfIncomplete,
  onExitAsOf,
  historyTriggerRef,
}: {
  realtime: RealtimeStatus;
  error?: string;
  onRefresh: () => void;
  /** When set, shown after the studio name with the back chevron. */
  scopedTitle?: string;
  backHref?: string;
  /** Set when the page is a saved snapshot: live controls give way to when and where it was taken. */
  snapshot?: SnapshotStamp;
  /** Saves the board as one HTML file. Omit to hide the button. */
  onExportHtml?: () => Promise<void>;
  featureFlags?: StudioFeatureFlags;
  onFeatureFlagChange?: (feature: StudioFeatureFlag, enabled: boolean) => void;
  /** Active branch, if any (Phase 3: Studio). Omit to hide the branch UI entirely. */
  branch?: string;
  onSelectBranch?: (name: string | undefined) => void;
  onOpenBranchReview?: () => void;
  /** Opens the namespace history drawer. Omit to hide the button. */
  onOpenHistory?: () => void;
  /** Changeset the board is read as of: live, branch and menu controls give way to a read-only tag. */
  asOf?: string;
  asOfIncomplete?: boolean;
  onExitAsOf?: () => void;
  /** Receives the history button so closing the drawer can return focus to it. */
  historyTriggerRef?: Ref<HTMLButtonElement>;
}) {
  if (snapshot) return <SnapshotHeader title={scopedTitle || snapshot.slug} snapshot={snapshot} />;
  const connectionLabel = { live: 'Connected', connecting: 'Connecting', offline: 'Disconnected' }[realtime.state];
  const historyButton = onOpenHistory ? (
    <Button
      ref={historyTriggerRef}
      variant="outline"
      size="sm"
      className="shrink-0 max-sm:size-10 max-sm:p-0"
      aria-label="Namespace history"
      onClick={onOpenHistory}
    >
      <History />
      <span className="hidden md:inline">History</span>
    </Button>
  ) : null;
  return (
    <header className="relative flex shrink-0 flex-col gap-1 border-b border-border bg-card px-3 pb-2 sm:h-13 sm:flex-row sm:items-center sm:gap-3 sm:px-4 sm:pb-0">
      <div className="flex min-h-10 min-w-0 items-center gap-3">
        {backHref ? (
          <a
            href={backHref}
            className="flex h-10 shrink-0 items-center gap-1 text-[13px] text-muted-foreground hover:text-foreground"
          >
            <ChevronLeft className="h-4 w-4" />
            Overview
          </a>
        ) : null}
        <h1 className="sr-only text-sm font-semibold tracking-tight lg:not-sr-only lg:whitespace-nowrap">Atlas</h1>
        {scopedTitle ? (
          <>
            <span className="hidden text-muted-foreground lg:inline">/</span>
            <span className="min-w-0 truncate text-sm font-semibold" title={scopedTitle}>
              {scopedTitle}
            </span>
          </>
        ) : null}
      </div>
      {/* min-w-0, not shrink-0: a long branch name must ellipsize here rather than push the title out of the bar. */}
      <div className="flex min-w-0 items-center gap-1.5 sm:ml-auto sm:gap-3">
        {error ? <span className="max-w-md truncate text-xs text-red-600">{error}</span> : null}
        {asOf ? (
          <>
            {historyButton}
            <AsOfTag changesetId={asOf} incomplete={asOfIncomplete} onExit={() => onExitAsOf?.()} />
          </>
        ) : (
          <>
            <output
              aria-label="Live updates"
              title={
                realtime.detail
                  ? `${connectionLabel}: ${realtime.detail}`
                  : {
                      live: 'Connected to live model updates.',
                      connecting: 'Connecting to live model updates.',
                      offline: 'Disconnected from live model updates. Use Refresh to get the latest model.',
                    }[realtime.state]
              }
              className="flex shrink-0 items-center gap-1.5 text-xs text-muted-foreground"
            >
              <Network
                aria-hidden="true"
                className={cn(
                  'h-3.5 w-3.5',
                  realtime.state === 'live'
                    ? 'text-emerald-500'
                    : realtime.state === 'connecting'
                      ? 'text-amber-400'
                      : 'text-red-500',
                )}
              />
              <span className="sr-only">
                {connectionLabel}
                {realtime.detail ? `: ${realtime.detail}` : null}
              </span>
            </output>
            {historyButton}
            {onSelectBranch ? (
              <BranchBar branch={branch} onSelectBranch={onSelectBranch} onOpenReview={onOpenBranchReview} />
            ) : null}
            <TopBarMenu
              onRefresh={onRefresh}
              onExportHtml={onExportHtml}
              featureFlags={featureFlags}
              onFeatureFlagChange={onFeatureFlagChange}
            />
          </>
        )}
      </div>
    </header>
  );
}

function SnapshotHeader({ title, snapshot }: { title: string; snapshot: SnapshotStamp }) {
  const at = new Date(snapshot.capturedAt);
  const when = Number.isNaN(at.getTime())
    ? snapshot.capturedAt
    : at.toLocaleDateString(undefined, { dateStyle: 'medium' });
  const source = snapshot.branch || 'baseline';
  return (
    <ArtifactHeader
      title={title}
      label="Snapshot"
      summary={
        <span className="hidden min-w-0 max-w-[50%] items-center gap-2 text-xs text-muted-foreground sm:flex">
          <span className="truncate">{source}</span>
          <span aria-hidden>·</span>
          <time className="shrink-0" dateTime={snapshot.capturedAt}>
            {when}
          </time>
        </span>
      }
      actions={snapshot.manifests && <DownloadYamlButton snapshot={snapshot} />}
    >
      <dt>Event Model</dt>
      <dd>
        {snapshot.namespace}/{snapshot.slug}
      </dd>
      <dt>Branch</dt>
      <dd>{source}</dd>
      <dt>Captured</dt>
      <dd>
        <time dateTime={snapshot.capturedAt}>{snapshot.capturedAt}</time>
      </dd>
    </ArtifactHeader>
  );
}
