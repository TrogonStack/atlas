// One decision log: its records in the server's order.
//
// Order is the server's (record id in natural order, so 9 before 10) and is
// never re-sorted here: a client sort would only reorder the current page and
// misrepresent the log. Paging is therefore a stack of the server's opaque
// tokens, and any change of filter starts again from the first page, because a
// token is only meaningful for the request that produced it.
import { ScrollText, SearchX, TriangleAlert } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import {
  CompletenessNotice,
  captionClass,
  FailureNotice,
  ScopeFooter,
  SourceStateBadge,
  StatusBadge,
} from '@/components/DecisionLogParts';
import { StudioLink, StudioPage } from '@/components/StudioPage';
import { Button } from '@/components/ui/button';
import { PageEmptyState } from '@/components/ui/empty-state';
import { Input } from '@/components/ui/input';
import { PageLoading } from '@/components/ui/loading-state';
import { Select } from '@/components/ui/select';
import { tableClass } from '@/components/ui/table';
import { api, listDecisionRecords } from '@/lib/api';
import { readBranchFromUrl, withBranchQuery } from '@/lib/branch';
import {
  assigneeLabel,
  dateRangeError,
  listRecordsRequest,
  NO_FILTERS,
  namesOf,
  type PersonOption,
  projectPeople,
  projectRecordRow,
  type RecordFilters,
  readFilters,
  recordHref,
  SOURCE_STATE_LABELS,
  STATUS_LABELS,
  writeFilters,
} from '@/lib/decision-log';
import { useDecisionLogRead } from '@/lib/useDecisionLogRead';
import { cn } from '@/lib/utils';

const statusItems = [
  { value: '', label: 'Any status' },
  ...Object.entries(STATUS_LABELS).map(([value, label]) => ({ value, label })),
];
const sourceStateItems = [
  { value: '', label: 'Any source state' },
  ...Object.entries(SOURCE_STATE_LABELS).map(([value, label]) => ({ value, label })),
];

function initialFilters(): RecordFilters {
  return typeof window === 'undefined' ? NO_FILTERS : readFilters(window.location.search);
}

