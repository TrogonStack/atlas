// The decision log dashboard: every decision log the caller can read, grouped
// by namespace. Read-only. Records reach Atlas through the CLI or MCP, and this
// screen only shows the outcome.
//
// A log is derived from the Decision families whose record profile names it,
// so "no logs" is a statement about what was checked, not about the store.
// The page keeps three cases apart: no log visible in a complete check, an
// incomplete check, and a failed read.
import { ScrollText } from 'lucide-react';
import { useMemo } from 'react';
import {
  CompletenessNotice,
  FailureNotice,
  LoadingNotice,
  PageShell,
  ScopeFooter,
  StatusBadge,
  statusDotClass,
  tableClass,
} from '@/components/DecisionLogParts';
import { EmptyState } from '@/components/ui/empty-state';
import { listDecisionLogs } from '@/lib/api';
import { withBranchQuery } from '@/lib/branch';
import { logHref, projectLogs, summarizeLogs, unusableLogCount } from '@/lib/decision-log';
import { useDecisionLogRead } from '@/lib/useDecisionLogRead';
import { cn } from '@/lib/utils';

function StatTile({ label, value, dotClass }: { label: string; value: string | number; dotClass?: string }) {
  return (
    <div className="rounded-lg border border-border bg-card p-4 shadow-sm">
      <dt className="flex items-center gap-2 text-xs text-muted-foreground">
        {dotClass ? <span aria-hidden="true" className={cn('size-2 rounded-full', dotClass)} /> : null}
        {label}
      </dt>
      <dd className="mt-1 text-2xl font-semibold tabular-nums">{value}</dd>
    </div>
  );
}

