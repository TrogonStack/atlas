// One decision record: the structured Decision beside the retained source it
// was mapped from, with the records it replaces or amends.
//
// Two things are easy to get wrong here, so the page is explicit about both.
// The source status label is the source's own wording and never the Decision's
// status. And the retained text is plain text by default: it is untrusted
// content from a repository, so links, HTML and script tags in it are text.
// Rendered Markdown is an explicit choice and uses the same safe renderer.
// Structured Decision text is Markdown: raw HTML is omitted and unsafe link
// schemes are rejected by the renderer.
import { ChevronRight, Circle, CircleCheck } from 'lucide-react';
import { parseAsStringLiteral, useQueryState } from 'nuqs';
import { type ReactNode, useMemo } from 'react';
import { DecisionMarkdown } from '@/components/DecisionMarkdown';
import { DecisionRecordLinks } from '@/components/DecisionRecordLinks';
import {
  Breadcrumb,
  CompletenessNotice,
  ConsequenceKindBadge,
  captionClass,
  FailureNotice,
  ScopeFooter,
  SourceStateBadge,
  StatusBadge,
  VerdictBadge,
} from '@/components/DecisionLogParts';
import { StudioLink, StudioPage } from '@/components/StudioPage';
import { PageLoading } from '@/components/ui/loading-state';
import { tableClass } from '@/components/ui/table';
import { getDecisionRecord } from '@/lib/api';
import { withBranchQuery } from '@/lib/branch';
import {
  DECISIONS_PATH,
  type DecisionBody,
  groupNeighbors,
  groupParticipants,
  logHref,
  type NeighborView,
  type ParticipantGroup,
  projectDecisionBody,
  projectRecordRow,
  projectSourceText,
  recordHref,
  sourceStateExplanation,
} from '@/lib/decision-log';
import { useDecisionLogRead } from '@/lib/useDecisionLogRead';
import { cn } from '@/lib/utils';

const SOURCE_STATE_FRAME: Record<string, string> = {
  SOURCE_STATE_CURRENT: 'border-emerald-300 bg-emerald-50',
  SOURCE_STATE_STALE: 'border-amber-300 bg-amber-50',
  SOURCE_STATE_UNAVAILABLE: 'border-red-300 bg-red-50',
};

const cardClass = 'rounded-lg border border-border bg-card p-5 shadow-sm';

function Muted({ children }: { children: ReactNode }) {
  return <span className="text-muted-foreground">{children}</span>;
}

function Section({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <dt className={captionClass}>{label}</dt>
      <dd className="break-words text-sm">{children}</dd>
    </div>
  );
}

function Prose({ children }: { children: string | undefined }) {
  return children ? <DecisionMarkdown>{children}</DecisionMarkdown> : <Muted>not stated</Muted>;
}

