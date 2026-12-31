// Overview, the studio's landing surface (Decision: the studio is navigated,
// not filtered). One view at a time:
//   - Models: the EventModel index, grouped by namespace owner and then by
//     namespace, each model linking to /em/... This is the landing view,
//     because picking a model is what most visits are for.
//   - Domain chart: the problem-space knowledge graph (lightweight).
//   - Contexts: the context map.
// Renders without loading the whole store: only EventModel entities and
// the problem-space namespaces (Decision #29).
import { ReactFlowProvider } from '@xyflow/react';
import { ChevronRight, SearchX, X } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import type { Selection } from '@/components/canvas/Board';
import { ContextMapBoard } from '@/components/canvas/ContextMapBoard';
import { DomainChartBoard } from '@/components/canvas/DomainChartBoard';
import { kindStyle } from '@/components/canvas/StickyNode';
import { ErrorBoundary } from '@/components/ErrorBoundary';
import { IssuesProvider } from '@/components/IssuesProvider';
import { FitBoardOnResize } from '@/components/canvas/FitBoardOnResize';
import { OverviewEmptyState, overviewViews } from '@/components/OverviewBoardParts';
import { StudioPage } from '@/components/StudioPage';
import { Button } from '@/components/ui/button';
import { PageEmptyState } from '@/components/ui/empty-state';
import { SearchInput } from '@/components/ui/input';
import { PageLoading } from '@/components/ui/loading-state';
import { Tabs, TabsList, TabsTab } from '@/components/ui/tabs';
import { api, type NamespaceRegistryRow } from '@/lib/api';
import { readBranchFromUrl, withBranchQuery } from '@/lib/branch';
import { validationScopes } from '@/lib/domainchart';
import { buildProjectIssueIndex, EMPTY_ISSUE_INDEX, type IssueIndex } from '@/lib/issues';
import {
  asId,
  buildModel,
  classificationOf,
  domainOf,
  type Entity,
  type Model,
  realizesOf,
  wireKind,
} from '@/lib/model';
import { groupByOwner } from '@/lib/namespace-owner';
import { cn } from '@/lib/utils';

const STORAGE_KEY = 'overview:filter:domains';
const MODE_STORAGE_KEY = 'overview:mode';

// Overview-level visualizations of the same data. Each is the whole overview
// re-shaped, not a filter. Distinct from the per-model `?view=` on the
// ModelShell tabs, which are scoped to one event model.
const OVERVIEW_MODES = ['models', 'chart', 'contexts'] as const;
type OverviewMode = (typeof OVERVIEW_MODES)[number];
const DEFAULT_MODE: OverviewMode = 'models';

const KIND_SHORT: Record<Entity['kind'], string> = {
  event: 'event',
  command: 'command',
  readModel: 'read_model',
  processor: 'processor',
  ui: 'ui',
  persona: 'persona',
  swimlane: 'swimlane',
  commandSlice: 'command_slice',
  readModelSlice: 'read_model_slice',
  automationSlice: 'automation_slice',
  uiSlice: 'ui_slice',
  storyboard: 'storyboard',
  eventModel: 'event_model',
  component: 'component',
  externalSystem: 'external_system',
  tracker: 'tracker',
  boundedContext: 'bounded_context',
  domain: 'domain',
  subdomain: 'subdomain',
  schema: 'schema',
  project: 'project',
  screen: 'screen',
  term: 'term',
  ambiguity: 'ambiguity',
  serviceLevelIndicator: 'service_level_indicator',
  serviceLevelObjective: 'service_level_objective',
  alertPolicy: 'alert_policy',
  alertNotificationTarget: 'alert_notification_target',
  typeLibrary: 'type_library',
  channel: 'channel',
  dataStore: 'data_store',
  team: 'team',
  decision: 'decision',
  document: 'document',
  designGraph: 'design_graph',
  person: 'person',
  dataProduct: 'data_product',
  specification: 'specification',
  systemGroup: 'system_group',
  enumeration: 'enumeration',
};

