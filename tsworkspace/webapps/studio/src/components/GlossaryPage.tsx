import { BookOpen, SearchX } from 'lucide-react';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { GlossaryComparisonPanel, GlossaryFailure } from '@/components/GlossaryReviewParts';
import { GlossaryTermPanel } from '@/components/GlossaryTermPanel';
import { StudioPage } from '@/components/StudioPage';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { PageEmptyState } from '@/components/ui/empty-state';
import { Input } from '@/components/ui/input';
import { LoadingStatus, PageLoading } from '@/components/ui/loading-state';
import { Select } from '@/components/ui/select';
import { api, getGlossaryTerm, listGlossaryEntries } from '@/lib/api';
import { readBranchFromUrl } from '@/lib/branch';
import {
  exactGlossaryId,
  glossaryIdLabel,
  glossaryStateLabel,
  sameGlossaryId,
  type GlossarySelection,
} from '@/lib/glossary';
import type { EntityId } from '@/lib/model';
import { useGlossaryRead } from '@/lib/useGlossaryRead';
import { cn } from '@/lib/utils';
import { isSafeNamespace } from '../../shared/safe-namespace.mjs';

interface LocationSelection {
  namespace: string;
  audience: string;
  exactLabel: string;
  includeUnreviewed: boolean;
  term?: EntityId;
  branch?: string;
  historical: boolean;
  error?: string;
}
function readLocation(): LocationSelection {
  const params = new URLSearchParams(window.location.search);
  const rawNamespace = params.get('namespace') ?? '';
  const namespace = rawNamespace && isSafeNamespace(rawNamespace) ? rawNamespace : '';
  const hasTerm = params.has('slug') || params.has('version');
  const term = exactGlossaryId({ namespace, slug: params.get('slug'), version: params.get('version') });
  return {
    namespace,
    audience: params.get('audience') ?? '',
    exactLabel: params.get('exactLabel') ?? '',
    includeUnreviewed: params.get('unreviewed') !== 'false',
    term,
    branch: readBranchFromUrl(),
    historical: params.has('asOf'),
    error:
      (rawNamespace && !namespace) || (hasTerm && !term)
        ? 'The glossary link does not identify a valid context and exact term version.'
        : undefined,
  };
}