function DecisionFields({ body }: { body: DecisionBody }) {
  return (
    <dl className="flex flex-col gap-5">
      <Section label="Context">
        <Prose>{body.context}</Prose>
      </Section>
      <Section label="Rationale">
        <Prose>{body.rationale}</Prose>
      </Section>
      <Section label="Options">
        {body.options.length === 0 ? (
          <Muted>none recorded</Muted>
        ) : (
          <ul className="flex flex-col gap-2">
            {body.options.map((option, index) => (
              // Option ids are unique in a Decision, but a malformed one may lack an id.
              // oxlint-disable-next-line react/no-array-index-key
              <li
                key={option.id ?? `option-${index}`}
                className={cn(
                  'flex items-start gap-3 rounded-md border px-3 py-2.5',
                  option.selected ? 'border-emerald-300 bg-emerald-50/60' : 'border-border',
                )}
              >
                {option.selected ? (
                  <CircleCheck className="mt-0.5 size-4 shrink-0 text-emerald-600" aria-hidden="true" />
                ) : (
                  <Circle className="mt-0.5 size-4 shrink-0 text-muted-foreground/40" aria-hidden="true" />
                )}
                <div className="flex min-w-0 flex-col gap-0.5">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-medium">{option.title ?? option.id ?? 'unnamed option'}</span>
                    {option.selected ? (
                      <>
                        <span
                          aria-hidden="true"
                          className="rounded-full border border-emerald-300 bg-emerald-100 px-2 py-0.5 text-xs font-medium text-emerald-800"
                        >
                          Selected
                        </span>
                        <span className="sr-only">(selected)</span>
                      </>
                    ) : null}
                  </div>
                  {option.description ? (
                    <DecisionMarkdown className="text-muted-foreground">{option.description}</DecisionMarkdown>
                  ) : null}
                </div>
              </li>
            ))}
          </ul>
        )}
      </Section>
      {body.selectedOption !== undefined && !body.options.some((option) => option.selected) ? (
        <Section label="Selected option">{body.selectedOption} (not among the listed options)</Section>
      ) : null}
      <Section label="Consequences">
        {body.consequences.length === 0 ? (
          <Muted>none recorded</Muted>
        ) : (
          <ul className="flex flex-col gap-2">
            {body.consequences.map((consequence, index) => (
              // Consequences have no id: the order the server returned them is their identity.
              // oxlint-disable-next-line react/no-array-index-key
              <li key={index} className="flex items-start gap-3 rounded-md border border-border px-3 py-2.5">
                <ConsequenceKindBadge kind={consequence.kind} />
                <div className="min-w-0">
                  {consequence.text ? <DecisionMarkdown>{consequence.text}</DecisionMarkdown> : <Muted>no text</Muted>}
                </div>
              </li>
            ))}
          </ul>
        )}
      </Section>
      <Section label="Decision makers">
        {body.decisionMakers.length === 0 ? (
          <Muted>none recorded</Muted>
        ) : (
          <ul className="flex flex-wrap gap-2">
            {body.decisionMakers.map((maker, index) => (
              <li
                // The same maker may be listed twice, so the position keeps repeats distinct.
                // oxlint-disable-next-line react/no-array-index-key
                key={`${maker}-${index}`}
                className="rounded-full border border-border bg-muted/50 px-2.5 py-1 text-xs"
              >
                {maker}
              </li>
            ))}
          </ul>
        )}
      </Section>
    </dl>
  );
}