function isOverviewMode(value: string | null): value is OverviewMode {
  return value !== null && (OVERVIEW_MODES as readonly string[]).includes(value);
}

function readUrlDomains(): string[] {
  const p = new URLSearchParams(window.location.search);
  const raw = p.get('domain') ?? '';
  return raw.split(',').filter(Boolean);
}

function readUrlMode(): OverviewMode | undefined {
  const raw = new URLSearchParams(window.location.search).get('mode');
  return isOverviewMode(raw) ? raw : undefined;
}

function persistDomains(slugs: string[]) {
  const p = new URLSearchParams(window.location.search);
  if (slugs.length === 0) p.delete('domain');
  else p.set('domain', slugs.join(','));
  const qs = p.toString();
  window.history.replaceState(null, '', `${window.location.pathname}${qs ? `?${qs}` : ''}`);
  try {
    if (slugs.length === 0) window.localStorage.removeItem(STORAGE_KEY);
    else window.localStorage.setItem(STORAGE_KEY, slugs.join(','));
  } catch {
    // localStorage may be unavailable; URL is the source of truth.
  }
}

function persistMode(mode: OverviewMode) {
  const p = new URLSearchParams(window.location.search);
  if (mode === DEFAULT_MODE) p.delete('mode');
  else p.set('mode', mode);
  const qs = p.toString();
  window.history.replaceState(null, '', `${window.location.pathname}${qs ? `?${qs}` : ''}`);
  try {
    if (mode === DEFAULT_MODE) window.localStorage.removeItem(MODE_STORAGE_KEY);
    else window.localStorage.setItem(MODE_STORAGE_KEY, mode);
  } catch {
    // localStorage may be unavailable; URL is the source of truth.
  }
}

