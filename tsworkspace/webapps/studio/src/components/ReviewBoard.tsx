import { ReactFlowProvider } from '@xyflow/react';
import { ArrowRight, ChevronRight, Layers, X } from 'lucide-react';
import { useMemo, useState } from 'react';
import type { BranchStatus } from '@/lib/branch';
import { asId, buildModel, type Entity, entityKey, type Model, wireKind } from '@/lib/model';
import { layoutReview } from '@/lib/review-layout';
import { sliceMembers } from '@/lib/sliceview';
import { cn } from '@/lib/utils';
import { Board, type Selection } from './canvas/Board';
import { kindStyle } from './canvas/StickyNode';

export interface ReviewSnapshot {
  version: 1;
  domain: string;
  model: string;
  base: string;
  head: string;
  before: Parameters<typeof buildModel>[0];
  after: Parameters<typeof buildModel>[0];
  changes: { key: string; status: BranchStatus }[];
}

const STATUS = {
  added: { label: 'Added', color: 'bg-emerald-50 text-emerald-800' },
  changed: { label: 'Changed', color: 'bg-sky-50 text-sky-800' },
  deleted: { label: 'Deleted', color: 'bg-zinc-100 text-zinc-700' },
  conflict: { label: 'Conflict', color: 'bg-red-50 text-red-800' },
};

type Revision = 'Baseline' | 'Proposed';

