import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { Select } from '@/components/ui/select';
import {
  getDecisionDetail,
  listDecisionAmendments,
  getDocumentDetail,
  listIncomingDecisionDeclarations,
  listIncomingDocumentDeclarations,
  listSubjectDecisions,
  listSubjectDocuments,
} from '@/lib/api';
import { readAsOfFromUrl, readBranchFromUrl } from '@/lib/branch';
import type { CatalogInspection, CatalogSubject, DocumentSelection } from '@/lib/decision-document';
import { downloadBytes } from '@/lib/download';
import type { Entity } from '@/lib/model';
import { projectRetainedContent } from '@/lib/retained-content';
import { responsibilitySubjects } from '@/lib/responsibility';
import { activeSnapshot } from '@/lib/snapshot';

function record(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
}
export function Exact({ value }: { value: unknown }) {
  return (
    <pre className="whitespace-pre-wrap break-words text-xs">{JSON.stringify(value, null, 2) ?? 'Undeclared'}</pre>
  );
}
export function Query({ title, load }: { title: string; load: (signal: AbortSignal) => Promise<CatalogInspection> }) {
  // The keyed context owns this query's lifetime, including its initial loader.
  const [loadContext] = useState(() => load);
  const [result, setResult] = useState<{ data?: CatalogInspection; error?: string }>();
  useEffect(() => {
    const controller = new AbortController();
    loadContext(controller.signal).then(
      (data) => {
        if (!controller.signal.aborted) setResult({ data });
      },
      (error: unknown) => {
        if (!controller.signal.aborted) setResult({ error: error instanceof Error ? error.message : String(error) });
      },
    );
    return () => controller.abort();
  }, [loadContext]);
  return (
    <section className="flex flex-col gap-2">
      <h4 className="font-semibold">{title}</h4>
      {!result && <p>Checking backend context…</p>}
      {result?.error && <p role="alert">Catalog inspection unavailable: {result.error}. Resolution remains unknown.</p>}
      {result?.data && (
        <>
          <Exact value={result.data.scope} />
          {result.data.scope?.pageReceipt && (
            <p>
              Checked owners cover this page and the selected query context. The revision identifies the full checked
              scan.
            </p>
          )}
          {!result.data.scope && <p>Checked scope unavailable; complete absence remains unproven.</p>}
          {result.data.incomplete && <p>Incomplete inspection; missing records do not prove absence.</p>}
          {!!result.data.failures?.length && (
            <>
              <p>Backend resolution failures</p>
              <Exact value={result.data.failures} />
            </>
          )}
          <Exact value={result.data} />
          {Array.isArray(result.data.declarations) && result.data.declarations.length === 0 && (
            <p>No declarations returned. Interpret this only within the reported checked scope and completeness.</p>
          )}
        </>
      )}
    </section>
  );
}
function Amendments({ entity, branch, incoming }: { entity: Entity; branch?: string; incoming: boolean }) {
  const [decision] = useState(() => ({ id: entity.id }));
  const [pageToken, setPageToken] = useState('');
  const [result, setResult] = useState<CatalogInspection>();
  const [error, setError] = useState<string>();
  useEffect(() => {
    const controller = new AbortController();
    setResult(undefined);
    setError(undefined);
    listDecisionAmendments(
      decision,
      incoming ? 'DECISION_AMENDMENT_DIRECTION_INCOMING' : 'DECISION_AMENDMENT_DIRECTION_OUTGOING',
      pageToken,
      { branch, signal: controller.signal },
    ).then(
      (data) => {
        if (!controller.signal.aborted) setResult(data);
      },
      (error: unknown) => {
        if (!controller.signal.aborted) setError(error instanceof Error ? error.message : String(error));
      },
    );
    return () => controller.abort();
  }, [decision, branch, incoming, pageToken]);
  return (
    <section className="flex flex-col gap-2">
      <h4 className="font-semibold">{incoming ? 'Incoming amendments' : 'Authored amendments'}</h4>
      {error && <p role="alert">Amendments unavailable: {error}. Resolution remains unknown.</p>}
      {!result && !error && <p>Checking amendments…</p>}
      {result && (
        <>
          <Exact value={result} />
          <p>Results describe this bounded checked scope. Missing records do not prove whole-store absence.</p>
          {result.nextPageToken && (
            <button type="button" onClick={() => setPageToken(result.nextPageToken ?? '')}>
              Next amendments page
            </button>
          )}
        </>
      )}
    </section>
  );
}
function Authored({ entity }: { entity: Entity }) {
  const retained = record(entity.raw.retained);
  const rawContent = entity.raw.retainedContent;
  const rawFilename = entity.raw.filename;
  const link = record(entity.raw.link).value;
  // Derived from the current owner and declaration, so nothing survives an incarnation or content change.
  const content = useMemo(() => projectRetainedContent(rawContent, rawFilename), [rawContent, rawFilename]);
  const pending = useRef(new Set<() => void>());
  useEffect(() => {
    const revokers = pending.current;
    return () => {
      for (const revoke of revokers) revoke();
      revokers.clear();
    };
  }, [entity.kind, entity.id.namespace, entity.id.slug, entity.id.version, entity.uid, rawContent, rawFilename]);
  const authored = {
    id: entity.id,
    uid: entity.uid,
    ...entity.raw,
    ...(content?.ok && {
      retainedContent: { ...record(rawContent), content: `[${content.bytes.length} retained bytes]` },
    }),
  };
  const save = () => {
    if (!content?.ok) return;
    const revoke = downloadBytes(content.downloadName, content.bytes);
    pending.current.add(revoke);
    setTimeout(() => pending.current.delete(revoke), 0);
  };
  return (
    <section className="flex flex-col gap-2">
      <h4 className="font-semibold">Loaded authored declarations</h4>
      <Exact value={authored} />
      {typeof retained.content === 'string' && (
        <>
          <p>
            Retained text, displayed inertly. Markdown links and markup are not activated. Declared anchors do not
            verify rendered headings.
          </p>
          <pre className="whitespace-pre-wrap break-words">{retained.content}</pre>
        </>
      )}
      {content && !content.ok && (
        <p role="alert">Retained content cannot be presented: {content.error}. No bytes are offered for download.</p>
      )}
      {content?.ok && (
        <>
          <p>
            Retained content, {content.bytes.length} retained bytes of {content.mediaType}, digest sha256:
            {content.digest}.{' '}
            {content.text !== undefined
              ? 'Recognized text is displayed inertly as strict UTF-8; HTML, SVG and other markup are never rendered or executed.'
              : 'Download only: this media is not recognized text or is not valid UTF-8. HTML, SVG and other media are never rendered or executed.'}
          </p>
          {content.text !== undefined && <pre className="whitespace-pre-wrap break-words">{content.text}</pre>}
          {content.filenameRejected && (
            <p>Declared filename is not a valid logical filename; downloading as {content.downloadName}.</p>
          )}
          <button type="button" onClick={save}>
            Download exact bytes ({content.downloadName})
          </button>
        </>
      )}
      {typeof link === 'string' && (
        <>
          <p>External link: unverified content and reachability.</p>
          <pre className="whitespace-pre-wrap break-words">{link}</pre>
        </>
      )}
    </section>
  );
}
function selections(entity: Entity): DocumentSelection[] {
  const document = { id: entity.id };
  const values: DocumentSelection[] = [{ document }];
  const digest = record(record(entity.raw.retained).digest).sha256;
  if (entity.uid && Array.isArray(entity.raw.anchors))
    for (const raw of entity.raw.anchors) {
      const anchorId = record(record(raw).anchorId).value;
      if (typeof anchorId !== 'string' || !anchorId) continue;
      const anchor = { document, ownerUid: entity.uid, anchorId: { value: anchorId } };
      values.push({ anchor });
      if (typeof digest === 'string') values.push({ anchor: { ...anchor, expectedDigest: { sha256: digest } } });
    }
  return values;
}
export function InspectorSelect({
  label,
  ...props
}: {
  label: string;
  items: { value: string; label: string }[];
  value: string;
  onValueChange: (value: string) => void;
}) {
  const id = useId();
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <label htmlFor={id}>{label}</label>
      <Select id={id} variant="field" aria-label={label} {...props} />
    </div>
  );
}