export function OverviewPage() {
  const searchInput = useRef<HTMLInputElement>(null);
  const [chart, setChart] = useState<Model>();
  const [eventModels, setEventModels] = useState<Entity[]>([]);
  const [registry, setRegistry] = useState<NamespaceRegistryRow[]>();
  const [overviewError, setOverviewError] = useState<string>();
  const [searchQuery, setSearchQuery] = useState('');
  const [chartFocusKey, setChartFocusKey] = useState<string>();
  const [chartIssues, setChartIssues] = useState<IssueIndex>(EMPTY_ISSUE_INDEX);
  const [selectedDomains, setSelectedDomains] = useState<string[]>(() => {
    const fromUrl = readUrlDomains();
    if (fromUrl.length > 0) return fromUrl;
    try {
      const stored = window.localStorage.getItem(STORAGE_KEY) ?? '';
      return stored.split(',').filter(Boolean);
    } catch {
      return [];
    }
  });
  const [mode, setMode] = useState<OverviewMode>(() => {
    const fromUrl = readUrlMode();
    if (fromUrl) return fromUrl;
    try {
      const stored = window.localStorage.getItem(MODE_STORAGE_KEY);
      return isOverviewMode(stored) ? stored : DEFAULT_MODE;
    } catch {
      return DEFAULT_MODE;
    }
  });

  const selectMode = (next: OverviewMode) => {
    setMode(next);
    setSearchQuery('');
    persistMode(next);
  };

  const branch = readBranchFromUrl();

  // OverviewPage never re-reads ?branch= after mount (it isn't in the nuqs
  // tree and has no owning writer of its own), which matches its existing
  // once-per-mount idiom for ?domain=/?mode= (persistDomains/persistMode
  // patch the URL without triggering a refetch either).
  useEffect(() => {
    const ctrl = new AbortController();
    api
      .overview({ signal: ctrl.signal, branch })
      .then((res) => {
        if (ctrl.signal.aborted) return;
        const all = buildModel(res.entities ?? []);
        setEventModels(all.entities.filter((e) => e.kind === 'eventModel'));
        setChart(all);
      })
      .catch((e) => {
        if (ctrl.signal.aborted) return;
        setOverviewError(e instanceof Error ? e.message : String(e));
      });
    return () => ctrl.abort();
    // oxlint-disable-next-line react-hooks/exhaustive-deps -- intentionally mount-only, see above
  }, []);

  // The chart renders without findings until validation answers, and stays
  // without them when it fails: a marker is only ever the server's word.
  const chartOpen = mode === 'chart';
  useEffect(() => {
    if (!chart || !chartOpen) return;
    const scopes = validationScopes(chart);
    if (scopes.length === 0) return;
    const ctrl = new AbortController();
    Promise.allSettled(scopes.map((scope) => api.validateProject(scope, { signal: ctrl.signal, branch }))).then(
      (results) => {
        if (ctrl.signal.aborted) return;
        setChartIssues(
          buildProjectIssueIndex(results.flatMap((result) => (result.status === 'fulfilled' ? [result.value] : []))),
        );
      },
    );
    return () => ctrl.abort();
    // oxlint-disable-next-line react-hooks/exhaustive-deps -- branch is mount-only, see above
  }, [chart, chartOpen]);

  // Owners only shape the grouping, so a failed registry read keeps the
  // page usable with plain namespace groups.
  useEffect(() => {
    const ctrl = new AbortController();
    api
      .namespaceRegistry({ signal: ctrl.signal })
      .then((res) => {
        if (!ctrl.signal.aborted) setRegistry(res.namespaces ?? []);
      })
      .catch(() => {});
    return () => ctrl.abort();
  }, []);

  // Map EventModel namespace → owning Domain slug. EventModel lives in a
  // BoundedContext namespace; the BC realizes subdomain(s); each subdomain
  // belongs to a domain. Walk that chain once per render.
  const domainOfModel = useMemo(() => {
    if (!chart) return new Map<string, string | undefined>();
    const byNs = new Map<string, Entity>();
    for (const e of chart.entities) {
      if (e.kind === 'boundedContext') byNs.set(e.id.namespace, e);
    }
    const subdomainBySlug = new Map<string, Entity>();
    for (const e of chart.entities) {
      if (e.kind === 'subdomain') subdomainBySlug.set(`${e.id.namespace}/${e.id.slug}`, e);
    }
    const out = new Map<string, string | undefined>();
    for (const em of eventModels) {
      const bc = byNs.get(em.id.namespace);
      if (!bc) {
        out.set(em.key, undefined);
        continue;
      }
      // Pick the first realized subdomain's domain, almost always one;
      // Decision #29 says >1 is a monolith confessing.
      const sdId = realizesOf(bc)[0];
      if (!sdId) {
        out.set(em.key, undefined);
        continue;
      }
      const sd = subdomainBySlug.get(`${sdId.namespace}/${sdId.slug}`);
      if (!sd) {
        out.set(em.key, undefined);
        continue;
      }
      const dom = domainOf(sd);
      out.set(em.key, dom?.slug);
    }
    return out;
  }, [chart, eventModels]);

  const availableDomains = useMemo(() => {
    if (!chart) return [] as { slug: string; title: string; classification?: string }[];
    return chart.entities
      .filter((e) => e.kind === 'domain')
      .map((e) => ({
        slug: e.id.slug,
        title: e.title,
        classification: classificationOf(e),
      }))
      .sort((a, b) => a.title.localeCompare(b.title));
  }, [chart]);

  const homeIndex = useMemo(() => {
    const homes = new Map<string, Entity[]>();
    for (const em of eventModels) {
      homes.set(`${em.kind}:${em.id.namespace}/${em.id.slug}`, [em]);
      const members = Array.isArray(em.raw.members) ? em.raw.members : [];
      for (const member of members) {
        const rec = member as Record<string, unknown>;
        const kind = wireKind(rec.kind);
        const id = asId(rec.id);
        if (!kind || !id.namespace || !id.slug) continue;
        const key = `${kind}:${id.namespace}/${id.slug}`;
        const list = homes.get(key) ?? [];
        list.push(em);
        homes.set(key, list);
      }
    }
    return homes;
  }, [eventModels]);

  const homesFor = (entity: Entity): Entity[] =>
    homeIndex.get(`${entity.kind}:${entity.id.namespace}/${entity.id.slug}`) ?? [];

  // Validate hydrated slugs against the live domain list once it loads.
  // Persisted state may contain slugs that no longer exist (renamed,
  // deleted, or hand-crafted in localStorage); silently drop them so a
  // stale filter cannot survive across sessions or be smuggled in via
  // localStorage edits.
  useEffect(() => {
    if (!chart) return;
    const allowed = new Set(availableDomains.map((d) => d.slug));
    setSelectedDomains((prev) => {
      const next = prev.filter((s) => allowed.has(s));
      if (next.length === prev.length) return prev;
      persistDomains(next);
      return next;
    });
  }, [chart, availableDomains]);

  const toggleDomain = (slug: string) => {
    setSelectedDomains((prev) => {
      const next = prev.includes(slug) ? prev.filter((s) => s !== slug) : [...prev, slug];
      persistDomains(next);
      return next;
    });
  };

  const clearDomains = () => {
    setSelectedDomains([]);
    persistDomains([]);
  };

  const visibleEventModels = useMemo(() => {
    if (selectedDomains.length === 0) return eventModels;
    return eventModels.filter((em) => {
      const dom = domainOfModel.get(em.key);
      return dom ? selectedDomains.includes(dom) : false;
    });
  }, [eventModels, selectedDomains, domainOfModel]);

  const visibleChart = useMemo(() => {
    if (!chart || selectedDomains.length === 0) return chart;
    const wanted = new Set(selectedDomains);
    const subs = chart.entities.filter((e) => {
      if (e.kind !== 'subdomain') return false;
      const dom = domainOf(e);
      return dom ? wanted.has(dom.slug) : false;
    });
    const subKeys = new Set(subs.map((s) => `${s.id.namespace}/${s.id.slug}`));
    const contexts = chart.entities.filter(
      (e) => e.kind === 'boundedContext' && realizesOf(e).some((r) => subKeys.has(`${r.namespace}/${r.slug}`)),
    );
    const domains = chart.entities.filter((e) => e.kind === 'domain' && wanted.has(e.id.slug));
    const kept = [...domains, ...subs, ...contexts];
    const byKind = new Map<import('@/lib/model').EntityKind, Entity[]>();
    for (const e of kept) {
      const list = byKind.get(e.kind) ?? [];
      list.push(e);
      byKind.set(e.kind, list);
    }
    return {
      entities: kept,
      byKey: new Map(kept.map((e) => [e.key, e])),
      byKind,
      slices: [],
      storyboards: [],
      continuations: [],
      swimlanes: [],
      tracking: new Map(),
      namespaces: [...new Set(kept.map((e) => e.id.namespace))],
    } satisfies Model;
  }, [chart, selectedDomains]);

  // Memoize so `mode` / `error` / unrelated state toggles don't rerun the
  // O(n) group + sort. Only changes to the event-model set or the registry
  // should trigger recompute.
  const ownerGroups = useMemo(
    () =>
      groupByOwner(
        [...visibleEventModels].sort((a, b) => a.title.localeCompare(b.title)),
        (em) => em.id.namespace,
        registry,
      ),
    [visibleEventModels, registry],
  );
  const chartFocusEntity = chartFocusKey && visibleChart ? visibleChart.byKey.get(chartFocusKey) : undefined;
  const query = searchQuery.trim();
  const searchOpen = query.length >= 2;

  return (
    <StudioPage
      section="overview"
      canvas={!!chart && !searchOpen && mode !== 'models'}
      actions={
        <>
          <Tabs
            className="w-full sm:w-auto"
            value={mode}
            onValueChange={(next) => {
              if (isOverviewMode(next)) selectMode(next);
            }}
          >
            <TabsList aria-label="Overview view" className="h-11 w-full sm:h-9 sm:w-fit">
              {OVERVIEW_MODES.map((view) => {
                const { label, icon: Icon } = overviewViews[view];
                return (
                  <TabsTab key={view} value={view} className="flex-auto px-1.5 text-[13px] sm:flex-none sm:px-2.5">
                    <Icon aria-hidden className="hidden min-[400px]:block" />
                    {label}
                  </TabsTab>
                );
              })}
            </TabsList>
          </Tabs>
          <SearchInput
            ref={searchInput}
            className="h-11 sm:h-9"
            aria-label="Search models and entities"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Search models and entities"
          />
        </>
      }
      filters={
        !searchOpen && (availableDomains.length > 1 || selectedDomains.length > 0) ? (
          <fieldset aria-label="Domains" className="flex min-w-0 flex-wrap items-center gap-2">
            <span className="text-xs font-medium text-muted-foreground">Domains</span>
            {availableDomains.map((d) => {
              const active = selectedDomains.includes(d.slug);
              return (
                <button
                  key={d.slug}
                  type="button"
                  aria-pressed={active}
                  onClick={() => toggleDomain(d.slug)}
                  className={cn(
                    'inline-flex min-h-9 max-w-full items-center gap-2 rounded-md border px-3 py-1 text-[13px] font-medium wrap-anywhere transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring sm:min-h-8',
                    active
                      ? 'border-primary/30 bg-primary/5 text-primary hover:bg-primary/10'
                      : 'border-border bg-card text-foreground hover:bg-accent',
                  )}
                >
                  {d.title}
                  {d.classification && (
                    <span className={cn('text-xs font-normal', !active && 'text-muted-foreground')}>
                      {d.classification}
                    </span>
                  )}
                </button>
              );
            })}
            {selectedDomains.length > 0 && (
              <Button variant="ghost" size="sm" className="h-9 text-muted-foreground sm:h-8" onClick={clearDomains}>
                <X aria-hidden />
                Clear
              </Button>
            )}
          </fieldset>
        ) : null
      }
    >
      {overviewError ? (
        <div role="alert" className="text-xs text-red-600">
          {overviewError}
        </div>
      ) : null}
      {searchOpen ? (
        <OverviewSearchResults
          key={query}
          query={query}
          branch={branch}
          mode={mode}
          homesFor={homesFor}
          onClear={() => {
            setSearchQuery('');
            searchInput.current?.focus();
          }}
        />
      ) : !chart || !visibleChart ? (
        overviewError ? null : (
          <PageLoading>Loading overview…</PageLoading>
        )
      ) : mode === 'chart' ? (
        <>
          <section className="min-h-0 flex-1">
            <ReactFlowProvider>
              <ErrorBoundary>
                <FitBoardOnResize />
                <IssuesProvider issues={chartIssues}>
                  <DomainChartBoard
                    model={visibleChart}
                    selections={(chartFocusKey ? [{ type: 'entity', key: chartFocusKey }] : []) as Selection[]}
                    onSelect={(key) => setChartFocusKey(key)}
                  />
                </IssuesProvider>
              </ErrorBoundary>
            </ReactFlowProvider>
          </section>
          {chartFocusEntity ? (
            <div className="border-t border-border bg-card px-6 py-3">
              <div className="text-sm font-semibold">{chartFocusEntity.title}</div>
              {chartFocusEntity.doc ? (
                <p className="mt-1 text-xs text-muted-foreground">{chartFocusEntity.doc}</p>
              ) : (
                <p className="mt-1 text-xs text-muted-foreground">No charter documented yet.</p>
              )}
            </div>
          ) : null}
        </>
      ) : mode === 'contexts' ? (
        <section className="min-h-0 flex-1">
          <ReactFlowProvider>
            <ErrorBoundary>
              <FitBoardOnResize />
              <ContextMapBoard model={chart} selections={[] as Selection[]} onSelect={() => {}} />
            </ErrorBoundary>
          </ReactFlowProvider>
        </section>
      ) : eventModels.length === 0 ? (
        <OverviewEmptyState view="models" />
      ) : visibleEventModels.length === 0 ? (
        <PageEmptyState
          icon={SearchX}
          title={`No event models in the selected domain${selectedDomains.length === 1 ? '' : 's'}`}
          action={
            <Button variant="outline" size="sm" onClick={clearDomains}>
              Clear filters
            </Button>
          }
        >
          Choose another domain or clear the filters to see all event models.
        </PageEmptyState>
      ) : (
        <section aria-label="Event models" className="flex min-w-0 flex-col gap-6">
          {ownerGroups.map((group) => {
            const count = group.namespaces.reduce((n, g) => n + g.items.length, 0);
            const namespaces = group.namespaces.map(({ namespace: ns, items: list }) => (
              <div key={ns} className="flex min-w-0 flex-col gap-2">
                <h2 className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
                  <span className="font-mono text-sm font-medium wrap-anywhere">{ns}</span>{' '}
                  <span className="text-xs text-muted-foreground tabular-nums">
                    {list.length} model{list.length === 1 ? '' : 's'}
                  </span>
                </h2>
                <ul className={entryListClass}>
                  {list.map((em) => (
                    <OverviewEntry
                      key={em.key}
                      entity={em}
                      href={withBranchQuery(
                        `/em/${encodeURIComponent(em.id.namespace)}/${encodeURIComponent(em.id.slug)}`,
                        branch,
                      )}
                      members={Array.isArray(em.raw.members) ? em.raw.members.length : 0}
                      detail={em.doc}
                    />
                  ))}
                </ul>
              </div>
            ));
            if (registry === undefined)
              return (
                <div key="all" className="flex flex-col gap-6">
                  {namespaces}
                </div>
              );
            return (
              <details key={group.owner === null ? 'no-owner' : `owner:${group.owner}`} open className="group/owner">
                <summary className="flex min-h-10 cursor-pointer list-none items-center gap-2 rounded-md text-base font-semibold hover:text-primary focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring [&::-webkit-details-marker]:hidden">
                  <ChevronRight
                    className="size-4 shrink-0 text-muted-foreground group-open/owner:rotate-90"
                    aria-hidden
                  />
                  <span className="flex min-w-0 flex-wrap items-baseline gap-x-3 gap-y-1">
                    <span className="wrap-anywhere">{group.owner ?? 'no owner'}</span>{' '}
                    <span className="text-xs font-normal text-muted-foreground tabular-nums">
                      {`${group.namespaces.length} namespace${group.namespaces.length === 1 ? '' : 's'} · ${count} model${count === 1 ? '' : 's'}`}
                    </span>
                  </span>
                </summary>
                <div className="flex flex-col gap-5 pt-2 sm:pl-6">{namespaces}</div>
              </details>
            );
          })}
        </section>
      )}
    </StudioPage>
  );
}

