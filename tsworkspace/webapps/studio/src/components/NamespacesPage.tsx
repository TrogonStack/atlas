// The namespace registry, as a screen.
//
// Everything else in the studio treats a namespace as a string to filter on.
// This is the one place that treats it as a row with an owner, because the
// registry is what decides which namespaces a key can see at all. It is an
// observation surface: agents register and move namespaces through the CLI
// or MCP, and this screen shows the outcome.
//
// Three things are worth seeing here and nowhere else:
//
//   - the id, which is what entity keys are actually built from. A namespace
//     adopted before the registry has an id equal to its name; one minted by
//     RegisterNamespace has an opaque `ns_...`. An agent moving a namespace
//     needs the id, and there is no other surface that reports it.
//   - the owner, which is the whole of the authorization answer when SpiceDB
//     is off.
//   - whether the namespace is registered at all. The directory fails closed
//     on an unregistered namespace: it is visible to an unrestricted caller
//     and to nobody else, so a client with a scoped key sees it as simply not
//     existing. That is invisible from every other screen.
import { FolderTree, SearchX } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { StudioPage } from '@/components/StudioPage';
import { tableClass } from '@/components/ui/table';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { PageEmptyState } from '@/components/ui/empty-state';
import { SearchInput } from '@/components/ui/input';
import { LoadingStatus, PageLoading } from '@/components/ui/loading-state';
import { api, type NamespaceRegistryRow } from '@/lib/api';
import { ownerLabel } from '@/lib/namespace-owner';
import { cn } from '@/lib/utils';

export function NamespacesPage() {
  const [rows, setRows] = useState<NamespaceRegistryRow[] | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState('');
  const filterInput = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const ctrl = new AbortController();
    setLoading(true);
    setError(null);
    api.namespaceRegistry({ signal: ctrl.signal }).then(
      (res) => {
        if (ctrl.signal.aborted) return;
        setRows(res.namespaces ?? []);
        setLoading(false);
      },
      (e: unknown) => {
        if (ctrl.signal.aborted) return;
        setError(e instanceof Error ? e.message : String(e));
        setLoading(false);
      },
    );
    return () => ctrl.abort();
  }, [attempt]);

  const visible = useMemo(() => {
    if (rows == null) return [];
    const q = filter.trim().toLowerCase();
    if (q === '') return rows;
    return rows.filter(
      (r) =>
        r.name.toLowerCase().includes(q) || ownerLabel(r).toLowerCase().includes(q) || r.id.toLowerCase().includes(q),
    );
  }, [rows, filter]);

  const unregistered = useMemo(() => (rows ?? []).filter((r) => !r.registered), [rows]);

  return (
    <StudioPage
      section="namespaces"
      actions={
        rows && rows.length > 0 ? (
          <SearchInput
            ref={filterInput}
            placeholder="Filter by name, owner, or ID"
            aria-label="filter namespaces"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
          />
        ) : null
      }
      onRefresh={() => setAttempt((current) => current + 1)}
      footer={
        rows && rows.length > 0 ? <p>A scoped key shows only the namespaces that belong to its owner.</p> : undefined
      }
    >
      {error ? (
        <p role="alert" className="rounded-md border border-red-200 bg-red-50 px-3 py-2 text-xs text-red-700">
          {error}
        </p>
      ) : null}

      {unregistered.length > 0 ? (
        <section className="flex flex-col gap-2 rounded-md border border-amber-200 bg-amber-50 px-3 py-3">
          <h2 className="text-xs font-semibold text-amber-900">
            {unregistered.length === 1
              ? '1 namespace holds entities but has no registry row'
              : `${unregistered.length} namespaces hold entities but have no registry row`}
          </h2>
          <p className="text-xs text-amber-800">
            Nobody owns these, so a key scoped to an owner cannot see them at all. An agent claiming one through the CLI
            or MCP records an owner and makes it visible to that owner.
          </p>
          <ul className="flex flex-wrap gap-2 text-xs text-amber-900">
            {unregistered.map((r) => (
              <li key={r.name} className="wrap-anywhere font-mono">
                {r.name}
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {loading ? (
        visible.length > 0 ? (
          <LoadingStatus>Refreshing namespaces…</LoadingStatus>
        ) : (
          <PageLoading>Loading namespaces…</PageLoading>
        )
      ) : null}
      {!loading && !error && rows && visible.length === 0 ? (
        rows.length === 0 ? (
          <PageEmptyState icon={FolderTree} title="No namespaces yet">
            Ask an agent to register a namespace or add entities to the store.
          </PageEmptyState>
        ) : (
          <PageEmptyState
            icon={SearchX}
            title="No namespace matches that filter"
            action={
              <Button
                variant="outline"
                size="sm"
                onClick={() => {
                  setFilter('');
                  filterInput.current?.focus();
                }}
              >
                Clear filter
              </Button>
            }
          >
            The filter checks name, owner, and ID.{' '}
            {rows.length === 1 ? 'Clear it to see the namespace.' : `Clear it to see all ${rows.length} namespaces.`}
          </PageEmptyState>
        )
      ) : null}
      {visible.length > 0 ? (
        <div className={cn(tableClass.card, 'overflow-x-auto')}>
          <table className={tableClass.table}>
            <caption className="sr-only">Namespace registry</caption>
            <thead className={tableClass.head}>
              <tr className="border-b border-border">
                <th scope="col" className={tableClass.th}>
                  Name
                </th>
                <th scope="col" className={tableClass.th}>
                  Owner
                </th>
                <th scope="col" className={tableClass.th}>
                  ID
                </th>
                <th scope="col" className={cn(tableClass.th, 'text-right')}>
                  Entities
                </th>
              </tr>
            </thead>
            <tbody>
              {visible.map((row) => (
                <tr key={row.id || `unregistered:${row.name}`} className={tableClass.row}>
                  <th scope="row" className={cn(tableClass.cell, 'text-left font-medium')}>
                    {row.name}
                    {row.registered ? null : (
                      <Badge variant="outline" className="ml-2 border-amber-300 text-amber-700">
                        unregistered
                      </Badge>
                    )}
                  </th>
                  <td className={cn(tableClass.cell, 'text-muted-foreground')}>
                    {row.registered ? ownerLabel(row) : 'no owner'}
                  </td>
                  <td className={cn(tableClass.cell, 'font-mono text-xs text-muted-foreground')}>
                    {row.id || 'not minted'}
                  </td>
                  <td className={cn(tableClass.cell, 'text-right tabular-nums')}>{row.entityCount}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : null}
    </StudioPage>
  );
}