export function ReviewBoard({ review }: { review: ReviewSnapshot }) {
  const revisions = useMemo(
    () => ({ Baseline: buildModel(review.before), Proposed: buildModel(review.after) }),
    [review],
  );
  const changes = useMemo(() => new Map(review.changes.map(({ key, status }) => [key, status])), [review]);
  const [revision, setRevision] = useState<Revision>(review.after.length ? 'Proposed' : 'Baseline');
  const [selection, setSelection] = useState<Selection>();
  const [focus, setFocus] = useState<{ key: string; n: number }>();
  const model = revisions[revision];
  const other = revisions[revision === 'Proposed' ? 'Baseline' : 'Proposed'];
  const selected = selection?.type === 'entity' ? model.byKey.get(selection.key) : undefined;
  const eventModel = model.byKey.get(`eventModel:${review.model}`);
  const title = eventModel?.title || review.model;

  function inspect(key: string) {
    if (!model.byKey.has(key)) setRevision(revision === 'Proposed' ? 'Baseline' : 'Proposed');
    setSelection({ type: 'entity', key });
    setFocus((last) => ({ key, n: (last?.n ?? 0) + 1 }));
  }

  function switchTo(next: Revision) {
    if (next === revision) return;
    setRevision(next);
    if (selected && revisions[next].byKey.has(selected.key)) inspect(selected.key);
    else {
      setSelection(undefined);
      setFocus(undefined);
    }
  }

  return (
    <main aria-label="Event Model review" className="flex h-dvh min-h-[28rem] flex-col text-sm">
      <header className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-2 border-b border-border bg-card px-4 py-3 md:flex">
        <div className="flex min-w-0 flex-1 items-center gap-3">
          <Layers aria-hidden className="hidden size-5 shrink-0 text-primary sm:block" />
          <div className="min-w-0">
            <h1 className="truncate text-base font-semibold" title={title}>
              {eventModel ? (
                <button
                  type="button"
                  className="max-w-full truncate align-top hover:text-primary hover:underline"
                  title="Inspect Event Model members"
                  onClick={() => inspect(eventModel.key)}
                >
                  {title}
                </button>
              ) : (
                title
              )}
            </h1>
            <div
              className="truncate text-xs text-zinc-600"
              title={`Domain ${review.domain} · Event Model ${review.model}`}
            >
              {review.domain} · {review.model}
            </div>
          </div>
        </div>
        <div className="order-last col-span-2 flex items-center gap-2 text-xs text-zinc-600 md:order-none md:mr-2">
          Git base <code title={review.base}>{review.base.slice(0, 8)}</code>
          <ArrowRight aria-label="to" className="size-3.5" />
          head <code title={review.head}>{review.head.slice(0, 8)}</code>
        </div>
        <fieldset aria-label="Revision" className="flex rounded-lg bg-muted p-1">
          {(['Baseline', 'Proposed'] as const).map((name) => (
            <button
              key={name}
              type="button"
              aria-pressed={revision === name}
              onClick={() => switchTo(name)}
              className="rounded-md px-3 py-1.5 text-xs font-medium text-zinc-600 hover:text-zinc-900 aria-pressed:bg-card aria-pressed:text-zinc-950 aria-pressed:shadow-sm"
            >
              {name}
            </button>
          ))}
        </fieldset>
      </header>
      <div className="grid min-h-0 flex-1 grid-rows-[55%_45%] md:grid-cols-[minmax(0,1fr)_19rem] md:grid-rows-1">
        <section aria-label="Event Model board" className="relative min-h-0 min-w-0">
          {model.entities.length ? (
            <ReactFlowProvider>
              <Board
                model={model}
                layout={layoutReview}
                reviewChanges={changes}
                selections={selection ? [selection] : []}
                focus={focus}
                onSelect={(key, occId) => setSelection(key ? { type: 'entity', key, occId } : undefined)}
                onSelectEdge={(edge) => setSelection({ type: 'edge', ...edge })}
              />
            </ReactFlowProvider>
          ) : (
            <p className="grid h-full place-items-center p-6 text-center text-zinc-600">
              This Event Model is absent from the domain in this revision.
            </p>
          )}
        </section>
        <aside className="flex min-h-0 flex-col border-t border-border bg-card md:border-t-0 md:border-l">
          <nav
            aria-label="Changes"
            className={cn(
              'max-h-[75%] shrink-0 overflow-y-auto max-md:flex max-md:max-h-20 max-md:overflow-x-auto',
              selection && 'md:max-h-[40%]',
            )}
          >
            <h2 className="sticky top-0 border-b border-border bg-card px-4 py-3 font-semibold max-md:sr-only">
              Changes <span className="font-mono text-xs text-zinc-500">{changes.size}</span>
            </h2>
            {review.changes.map(({ key, status }) => {
              const entity = revisions.Proposed.byKey.get(key) ?? revisions.Baseline.byKey.get(key);
              if (!entity) return null;
              return (
                <button
                  key={key}
                  type="button"
                  onClick={() => inspect(key)}
                  aria-label={`${STATUS[status].label} · ${entity.title}`}
                  aria-current={selected?.key === key}
                  className="flex w-full items-start gap-2 border-b border-border px-4 py-2.5 text-left hover:bg-muted aria-[current=true]:bg-accent max-md:w-60 max-md:shrink-0 max-md:border-r"
                >
                  <ChangeBadge status={status} />
                  <span className="min-w-0">
                    <span className="block text-[13px] font-medium wrap-anywhere max-md:truncate">{entity.title}</span>
                    <span className="block text-xs text-zinc-600">
                      {kindStyle(entity.kind).label} · v{entity.id.version}
                    </span>
                  </span>
                </button>
              );
            })}
            {!changes.size && <p className="p-4 text-zinc-600">No changes in this Event Model.</p>}
          </nav>
          <section
            aria-label="Selection details"
            key={selected?.key ?? (selection?.type === 'edge' ? selection.id : 'none')}
            className="min-h-0 flex-1 overflow-y-auto border-t border-border p-4"
            aria-live="polite"
          >
            {selection ? (
              <>
                <button
                  type="button"
                  aria-label="Clear selection"
                  onClick={() => setSelection(undefined)}
                  className="float-right ml-1 rounded p-1 text-zinc-600 hover:bg-muted"
                >
                  <X className="size-4" />
                </button>
                {selected && (
                  <EntityDetails
                    entity={selected}
                    counterpart={other.byKey.get(selected.key)}
                    status={changes.get(selected.key)}
                    revision={revision}
                    model={model}
                    inspect={inspect}
                  />
                )}
                {selection.type === 'edge' && (
                  <>
                    <h2 className="mb-2 font-semibold">Connection</h2>
                    <EntityLink entity={selection.data.source} inspect={inspect} />
                    <p className="px-2 py-1 text-xs text-zinc-600">{selection.data.relation}</p>
                    <EntityLink entity={selection.data.target} inspect={inspect} />
                    {selection.data.slice && <EntityLink entity={selection.data.slice} inspect={inspect} />}
                  </>
                )}
              </>
            ) : (
              <p className="text-xs leading-relaxed text-zinc-600">
                Select a change, card or connection to inspect it. Drag to pan and scroll to zoom.
              </p>
            )}
          </section>
          <p className="border-t border-border px-4 py-2 text-[11px] text-zinc-600">
            Snapshot · Check the Git revisions against the pull request.
          </p>
        </aside>
      </div>
    </main>
  );
}

function ChangeBadge({ status }: { status: BranchStatus }) {
  const { label, color } = STATUS[status];
  return <span className={cn('rounded px-1.5 py-0.5 text-[11px] font-semibold', color)}>{label}</span>;
}