const entryListClass = 'divide-y divide-border rounded-lg border border-border bg-card';

function OverviewEntry({
  entity,
  href,
  members,
  detail,
}: {
  entity: Entity;
  href?: string;
  members?: number;
  detail: string;
}) {
  const { icon: Icon, label } = kindStyle(entity.kind);
  const { namespace, slug, version } = entity.id;
  const row = 'flex min-w-0 items-center gap-3 px-3 py-3 text-sm sm:px-4';
  const content = (
    <>
      <span aria-hidden className={cn('shrink-0', href ? 'text-primary' : 'text-muted-foreground')}>
        <Icon className="size-4.5" />
      </span>
      <div className="flex min-w-0 flex-1 flex-col gap-x-6 gap-y-1 wrap-anywhere md:flex-row md:items-center">
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <div className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
            <span className="font-medium group-hover/entry:text-primary group-focus-visible/entry:text-primary">
              {entity.title}
            </span>{' '}
            <span className="text-xs text-muted-foreground tabular-nums">
              {members === undefined ? label : `${members} member${members === 1 ? '' : 's'}`}
            </span>
          </div>
          <span className="font-mono text-xs text-muted-foreground">
            {namespace}/{slug}@v{version}
          </span>
        </div>
        {detail && <span className="line-clamp-2 text-muted-foreground md:w-1/2">{detail}</span>}
      </div>
      {href && (
        <ChevronRight aria-hidden className="size-4 shrink-0 text-muted-foreground group-hover/entry:text-primary" />
      )}
    </>
  );

  return (
    <li>
      {href ? (
        <a
          href={href}
          className={cn(
            row,
            'group/entry rounded-md transition-colors hover:bg-accent/50 focus-visible:bg-accent/50 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring',
          )}
        >
          {content}
        </a>
      ) : (
        <div className={row}>{content}</div>
      )}
    </li>
  );
}