export function GlossaryPage() {
  const [location, setLocation] = useState(readLocation);
  const [pageToken, setPageToken] = useState<string>();
  const [previousPages, setPreviousPages] = useState<(string | undefined)[]>([]);
  useEffect(() => {
    const onPop = () => {
      setLocation(readLocation());
      setPageToken(undefined);
      setPreviousPages([]);
    };
    window.addEventListener('popstate', onPop);
    return () => window.removeEventListener('popstate', onPop);
  }, []);
  const { namespace, audience, exactLabel, includeUnreviewed, branch, historical, term } = location;
  const selection = useMemo<GlossarySelection>(
    () => ({ namespaces: [namespace], ...(audience ? { audience } : {}), includeUnreviewed }),
    [namespace, audience, includeUnreviewed],
  );
  const loadNamespaces = useCallback((signal: AbortSignal) => api.namespaces({ signal, branch }), [branch]);
  const directory = useGlossaryRead(historical ? null : JSON.stringify(['namespaces', branch]), loadNamespaces);
  const loadCatalog = useCallback(
    (signal: AbortSignal) =>
      listGlossaryEntries(
        { selection, pageSize: 100, ...(pageToken ? { pageToken } : {}), ...(exactLabel ? { exactLabel } : {}) },
        { signal, branch },
      ),
    [selection, pageToken, exactLabel, branch],
  );
  const catalog = useGlossaryRead(
    namespace && !historical ? JSON.stringify([selection, pageToken, exactLabel, branch]) : null,
    loadCatalog,
  );
  const loadDetail = useCallback(
    (signal: AbortSignal) => getGlossaryTerm({ term: { id: term } }, { signal, branch }),
    [term, branch],
  );
  const detail = useGlossaryRead(term && !historical ? JSON.stringify([term, branch]) : null, loadDetail);
  const contexts = useMemo(() => {
    if (directory.state.status !== 'ready') return [];
    const { namespaces, labels } = directory.state.value;
    return namespaces.map((value) => ({ value, label: labels?.[value] ?? value }));
  }, [directory.state]);
  const availableContexts =
    namespace && !contexts.some((item) => item.value === namespace)
      ? [{ value: namespace, label: namespace }, ...contexts]
      : contexts;
  const entries = catalog.state.status === 'ready' ? (catalog.state.value.entries ?? []) : [];
  const filtered = Boolean(audience || exactLabel || !includeUnreviewed);
  const emptyCatalog =
    !term &&
    !pageToken &&
    catalog.state.status === 'ready' &&
    !catalog.state.value.incomplete &&
    !catalog.state.value.nextPageToken &&
    entries.length === 0;
  const updateLocation = (patch: Partial<LocationSelection>, selected?: EntityId) => {
    const next = { ...location, ...patch, term: selected, error: undefined };
    const params = new URLSearchParams(window.location.search);
    for (const key of ['namespace', 'audience', 'exactLabel', 'unreviewed', 'slug', 'version']) params.delete(key);
    if (next.namespace) params.set('namespace', next.namespace);
    if (next.audience) params.set('audience', next.audience);
    if (next.exactLabel) params.set('exactLabel', next.exactLabel);
    if (!next.includeUnreviewed) params.set('unreviewed', 'false');
    if (selected) {
      params.set('slug', selected.slug);
      params.set('version', selected.version);
    }
    window.history.replaceState(null, '', `/glossary${params.size ? `?${params}` : ''}`);
    setLocation(next);
    if (!selected) {
      setPageToken(undefined);
      setPreviousPages([]);
    }
  };
  const refresh = () => {
    directory.retry();
    catalog.retry();
    detail.retry();
  };
  return (
    <StudioPage
      section="glossary"
      onRefresh={historical ? undefined : refresh}
      actions={
        !historical && (branch || availableContexts.length > 0) ? (
          <>
            {branch ? (
              <Badge variant="outline" className="max-w-full wrap-anywhere">
                Branch: {branch}
              </Badge>
            ) : null}
            {availableContexts.length > 0 ? (
              <Select
                variant="field"
                aria-label="Bounded context"
                className="sm:w-64"
                items={[{ value: '', label: 'Choose a bounded context' }, ...availableContexts]}
                value={namespace}
                onValueChange={(namespace) => updateLocation({ namespace })}
              />
            ) : null}
          </>
        ) : null
      }
      filters={
        !historical && namespace ? (
          <div className="flex flex-wrap items-end gap-x-4 gap-y-2">
            <label htmlFor="glossary-audience" className="flex w-full flex-col gap-1.5 text-[13px] font-medium sm:w-48">
              Audience
              <Input
                id="glossary-audience"
                placeholder="Any audience"
                value={audience}
                onChange={(event) => updateLocation({ audience: event.target.value })}
              />
            </label>
            <label htmlFor="glossary-label" className="flex w-full flex-col gap-1.5 text-[13px] font-medium sm:w-48">
              Exact label
              <Input
                id="glossary-label"
                placeholder="Title or alternate label"
                value={exactLabel}
                onChange={(event) => updateLocation({ exactLabel: event.target.value })}
              />
            </label>
            <label htmlFor="glossary-unreviewed" className="flex h-9 cursor-pointer items-center gap-2 text-sm">
              <Checkbox
                id="glossary-unreviewed"
                checked={includeUnreviewed}
                onCheckedChange={(includeUnreviewed) => updateLocation({ includeUnreviewed })}
              />
              Include unreviewed candidates
            </label>
          </div>
        ) : null
      }
    >
      {historical ? (
        <output>
          Historical glossary inspection is unavailable. Return to the live glossary to inspect current evidence.
        </output>
      ) : (
        <>
          {location.error ? <p role="alert">{location.error}</p> : null}
          {directory.state.status === 'failed' ? (
            <GlossaryFailure message={directory.state.error} retry={directory.retry} />
          ) : null}
          {!namespace && directory.state.status === 'loading' ? (
            <PageLoading>Loading bounded contexts…</PageLoading>
          ) : null}
          {!namespace && !location.error && directory.state.status === 'ready' ? (
            contexts.length === 0 ? (
              <PageEmptyState icon={BookOpen} title="No bounded contexts available">
                You need access to a bounded context to browse its glossary.
              </PageEmptyState>
            ) : (
              <PageEmptyState icon={BookOpen} title="No context selected">
                Choose a bounded context to inspect its vocabulary.
              </PageEmptyState>
            )
          ) : null}
          {namespace ? (
            <div
              className={cn(
                'grid gap-6',
                emptyCatalog ? 'flex-1' : 'items-start lg:grid-cols-[minmax(18rem,1fr)_minmax(0,2fr)]',
              )}
            >
              <div className="flex min-w-0 flex-col gap-4">
                {emptyCatalog ? (
                  <PageEmptyState
                    icon={filtered ? SearchX : BookOpen}
                    title={filtered ? 'No entries match these filters' : 'No glossary entries'}
                    action={
                      filtered ? (
                        <Button
                          variant="outline"
                          onClick={() => updateLocation({ audience: '', exactLabel: '', includeUnreviewed: true })}
                        >
                          Clear filters
                        </Button>
                      ) : undefined
                    }
                  >
                    {filtered
                      ? 'Try another label or audience.'
                      : 'Choose another context or ask an agent to add terms to this one.'}
                  </PageEmptyState>
                ) : (
                  <section
                    aria-label="Glossary entries"
                    className="flex flex-col gap-3 rounded-lg border border-border bg-card p-4"
                  >
                    <h2 className="text-sm font-semibold">Vocabulary</h2>
                    {catalog.state.status === 'loading' ? <LoadingStatus>Loading glossary…</LoadingStatus> : null}
                    {catalog.state.status === 'failed' ? (
                      <GlossaryFailure message={catalog.state.error} retry={catalog.retry} />
                    ) : null}
                    {catalog.state.status === 'ready' ? (
                      <>
                        {catalog.state.value.incomplete ? (
                          <output className="text-xs text-amber-800">
                            The glossary scan is incomplete. Missing entries do not establish absence.
                          </output>
                        ) : null}
                        {entries.length === 0 ? (
                          <p className="text-xs text-muted-foreground">
                            {catalog.state.value.incomplete
                              ? 'No entries returned in this incomplete scan.'
                              : pageToken
                                ? 'No entries on this page.'
                                : 'No glossary entries.'}
                          </p>
                        ) : (
                          <ul className="flex flex-col gap-2">
                            {entries.map((entry) => {
                              const id = exactGlossaryId(entry.term?.id);
                              return (
                                <li key={id ? glossaryIdLabel(id) : JSON.stringify(entry)}>
                                  <button
                                    type="button"
                                    disabled={!id}
                                    aria-pressed={sameGlossaryId(id, term)}
                                    onClick={() => {
                                      if (id) updateLocation({}, id);
                                    }}
                                    className="flex w-full flex-col gap-2 rounded-lg border border-border p-3 text-left wrap-anywhere hover:bg-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring aria-pressed:border-primary/40 aria-pressed:bg-accent"
                                  >
                                    <span className="text-sm font-medium">
                                      {entry.title || id?.slug || 'Entry unavailable'}
                                    </span>
                                    {entry.summary ? (
                                      <span className="wrap-anywhere text-sm text-muted-foreground">
                                        {entry.summary}
                                      </span>
                                    ) : null}
                                    <span className="break-all font-mono text-xs text-muted-foreground">
                                      {id ? glossaryIdLabel(id) : 'Exact identity unavailable'}
                                    </span>
                                    <span className="flex flex-wrap gap-2">
                                      <Badge variant="secondary">{glossaryStateLabel(entry.state)}</Badge>
                                      {entry.published === true ? <Badge variant="outline">Published</Badge> : null}
                                      {entry.audience ? <Badge variant="outline">{entry.audience}</Badge> : null}
                                    </span>
                                  </button>
                                </li>
                              );
                            })}
                          </ul>
                        )}
                        <div className="flex flex-wrap gap-2 empty:hidden">
                          {previousPages.length ? (
                            <Button
                              variant="outline"
                              size="sm"
                              onClick={() => {
                                setPageToken(previousPages.at(-1));
                                setPreviousPages((pages) => pages.slice(0, -1));
                              }}
                            >
                              Previous page
                            </Button>
                          ) : null}
                          {catalog.state.value.nextPageToken ? (
                            <Button
                              variant="outline"
                              size="sm"
                              onClick={() => {
                                if (catalog.state.status === 'ready') {
                                  setPreviousPages((pages) => [...pages, pageToken]);
                                  setPageToken(catalog.state.value.nextPageToken);
                                }
                              }}
                            >
                              Next page
                            </Button>
                          ) : null}
                        </div>
                      </>
                    ) : null}
                  </section>
                )}
                <GlossaryComparisonPanel
                  key={JSON.stringify(selection)}
                  selection={selection}
                  contexts={contexts}
                  branch={branch}
                />
              </div>
              <div className="flex min-w-0 flex-col gap-4 empty:hidden">
                {detail.state.status === 'loading' ? <LoadingStatus>Loading exact term…</LoadingStatus> : null}
                {detail.state.status === 'failed' ? (
                  <GlossaryFailure message={detail.state.error} retry={detail.retry} />
                ) : null}
                {detail.state.status === 'ready' && term ? (
                  <GlossaryTermPanel
                    key={JSON.stringify([term, detail.state.value.etag])}
                    detail={detail.state.value}
                    selected={term}
                    selection={selection}
                    branch={branch}
                  />
                ) : !term && entries.some((entry) => exactGlossaryId(entry.term?.id)) ? (
                  <p className="rounded-lg border border-dashed border-border p-6 text-sm text-muted-foreground">
                    Select a term to inspect its definition, evidence and review.
                  </p>
                ) : null}
              </div>
            </div>
          ) : null}
        </>
      )}
    </StudioPage>
  );
}
