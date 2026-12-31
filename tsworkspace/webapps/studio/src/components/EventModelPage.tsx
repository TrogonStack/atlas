// EventModelPage: landing for /em/<namespace>/<slug>. Loads exactly one
// EventModel's member set (plus halo) via the dedicated endpoint and hands
// it to ModelShell. The board only has to render this model, so it loads
// fast even when the store holds 1500+ entities (Decision: the unit of
// viewing is the EventModel, not the store).
import { useCallback, useEffect, useRef, useState } from 'react';
import { ModelShell } from '@/components/ModelShell';
import { ModelLoading } from '@/components/ui/loading-state';
import { api } from '@/lib/api';
import { readBranchFromUrl, useAsOfParam, withBranchQuery } from '@/lib/branch';
import { exportBoardHtml } from '@/lib/export-html';
import { buildIssueIndex, EMPTY_ISSUE_INDEX, type IssueIndex } from '@/lib/issues';
import { buildModel, type Model } from '@/lib/model';
import type { SnapshotStamp } from '@/lib/snapshot';

export function EventModelPage({
  namespace,
  slug,
  snapshot,
}: {
  namespace: string;
  slug: string;
  /** Set when the page renders a saved snapshot instead of the live store. */
  snapshot?: SnapshotStamp;
}) {
  // A loaded board, error or validation result is stamped with the view it belongs to, so a
  // render for a different view never shows it, not even for one paint.
  const [loaded, setLoaded] = useState<{ viewKey: string; model: Model }>();
  const [failed, setFailed] = useState<{ viewKey: string; message: string }>();
  const [stampedIssues, setStampedIssues] = useState<{ viewKey: string; index: IssueIndex }>();
  const [urlAsOf, setAsOf] = useAsOfParam();
  const asOf = snapshot ? undefined : urlAsOf;
  const [incomplete, setIncomplete] = useState(false);
  const viewKey = JSON.stringify([namespace, slug, asOf ?? null]);

  // Tied to an `AbortController` so unmount mid-fetch actually aborts
  // the HTTP request, not just hides its result. The 30 s default
  // timeout in `api.ts` would otherwise hold the connection open.
  // `load` is also handed to ModelShell as the realtime refetch, so a
  // store change reloads this model in place; each call aborts the
  // previous in-flight fetch.
  // Branch is read inside `load` (not closed over at render) so a
  // ?branch= change from ModelShell/BranchBar is honored on the next
  // refetch even when this page has not remounted.
  const ctrlRef = useRef<AbortController | undefined>(undefined);
  const load = useCallback(() => {
    ctrlRef.current?.abort();
    const ctrl = new AbortController();
    ctrlRef.current = ctrl;
    const branch = snapshot ? snapshot.branch : asOf ? undefined : readBranchFromUrl();
    api
      .eventModel(namespace, slug, { signal: ctrl.signal, branch, ...(asOf ? { asOf } : {}) })
      .then((res) => {
        if (ctrl.signal.aborted) return;
        setLoaded({ viewKey, model: buildModel(res.entities ?? []) });
        setIncomplete(Boolean(res.incomplete));
        setFailed(undefined);
      })
      .catch((e) => {
        if (ctrl.signal.aborted) return;
        setFailed({ viewKey, message: e instanceof Error ? e.message : String(e) });
      });
    // Validation rides alongside rather than gating the board: findings are
    // useful the moment they arrive, and a validator that is slow or down
    // must not stop the model from rendering. A failure is carried into the
    // index instead of dropped, so the panel can say "did not run" rather
    // than showing the same empty section a clean model would.
    if (asOf) {
      setStampedIssues({
        viewKey,
        index: buildIssueIndex(undefined, 'validation checks the live model, not a past changeset'),
      });
      return;
    }
    api
      .validate({ namespace, slug }, { signal: ctrl.signal, branch })
      .then((res) => {
        if (ctrl.signal.aborted) return;
        setStampedIssues({ viewKey, index: buildIssueIndex(res.issues) });
      })
      .catch((e) => {
        if (ctrl.signal.aborted) return;
        setStampedIssues({
          viewKey,
          index: buildIssueIndex(
            undefined,
            snapshot ? 'Validation was not captured.' : e instanceof Error ? e.message : String(e),
          ),
        });
      });
  }, [namespace, slug, asOf, snapshot, viewKey]);

  useEffect(() => {
    load();
    return () => {
      ctrlRef.current?.abort();
    };
  }, [load]);

  // A transient refetch failure must not replace an already-rendered
  // board with the error page; the error screen is for the initial load.
  const branch = readBranchFromUrl();
  const model = loaded?.viewKey === viewKey ? loaded.model : undefined;
  const error = failed?.viewKey === viewKey ? failed.message : undefined;
  const issues = stampedIssues?.viewKey === viewKey ? stampedIssues.index : EMPTY_ISSUE_INDEX;
  if (error && !model) {
    return (
      <div className="flex h-screen items-center justify-center p-6">
        <div className="max-w-md rounded-lg border border-red-300 bg-red-50 px-4 py-3 text-sm text-red-700">
          <div className="font-semibold">Could not load event model</div>
          <div className="mt-1 font-mono text-xs">
            {namespace}/{slug}
          </div>
          <div className="mt-2">{error}</div>
          {/* A snapshot holds one board, so it has no overview to go back to. */}
          {!snapshot && (
            <a href={withBranchQuery('/', branch)} className="mt-3 inline-block text-xs underline">
              ← Back to Overview
            </a>
          )}
        </div>
      </div>
    );
  }

  if (!model) return <ModelLoading namespace={namespace} slug={slug} />;

  const em = model.entities.find((e) => e.kind === 'eventModel' && e.id.namespace === namespace && e.id.slug === slug);
  const title = em?.title ?? `${namespace}/${slug}`;
  return (
    <ModelShell
      model={model}
      scopedTitle={title}
      backHref={snapshot ? undefined : withBranchQuery('/', branch)}
      issues={issues}
      snapshot={snapshot}
      // A snapshot or an as-of board cannot change, so it gets no refetch and therefore no live feed.
      onRefetch={snapshot || asOf ? undefined : load}
      // Read at click time: a branch switch in ModelShell does not re-render this page.
      // An export reads the live board, so a past board offers none.
      onExportHtml={
        snapshot || asOf ? undefined : () => exportBoardHtml({ namespace, slug, branch: readBranchFromUrl(), title })
      }
      historyNamespace={snapshot ? undefined : namespace}
      asOf={asOf}
      asOfIncomplete={Boolean(asOf) && incomplete}
      onAsOfChange={snapshot ? undefined : setAsOf}
    />
  );
}