export function DecisionLogPage({ namespace, log }: { namespace: string; log: string }) {
  const [filters, setFilters] = useState<RecordFilters>(initialFilters);
  // tokens[i] is the token that fetches page i. Page 0 has no token.
  const [tokens, setTokens] = useState<string[]>(['']);
  const page = tokens.length - 1;
  const rangeError = dateRangeError(filters);

  const [people, setPeople] = useState<PersonOption[]>([]);
  const branchParam = readBranchFromUrl();
  useEffect(() => {
    const controller = new AbortController();
    api.model([namespace], { signal: controller.signal, branch: branchParam }).then(
      (res) => {
        if (!controller.signal.aborted) setPeople(projectPeople(res?.entities));
      },
      () => {
        // Names and filter options are a convenience: without them the page shows ref slugs and the filter keeps only the selected value.
        if (!controller.signal.aborted) setPeople([]);
      },
    );
    return () => controller.abort();
  }, [namespace, branchParam]);
  const names = useMemo(() => namesOf(people), [people]);
  const decisionMakerItems = useMemo(() => {
    const items = [{ value: '', label: 'Any decision maker' }];
    if (filters.decisionMaker && !names.has(filters.decisionMaker)) {
      items.push({ value: filters.decisionMaker, label: filters.decisionMaker });
    }
    for (const { token, label, kind } of people) {
      items.push({ value: token, label: `${label} (${kind})` });
    }
    return items;
  }, [filters.decisionMaker, names, people]);

  const request = useMemo(
    () => listRecordsRequest(namespace, log, filters, tokens[page]),
    [namespace, log, filters, tokens, page],
  );
  const [state, reload, branch] = useDecisionLogRead(
    (opts) => listDecisionRecords(request, opts),
    JSON.stringify(request),
    rangeError === undefined,
  );

  const change = (next: Partial<RecordFilters>) => {
    const merged = { ...filters, ...next };
    setFilters(merged);
    setTokens(['']);
    // Shareable and survives a reload, without adding a history entry per keystroke.
    window.history.replaceState(null, '', `${window.location.pathname}${writeFilters(window.location.search, merged)}`);
  };
  const filtered = Object.values(filters).some((value) => value !== '');

  const records = state.phase === 'ready' && Array.isArray(state.data.records) ? state.data.records : [];
  const rows = records.map(projectRecordRow);
  const nextToken = state.phase === 'ready' ? state.data.nextPageToken : undefined;

  return (
    <StudioPage
      section="decisions"
      title={
        <>
          <span className="font-mono text-muted-foreground">{namespace}</span>
          <span aria-hidden="true" className="text-muted-foreground">
            /
          </span>
          {log}
        </>
      }
      onRefresh={reload}
      footer={
        rangeError === undefined && state.phase === 'ready' ? <ScopeFooter scope={state.data.scope} /> : undefined
      }
    >
      <form
        aria-label="Filter records"
        className="flex flex-wrap items-end gap-3 rounded-xl border border-border bg-background/60 p-4"
        onSubmit={(event) => event.preventDefault()}
      >
        <div className="flex min-w-0 flex-1 basis-44 flex-col gap-1.5">
          <label htmlFor="decision-status" className={captionClass}>
            Native status
          </label>
          <Select
            id="decision-status"
            variant="field"
            aria-label="Native status"
            items={statusItems}
            value={filters.status}
            onValueChange={(status) => change({ status })}
          />
        </div>
        <div className="flex min-w-0 flex-1 basis-44 flex-col gap-1.5">
          <label htmlFor="decision-source-state" className={captionClass}>
            Source state
          </label>
          <Select
            id="decision-source-state"
            variant="field"
            aria-label="Source state"
            items={sourceStateItems}
            value={filters.sourceState}
            onValueChange={(sourceState) => change({ sourceState })}
          />
        </div>
        <div className="flex min-w-0 flex-1 basis-56 flex-col gap-1.5">
          <label htmlFor="decision-maker" className={captionClass}>
            Decision maker
          </label>
          <Select
            id="decision-maker"
            variant="field"
            aria-label="Decision maker"
            items={decisionMakerItems}
            disabled={decisionMakerItems.length === 1}
            value={filters.decisionMaker}
            onValueChange={(decisionMaker) => change({ decisionMaker })}
          />
        </div>
        <label htmlFor="decided-from" className="flex min-w-0 flex-1 basis-40 flex-col gap-1.5">
          <span className={captionClass}>Decided from</span>
          <Input
            id="decided-from"
            type="date"
            value={filters.from}
            max={filters.to || undefined}
            onChange={(event) => change({ from: event.target.value })}
          />
        </label>
        <label htmlFor="decided-to" className="flex min-w-0 flex-1 basis-40 flex-col gap-1.5">
          <span className={captionClass}>Decided to</span>
          <Input
            id="decided-to"
            type="date"
            value={filters.to}
            min={filters.from || undefined}
            onChange={(event) => change({ to: event.target.value })}
          />
        </label>
        {filtered ? (
          <Button type="button" variant="outline" className="ml-auto" onClick={() => change(NO_FILTERS)}>
            Clear filters
          </Button>
        ) : null}
        {filters.from !== '' || filters.to !== '' ? (
          <p className="basis-full text-xs text-muted-foreground">
            A record with no decided date never matches a date range.
          </p>
        ) : null}
      </form>

      {rangeError ? (
        <div
          role="alert"
          className="flex items-center gap-3 rounded-lg border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-900 shadow-sm"
        >
          <TriangleAlert className="size-5 shrink-0 text-amber-600" aria-hidden="true" />
          <p>{rangeError}</p>
        </div>
      ) : null}

      {rangeError === undefined && state.phase === 'loading' ? (
        <PageLoading>Loading decision records…</PageLoading>
      ) : null}
      {rangeError === undefined && state.phase === 'failed' ? (
        <FailureNotice failure={state.failure} onRetry={reload} />
      ) : null}

      {rangeError === undefined && state.phase === 'ready' ? (
        <>
          <CompletenessNotice
            incomplete={state.data.incomplete}
            failures={state.data.failures}
            unusable={rows.filter((row) => row.recordId === undefined).length}
          />
          <div className={records.length ? tableClass.card : 'flex flex-1 flex-col'}>
            {records.length === 0 ? (
              state.data.incomplete || state.data.failures?.length ? (
                <PageEmptyState icon={SearchX} title="No records were returned, but the check was incomplete">
                  See the notice above for what could not be checked.
                </PageEmptyState>
              ) : page > 0 ? (
                <PageEmptyState icon={ScrollText} title="This page has no records">
                  Go back to the previous page.
                </PageEmptyState>
              ) : filtered ? (
                <PageEmptyState icon={SearchX} title="No record matches these filters in the checked scope">
                  Clear the filters to see the whole log.
                </PageEmptyState>
              ) : (
                <PageEmptyState icon={ScrollText} title="No records visible in this log">
                  Check the namespace and branch, or choose another log.
                </PageEmptyState>
              )
            ) : (
              <div className="overflow-x-auto">
                <table className={tableClass.table}>
                  <caption className="sr-only">
                    Records of log {log} in namespace {namespace}, page {page + 1}
                  </caption>
                  <thead className={tableClass.head}>
                    <tr className="border-b border-border">
                      <th scope="col" className={tableClass.th}>
                        Record
                      </th>
                      <th scope="col" className={tableClass.th}>
                        Title
                      </th>
                      <th scope="col" className={tableClass.th}>
                        Native status
                      </th>
                      <th scope="col" className={tableClass.th}>
                        Source label (descriptive)
                      </th>
                      <th scope="col" className={tableClass.th}>
                        Decision makers
                      </th>
                      <th scope="col" className={tableClass.th}>
                        Decided
                      </th>
                      <th scope="col" className={tableClass.th}>
                        Source state
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {rows.map((row, index) => {
                      const href = row.recordId === undefined ? undefined : recordHref(namespace, log, row.recordId);
                      const target = href ? withBranchQuery(href, branch) : undefined;
                      return (
                        // A record id is unique within a log, and a row without one is not linkable.
                        // oxlint-disable-next-line react/no-array-index-key
                        <tr key={row.recordId ?? `row-${index}`} className={tableClass.row}>
                          <th scope="row" className={cn(tableClass.cell, 'text-left')}>
                            {target ? (
                              <StudioLink href={target} className={cn(tableClass.chip, 'hover:bg-accent')}>
                                {row.recordId}
                              </StudioLink>
                            ) : row.recordId === undefined ? (
                              <span className="font-normal text-muted-foreground">no record id</span>
                            ) : (
                              <span className={tableClass.chip}>{row.recordId}</span>
                            )}
                          </th>
                          <td className={cn(tableClass.cell, 'font-medium')}>
                            {row.title === undefined ? (
                              <span className="font-normal text-muted-foreground">untitled</span>
                            ) : target ? (
                              <StudioLink href={target} className="underline-offset-2 hover:underline">
                                {row.title}
                              </StudioLink>
                            ) : (
                              row.title
                            )}
                          </td>
                          <td className={tableClass.cell}>
                            <StatusBadge presentation={row.status} />
                          </td>
                          <td className={cn(tableClass.cell, 'text-muted-foreground')}>
                            {row.sourceStatusLabel ?? 'none'}
                          </td>
                          <td className={tableClass.cell}>
                            {row.decisionMakers.length === 0 ? (
                              <span className="text-muted-foreground">none</span>
                            ) : (
                              <ul className="flex flex-wrap gap-1">
                                {row.decisionMakers.map((maker, makerIndex) => (
                                  // The same maker may be listed twice, so the position keeps repeats distinct.
                                  // oxlint-disable-next-line react/no-array-index-key
                                  <li key={`${maker.token}-${makerIndex}`} title={maker.id}>
                                    <span className={tableClass.chip}>{assigneeLabel(maker, names)}</span>
                                  </li>
                                ))}
                              </ul>
                            )}
                          </td>
                          <td className={cn(tableClass.cell, 'tabular-nums')}>
                            {row.decidedOn ?? <span className="text-muted-foreground">not decided</span>}
                          </td>
                          <td className={tableClass.cell}>
                            <SourceStateBadge state={row.sourceState} />
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
            {page > 0 || nextToken ? (
              <nav
                aria-label="Pagination"
                className="flex flex-wrap items-center justify-between gap-2 border-t border-border bg-muted/40 px-4 py-3"
              >
                <span aria-live="polite" className="text-sm text-muted-foreground">
                  Page {page + 1}
                </span>
                <div className="flex flex-wrap items-center gap-2">
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={page === 0}
                    onClick={() => setTokens((stack) => stack.slice(0, -1))}
                  >
                    Previous page
                  </Button>
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={!nextToken}
                    onClick={() => nextToken && setTokens((stack) => [...stack, nextToken])}
                  >
                    Next page
                  </Button>
                </div>
              </nav>
            ) : null}
          </div>
        </>
      ) : null}
    </StudioPage>
  );
}