function useExactChoice<T>(choices: { label: string; target: T }[]) {
  const [selected, setSelected] = useState<string>();
  const occurrences = new Map<string, number>();
  const items = choices.map(({ label, target }) => {
    const key = JSON.stringify(target);
    const occurrence = occurrences.get(key) ?? 0;
    occurrences.set(key, occurrence + 1);
    return { value: `${occurrence}:${key}`, label, target };
  });
  const current = items.find((item) => item.value === selected) ?? items[0];
  return {
    target: current?.target,
    field: { items, value: current?.value ?? '', onValueChange: setSelected },
  };
}

export function useCatalogSubject(entity: Entity, authored: boolean) {
  const subjects = authored
    ? Array.isArray(entity.raw.subjects)
      ? entity.raw.subjects.flatMap((value) => {
          const subject = record(value).subject as CatalogSubject | undefined;
          return subject ? [{ label: 'Authored exact subject', subject }] : [];
        })
      : []
    : responsibilitySubjects(entity);
  return useExactChoice(
    subjects.map(({ label, subject }, index) => ({ label: `${label} ${index + 1}`, target: subject })),
  );
}

function documentLabel(item: DocumentSelection) {
  if ('document' in item) return 'Whole document';
  const { anchorId, expectedDigest } = item.anchor;
  return `${expectedDigest ? 'Pinned' : 'Unpinned'} anchor · ${anchorId.value}`;
}