function OverviewSearchResults({
  query,
  branch,
  mode,
  homesFor,
  onClear,
}: {
  query: string;
  branch?: string;
  mode: OverviewMode;
  homesFor: (entity: Entity) => Entity[];
  onClear: () => void;
}) {
  const [response, setResponse] = useState<{ results: Entity[] } | { error: string }>();

  useEffect(() => {
    const ctrl = new AbortController();
    const timer = window.setTimeout(() => {
      api
        .search(query, undefined, { signal: ctrl.signal, branch })
        .then((res) => {
          if (ctrl.signal.aborted) return;
          const entities = (res.results ?? []).flatMap((hit) => (hit.entity ? [hit.entity] : []));
          setResponse({ results: buildModel(entities).entities });
        })
        .catch((e) => {
          if (ctrl.signal.aborted) return;
          setResponse({ error: e instanceof Error ? e.message : String(e) });
        });
    }, 200);
    return () => {
      window.clearTimeout(timer);
      ctrl.abort();
    };
  }, [query, branch]);

  if (!response) return <PageLoading>Searching models and entities…</PageLoading>;
  if ('error' in response)
    return (
      <div role="alert" className="text-xs text-red-600">
        {response.error}
      </div>
    );
  if (response.results.length === 0) {
    return (
      <PageEmptyState
        icon={SearchX}
        title={`No matches for “${query}”`}
        action={
          <Button variant="outline" size="sm" onClick={onClear}>
            Clear search
          </Button>
        }
      >
        Try another title or ID, or clear the search to get back to the {overviewViews[mode].label.toLowerCase()} view.
      </PageEmptyState>
    );
  }

  return (
    <section className="flex flex-col gap-3">
      <h2 className="text-base font-semibold">Search Results ({response.results.length})</h2>
      <ul className={entryListClass}>
        {response.results.map((entity) => {
          const homes = homesFor(entity);
          const href =
            homes[0] && KIND_SHORT[entity.kind]
              ? withBranchQuery(
                  `/em/${encodeURIComponent(homes[0].id.namespace)}/${encodeURIComponent(homes[0].id.slug)}?focus=${encodeURIComponent(
                    `${KIND_SHORT[entity.kind]}:${entity.id.namespace}/${entity.id.slug}`,
                  )}`,
                  branch,
                )
              : undefined;
          return (
            <OverviewEntry
              key={entity.key}
              entity={entity}
              href={href}
              detail={
                entity.kind !== 'eventModel' && homes.length > 0
                  ? `in ${homes.map((home) => home.title).join(', ')}`
                  : entity.doc
              }
            />
          );
        })}
      </ul>
    </section>
  );
}