export function DecisionLogsPage() {
  const [state, reload, branch] = useDecisionLogRead((opts) => listDecisionLogs({}, opts), 'logs');
  const groups = useMemo(() => (state.phase === 'ready' ? projectLogs(state.data) : []), [state]);
  const totals = useMemo(() => summarizeLogs(groups), [groups]);

  return (
    <PageShell
      crumbs={[{ label: 'Overview', href: withBranchQuery('/', branch) }, { label: 'Decision logs' }]}
      icon={ScrollText}
      title="Decision logs"
      subtitle="A log is the set of decisions that name the same log in one namespace. This view is read only."
      onRefresh={reload}
      footer={state.phase === 'ready' ? <ScopeFooter scope={state.data.scope} /> : undefined}
    >
      {state.phase === 'loading' ? <LoadingNotice>Loading decision logs…</LoadingNotice> : null}
      {state.phase === 'failed' ? <FailureNotice failure={state.failure} onRetry={reload} /> : null}

      {state.phase === 'ready' ? (
        <>
          <CompletenessNotice
            incomplete={state.data.incomplete}
            failures={state.data.failures}
            unusable={unusableLogCount(state.data)}
          />
          {groups.length === 0 ? (
            <div className="flex justify-center rounded-lg border border-border bg-card py-12 shadow-sm">
              {state.data.incomplete ? (
                <EmptyState icon={ScrollText} title="No logs were returned, but the check was incomplete">
                  This is not a verified empty result. See the notice above for what could not be checked.
                </EmptyState>
              ) : (
                <EmptyState icon={ScrollText} title="No decision logs visible in the checked scope">
                  Logs appear here once a decision in a namespace you can read carries a record profile. Decisions in
                  namespaces you cannot read are never counted.
                </EmptyState>
              )}
            </div>
          ) : (
            <>
              <dl className="grid grid-cols-[repeat(auto-fit,minmax(9rem,1fr))] gap-4">
                <StatTile label="Logs" value={totals.logs} />
                <StatTile label="Records" value={totals.records ?? 'unknown'} />
                {totals.statuses.map((item) => (
                  <StatTile
                    key={item.status.value}
                    label={item.status.label}
                    value={item.count ?? 'unknown'}
                    dotClass={statusDotClass(item.status)}
                  />
                ))}
              </dl>
              {groups.map((group) => {
                const total = group.logs.reduce((n, entry) => n + (entry.recordCount ?? 0), 0);
                const exact = group.logs.every((entry) => entry.recordCount !== undefined);
                const heading = `ns-${group.namespace}`;
                return (
                  <section key={group.namespace} aria-labelledby={heading} className="flex flex-col gap-3">
                    <h2 id={heading} className="flex items-baseline gap-2 text-sm font-semibold">
                      <span className="font-mono text-base">{group.namespace}</span>
                      <span className="text-xs font-normal text-muted-foreground">
                        {group.logs.length === 1 ? '1 log' : `${group.logs.length} logs`}
                        {exact ? ` · ${total === 1 ? '1 record' : `${total} records`}` : ''}
                      </span>
                    </h2>
                    <div className={tableClass.card}>
                      <div className="overflow-x-auto">
                        <table className={tableClass.table}>
                          <caption className="sr-only">Decision logs in namespace {group.namespace}</caption>
                          <thead className={tableClass.head}>
                            <tr className="border-b border-border">
                              <th scope="col" className={tableClass.th}>
                                Log
                              </th>
                              <th scope="col" className={cn(tableClass.th, 'text-right')}>
                                Records
                              </th>
                              <th scope="col" className={tableClass.th}>
                                Status breakdown
                              </th>
                            </tr>
                          </thead>
                          <tbody>
                            {group.logs.map((entry) => {
                              const href = logHref(entry.namespace, entry.log);
                              const counted = entry.statusCounts.reduce((n, item) => n + (item.count ?? 0), 0);
                              return (
                                <tr key={entry.log} className={tableClass.row}>
                                  <th scope="row" className={cn(tableClass.cell, 'text-left font-medium')}>
                                    {href ? (
                                      <a
                                        href={withBranchQuery(href, branch)}
                                        className="underline-offset-2 hover:underline"
                                      >
                                        {entry.log}
                                      </a>
                                    ) : (
                                      <span title="This name cannot be addressed by a link">{entry.log}</span>
                                    )}
                                  </th>
                                  <td className={cn(tableClass.cell, 'text-right tabular-nums')}>
                                    {entry.recordCount ?? 'unknown'}
                                  </td>
                                  <td className={tableClass.cell}>
                                    {entry.statusCounts.length === 0 ? (
                                      <span className="text-muted-foreground">none reported</span>
                                    ) : (
                                      <div className="flex flex-col gap-2">
                                        {counted > 0 ? (
                                          <div
                                            aria-hidden="true"
                                            className="flex h-1.5 w-full max-w-sm overflow-hidden rounded-full bg-muted"
                                          >
                                            {entry.statusCounts.map((item) =>
                                              item.count ? (
                                                <div
                                                  key={item.status.value ?? item.status.label}
                                                  className={statusDotClass(item.status)}
                                                  style={{ width: `${(item.count / counted) * 100}%` }}
                                                />
                                              ) : null,
                                            )}
                                          </div>
                                        ) : null}
                                        <ul
                                          aria-label={`Records by native status in ${entry.log}`}
                                          className="flex flex-wrap gap-x-4 gap-y-1.5"
                                        >
                                          {entry.statusCounts.map((item) => (
                                            <li
                                              key={item.status.value ?? item.status.label}
                                              className="flex items-center gap-1.5"
                                            >
                                              <StatusBadge presentation={item.status} />
                                              <span className="text-xs tabular-nums text-muted-foreground">
                                                {item.count ?? '?'}
                                              </span>
                                            </li>
                                          ))}
                                        </ul>
                                      </div>
                                    )}
                                  </td>
                                </tr>
                              );
                            })}
                          </tbody>
                        </table>
                      </div>
                    </div>
                  </section>
                );
              })}
            </>
          )}
        </>
      ) : null}
    </PageShell>
  );
}