export function DecisionDocumentInspector({ entity, asOf: historicalAsOf }: { entity: Entity; asOf?: string }) {
  const snapshot = activeSnapshot();
  const asOf = historicalAsOf ?? readAsOfFromUrl();
  const branch = asOf ? undefined : readBranchFromUrl();
  const catalog = entity.kind === 'decision' || entity.kind === 'document';
  const { target: subject, field: subjectField } = useCatalogSubject(entity, catalog);
  const { target: document, field: documentField } = useExactChoice(
    selections(entity).map((target) => ({ label: documentLabel(target), target })),
  );
  const contextKey = JSON.stringify({
    key: entity.key,
    raw: entity.raw,
    uid: entity.uid,
    branch,
    asOf,
    subject,
    document,
  });
  return (
    <section className="flex flex-col gap-3">
      <h3 className="font-semibold">Decision and Document inspection</h3>
      {!snapshot && (
        <p>
          Catalog decisions record assertions, not approval authority or implementation evidence. Document selections
          preserve exact identity and byte pins.
        </p>
      )}
      {catalog && <Authored entity={entity} />}
      {subject && (!snapshot || subjectField.items.length > 1) && (
        <>
          <InspectorSelect label="Exact catalog subject" {...subjectField} />
          <Exact value={subject} />
        </>
      )}
      {entity.kind === 'document' && (!snapshot || documentField.items.length > 1) && (
        <>
          <InspectorSelect label="Exact document selection" {...documentField} />
          {'anchor' in document && <Exact value={document} />}
        </>
      )}
      {snapshot ? null : asOf ? (
        <p>
          Retained historical declarations only. Historical catalog hydration is unavailable; current resolution is not
          historical evidence.
        </p>
      ) : (
        <div key={contextKey} className="flex flex-col gap-3">
          {entity.kind === 'decision' && (
            <>
              <Amendments entity={entity} branch={branch} incoming={false} />
              <Amendments entity={entity} branch={branch} incoming />
              <Query
                title="Decision detail"
                load={(signal) => getDecisionDetail({ id: entity.id }, false, { branch, signal })}
              />
              <Query
                title="Incoming decision declarations"
                load={(signal) => listIncomingDecisionDeclarations({ id: entity.id }, { branch, signal })}
              />
            </>
          )}
          {entity.kind === 'document' && (
            <>
              <Query title="Document detail" load={(signal) => getDocumentDetail(document, { branch, signal })} />
              <Query
                title="Incoming document declarations"
                load={(signal) => listIncomingDocumentDeclarations(document, { branch, signal })}
              />
            </>
          )}
          {subject && (
            <>
              <Query
                title="Decisions for exact subject"
                load={(signal) => listSubjectDecisions(subject, undefined, { branch, signal })}
              />
              <Query
                title="Documents for exact subject"
                load={(signal) => listSubjectDocuments(subject, { branch, signal })}
              />
            </>
          )}
        </div>
      )}
    </section>
  );
}