function EntityLink({ entity, inspect }: { entity: Entity; inspect: (key: string) => void }) {
  const { icon: Icon, bg } = kindStyle(entity.kind);
  return (
    <button
      type="button"
      onClick={() => inspect(entity.key)}
      title={entity.key}
      aria-label={`${entity.title} v${entity.id.version}`}
      className="flex w-full items-center gap-2 rounded p-1.5 text-left text-xs hover:bg-muted"
    >
      <Icon aria-hidden className={cn('size-5 shrink-0 rounded p-1', bg)} />
      <span className="flex-1 wrap-anywhere">{entity.title}</span>
      <span className="text-zinc-500">v{entity.id.version}</span>
      <ChevronRight aria-hidden className="size-3" />
    </button>
  );
}

function EntityDetails({
  entity,
  counterpart,
  status,
  revision,
  model,
  inspect,
}: {
  entity: Entity;
  counterpart?: Entity;
  status?: BranchStatus;
  revision: Revision;
  model: Model;
  inspect: (key: string) => void;
}) {
  const links = relatedEntities(entity, model);
  const fields = entity.fields.map((f) => f.name);
  const otherFields = counterpart?.fields.map((f) => f.name) ?? [];
  const after = new Set(revision === 'Proposed' ? fields : otherFields);
  const before = new Set(revision === 'Proposed' ? otherFields : fields);
  return (
    <>
      <div className="flex items-center gap-2 text-xs text-zinc-600">
        {kindStyle(entity.kind).label}
        {status && <ChangeBadge status={status} />}
      </div>
      <h2 className="mt-2 text-base font-semibold wrap-anywhere">{entity.title}</h2>
      <code className="block text-[11px] wrap-anywhere text-zinc-600">{entity.key}</code>
      {counterpart && counterpart.title !== entity.title && (
        <p className="mt-3 text-xs wrap-anywhere text-zinc-600">
          {revision === 'Proposed' ? 'Baseline' : 'Proposed'} title · {counterpart.title}
        </p>
      )}
      {(fields.length > 0 || otherFields.length > 0) && (
        <>
          <h3 className="mt-4 mb-1 text-xs font-semibold">Fields</h3>
          <ul className="font-mono text-xs wrap-anywhere">
            {[...new Set([...fields, ...otherFields])].map((name) => (
              <li key={name} className="py-0.5">
                {!before.has(name) ? (
                  <ins className="text-emerald-800 no-underline">+ {name}</ins>
                ) : !after.has(name) ? (
                  <del className="text-red-700">− {name}</del>
                ) : (
                  name
                )}
              </li>
            ))}
          </ul>
        </>
      )}
      {links.length > 0 && (
        <>
          <h3 className="mt-4 mb-1 text-xs font-semibold">
            {entity.kind === 'storyboard' ? 'Timeline' : 'Related elements'}
          </h3>
          <ol>
            {links.map((item) => (
              <li key={item.id}>
                <EntityLink entity={item.entity} inspect={inspect} />
              </li>
            ))}
          </ol>
        </>
      )}
      <p className="mt-4 text-xs leading-relaxed text-zinc-500">
        This review shows model structure and field names. Other edits can also mark an element as changed.
      </p>
    </>
  );
}

// Keep pinned versions and repeated moments intact when stepping through a storyboard.
function relatedEntities(entity: Entity, model: Model) {
  const slice = model.slices.find((s) => s.entity.key === entity.key);
  const keys: string[] = [];
  if (slice) {
    for (const ref of sliceMembers(slice)) keys.push(entityKey(ref.kind, ref.id));
  } else if (entity.kind === 'storyboard' || entity.kind === 'eventModel') {
    const refs = entity.kind === 'storyboard' ? entity.raw.slices : entity.raw.members;
    for (const ref of Array.isArray(refs) ? refs : []) {
      const id = asId(ref.id);
      const kind =
        entity.kind === 'eventModel'
          ? wireKind(ref.kind)
          : model.slices.find((s) => s.entity.key === entityKey(s.kind, id))?.kind;
      if (kind) keys.push(entityKey(kind, id));
    }
  } else {
    if (entity.swimlane) keys.push(entityKey('swimlane', entity.swimlane));
    for (const candidate of model.slices) {
      if (sliceMembers(candidate).some((ref) => entityKey(ref.kind, ref.id) === entity.key))
        keys.push(candidate.entity.key);
    }
  }
  return keys.flatMap((key, position) => {
    const target = model.byKey.get(key);
    return target ? [{ id: `${key}:${position}`, entity: target }] : [];
  });
}