function People({ groups }: { groups: ParticipantGroup[] }) {
  return (
    <section aria-labelledby="record-people" className="flex flex-col gap-3 border-t border-border pt-4">
      <p id="record-people" className="text-sm font-semibold">
        People
      </p>
      {groups.length === 0 ? (
        <p className="text-sm text-muted-foreground">No authors, reviewers or other participants recorded.</p>
      ) : (
        <>
          <p className="text-xs text-muted-foreground">
            A reviewer verdict is descriptive. It never sets or implies the native status.
          </p>
          {groups.map((group) => (
            <div key={group.role.value ?? 'unspecified'} className="flex flex-col gap-2">
              <p className={captionClass}>{group.role.label}</p>
              <ul aria-label={group.role.label} className="flex flex-col gap-1.5">
                {group.items.map((item, index) => (
                  <li
                    // Unrecognized participants share no token, so the position keeps them distinct.
                    // oxlint-disable-next-line react/no-array-index-key
                    key={`${item.assignee?.token ?? 'unknown'}-${index}`}
                    className="flex flex-wrap items-center gap-2 text-sm"
                  >
                    <span className="rounded-full border border-border bg-muted/50 px-2.5 py-1 text-xs">
                      {item.assignee
                        ? `${item.assignee.kind === 'person' ? 'Person' : 'Team'} ${item.assignee.id}`
                        : 'Unrecognized participant'}
                    </span>
                    {item.verdict ? <VerdictBadge verdict={item.verdict} /> : null}
                    {item.verdictOn ? <span className="text-xs text-muted-foreground">on {item.verdictOn}</span> : null}
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </>
      )}
    </section>
  );
}

function Neighbor({ item, branch }: { item: NeighborView; branch: string | undefined }) {
  const href = item.record ? recordHref(item.record.namespace, item.record.log, item.record.recordId) : undefined;
  const label = item.title ?? item.decision;
  return (
    <li
      className={cn(
        'relative flex items-center gap-3 rounded-md border border-border px-3 py-2.5',
        href && 'hover:bg-accent/40',
      )}
    >
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        {href && item.record ? (
          // The link stretches over the whole row, so the row is one target and there is no nested anchor.
          <StudioLink
            href={withBranchQuery(href, branch)}
            className="flex flex-wrap items-center gap-2 text-sm font-medium after:absolute after:inset-0"
          >
            <span className={tableClass.chip}>{item.record.recordId}</span> <span>{label}</span>
          </StudioLink>
        ) : (
          <span className="text-sm font-medium">{label}</span>
        )}
        <span className="text-xs text-muted-foreground">
          <span className="font-mono">{item.decision}</span>
          {item.state === 'resolved' && !item.record
            ? ' · a Decision without a record profile, so it has no record page'
            : ''}
          {item.state === 'unavailable' ? ' · unavailable: missing or not visible to you' : ''}
          {item.state === 'unresolved' ? ' · unresolved: the server could not look this up' : ''}
          {item.state === 'unknown' ? ` · ${item.stateLabel.label}` : ''}
        </span>
      </div>
      {item.status ? <StatusBadge presentation={item.status} className="shrink-0" /> : null}
      {href ? <ChevronRight className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /> : null}
    </li>
  );
}

const SOURCE_VIEWS = ['raw', 'rendered'] as const;
const SOURCE_VIEW_LABELS: Record<(typeof SOURCE_VIEWS)[number], string> = { raw: 'Raw', rendered: 'Rendered' };
const sourceViewParser = parseAsStringLiteral(SOURCE_VIEWS).withDefault('raw');

function SourceViewToggle({
  view,
  onChange,
}: {
  view: (typeof SOURCE_VIEWS)[number];
  onChange: (view: (typeof SOURCE_VIEWS)[number]) => void;
}) {
  return (
    <fieldset aria-label="Retained source view" className="m-0 inline-flex w-fit rounded-md border border-border p-0.5">
      {SOURCE_VIEWS.map((option) => (
        <button
          key={option}
          type="button"
          aria-pressed={view === option}
          onClick={() => onChange(option)}
          className={cn(
            'rounded px-3 py-1 text-xs font-medium',
            view === option ? 'bg-primary text-primary-foreground' : 'text-muted-foreground hover:bg-accent',
          )}
        >
          {SOURCE_VIEW_LABELS[option]}
        </button>
      ))}
    </fieldset>
  );
}

export function DecisionRecordPage({ namespace, log, recordId }: { namespace: string; log: string; recordId: string }) {
  const [sourceView, setSourceView] = useQueryState('source', sourceViewParser);
  const [state, reload, branch] = useDecisionLogRead(
    (opts) => getDecisionRecord({ namespace, log: { value: log }, recordId: { value: recordId } }, opts),
    `${namespace}\u0000${log}\u0000${recordId}`,
  );
  const logLink = logHref(namespace, log);
  const data = state.phase === 'ready' ? state.data : undefined;
  const row = useMemo(() => (data ? projectRecordRow(data.record) : undefined), [data]);
  const body = useMemo(() => (data ? projectDecisionBody(data.decision) : undefined), [data]);
  const source = useMemo(() => (data ? projectSourceText(data) : undefined), [data]);
  const groups = useMemo(() => (data ? groupNeighbors(data.neighbors) : []), [data]);
  const people = useMemo(() => groupParticipants(data?.record?.profile), [data]);
  const title = row?.title ?? body?.title;
  const decidedOn = row?.decidedOn ?? body?.decidedOn;

  return (
    <StudioPage
      section="decisions"
      breadcrumb={
        <Breadcrumb
          crumbs={[
            { label: <span className="font-mono">{namespace}</span> },
            { label: log, href: withBranchQuery(logLink ?? DECISIONS_PATH, branch) },
            { label: <span className="font-mono">{recordId}</span> },
          ]}
        />
      }
      title={
        <>
          <span className={cn(tableClass.chip, 'text-sm')}>{recordId}</span>
          {title ? <span>{title}</span> : null}
        </>
      }
      description={
        row ? (
          <ul
            aria-label="Record summary"
            className="flex flex-wrap items-center gap-x-4 gap-y-2 pt-1 text-sm text-muted-foreground"
          >
            <li>
              <StatusBadge presentation={body?.status ?? row.status} />
            </li>
            <li>{decidedOn ? `Decided ${decidedOn}` : 'Not decided'}</li>
            <li>{body?.authoredOn ? `Authored ${body.authoredOn}` : 'Authored date not stated'}</li>
            <li>
              <SourceStateBadge state={row.sourceState} />
            </li>
          </ul>
        ) : undefined
      }
      onRefresh={reload}
      footer={data ? <ScopeFooter scope={data.scope} /> : undefined}
    >
      {state.phase === 'loading' ? <PageLoading>Loading decision record…</PageLoading> : null}
      {state.phase === 'failed' ? <FailureNotice failure={state.failure} onRetry={reload} /> : null}

      {data && row && source ? (
        <>
          <CompletenessNotice incomplete={data.incomplete} failures={data.failures} />

          <div className="grid items-start gap-6 lg:grid-cols-2">
            <section aria-labelledby="structured-decision" className={cn(cardClass, 'flex flex-col gap-5')}>
              <h2 id="structured-decision" aria-label="Structured Decision" className="text-base font-semibold">
                Decision
              </h2>
              {body ? (
                <>
                  <DecisionFields body={body} />
                  <People groups={people} />
                </>
              ) : (
                <output className="block text-sm text-muted-foreground">
                  The server did not return the Decision for this record.
                </output>
              )}
            </section>

            <section aria-labelledby="retained-source" className={cn(cardClass, 'flex min-w-0 flex-col gap-4')}>
              <h2 id="retained-source" className="text-base font-semibold">
                Retained source
              </h2>
              <section
                aria-labelledby="source-state"
                className={cn(
                  'flex flex-col gap-2 rounded-md border p-3',
                  (row.sourceState.value && SOURCE_STATE_FRAME[row.sourceState.value]) || 'border-border bg-muted/40',
                )}
              >
                <p id="source-state" className="flex items-center gap-2 text-sm font-semibold">
                  Source state <SourceStateBadge state={row.sourceState} />
                </p>
                <p className="text-sm">{sourceStateExplanation(row.sourceState)}</p>
                <p className="text-xs text-muted-foreground">
                  Source status label, descriptive only:{' '}
                  <span className="font-medium text-foreground">{row.sourceStatusLabel ?? 'none'}</span>. It is the
                  source's own wording and never sets or overrides the native status.
                </p>
              </section>
              {source.kind === 'text' ? (
                <>
                  <SourceViewToggle view={sourceView} onChange={setSourceView} />
                  {sourceView === 'rendered' ? (
                    <>
                      <p className="text-xs text-muted-foreground">
                        Rendered as Markdown. Raw HTML is omitted, links with an unsafe scheme get no link, and images
                        show as their alt text.
                      </p>
                      <section
                        // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex
                        tabIndex={0}
                        aria-label="Rendered retained source"
                        className="max-h-[70vh] overflow-auto rounded-md border border-border bg-muted/40 p-3"
                      >
                        <DecisionMarkdown>{source.text}</DecisionMarkdown>
                      </section>
                    </>
                  ) : (
                    <>
                      <p className="text-xs text-muted-foreground">
                        Shown as plain text. Markdown is not rendered, and links and markup in it are not activated.
                      </p>
                      {/* A scrollable region must be reachable by keyboard, or long source text cannot be read without a pointer. */}
                      <pre
                        // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex
                        tabIndex={0}
                        aria-label="Retained source text"
                        className="max-h-[70vh] overflow-auto whitespace-pre-wrap break-words rounded-md border border-border bg-muted/40 p-3 font-mono text-xs leading-relaxed"
                      >
                        {source.text}
                      </pre>
                    </>
                  )}
                </>
              ) : source.kind === 'not-text' ? (
                <output className="block text-sm text-muted-foreground">{source.reason}</output>
              ) : (
                <output className="block text-sm text-muted-foreground">
                  No source text is available for this record. See the source state above for why.
                </output>
              )}
            </section>
          </div>

          <DecisionRecordLinks
            decision={data.record?.decision?.id}
            sourceDocument={data.record?.profile?.source?.document?.id}
            documents={body?.documents ?? []}
            branch={branch}
          />

          <section aria-labelledby="related-records" className={cn(cardClass, 'flex flex-col gap-4')}>
            <h2 id="related-records" className="text-base font-semibold">
              Related records
            </h2>
            {groups.length === 0 ? (
              <p className="text-sm text-muted-foreground">
                {data.incomplete
                  ? 'No related records were returned, but the check was incomplete, so some may exist.'
                  : 'This record does not replace, amend, or get replaced or amended by another Decision in the checked scope.'}
              </p>
            ) : (
              groups.map((group) => (
                <div key={group.relation.value ?? 'unspecified'} className="flex flex-col gap-2">
                  <h3 className={captionClass}>{group.relation.label}</h3>
                  <ul aria-label={group.relation.label} className="flex flex-col gap-2">
                    {group.items.map((item, index) => (
                      // The same Decision may appear twice in one relation, so the position keeps repeats distinct.
                      // oxlint-disable-next-line react/no-array-index-key
                      <Neighbor key={`${item.decision}-${index}`} item={item} branch={branch} />
                    ))}
                  </ul>
                </div>
              ))
            )}
          </section>
        </>
      ) : null}
    </StudioPage>
  );
}
