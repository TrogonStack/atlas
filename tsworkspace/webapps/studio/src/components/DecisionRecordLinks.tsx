import { ExternalLink } from 'lucide-react';
import { useEffect, useState } from 'react';
import { captionClass } from '@/components/DecisionLogParts';
import { api } from '@/lib/api';
import { boardHref, buildHomeIndex, type BoardKind } from '@/lib/board-links';
import { formatId, type WireId } from '@/lib/decision-log';
import { buildModel, type Entity } from '@/lib/model';

type Homes = { phase: 'loading' } | { phase: 'failed' } | { phase: 'ready'; index: Map<string, Entity[]> };

function useBoardHomes(branch: string | undefined): Homes {
  const [homes, setHomes] = useState<Homes>({ phase: 'loading' });
  useEffect(() => {
    const controller = new AbortController();
    setHomes({ phase: 'loading' });
    api
      .overview({ signal: controller.signal, branch })
      .then((res) => {
        if (controller.signal.aborted) return;
        const models = buildModel(res.entities ?? []).entities.filter((e) => e.kind === 'eventModel');
        setHomes({ phase: 'ready', index: buildHomeIndex(models) });
      })
      .catch(() => {
        if (!controller.signal.aborted) setHomes({ phase: 'failed' });
      });
    return () => controller.abort();
  }, [branch]);
  return homes;
}

function BoardLink({
  label,
  kind,
  id,
  homes,
  branch,
}: {
  label: string;
  kind: BoardKind;
  id: WireId | undefined;
  homes: Homes;
  branch: string | undefined;
}) {
  const reference = formatId(id);
  const target = id?.namespace && id.slug ? { kind, namespace: id.namespace, slug: id.slug } : undefined;
  const href = target && homes.phase === 'ready' ? boardHref(homes.index, target, branch) : undefined;
  const reason =
    homes.phase === 'loading'
      ? 'looking for a board'
      : homes.phase === 'failed'
        ? 'boards could not be read'
        : 'not on any visible event model board';
  return (
    <li className="flex flex-wrap items-center gap-2 text-sm">
      {href ? (
        <a
          href={href}
          className="inline-flex items-center gap-1.5 font-medium text-primary underline-offset-2 hover:underline"
        >
          {label}
          <ExternalLink className="size-3.5" aria-hidden="true" />
        </a>
      ) : (
        <span className="font-medium">{label}</span>
      )}
      <span className="font-mono text-xs text-muted-foreground">{reference}</span>
      {href ? null : <span className="text-xs text-muted-foreground">({reason})</span>}
    </li>
  );
}

export function DecisionRecordLinks({
  decision,
  sourceDocument,
  documents,
  branch,
}: {
  decision: WireId | undefined;
  sourceDocument: WireId | undefined;
  documents: WireId[];
  branch: string | undefined;
}) {
  const homes = useBoardHomes(branch);
  return (
    <section
      aria-labelledby="board-links"
      className="flex flex-col gap-3 rounded-lg border border-border bg-card p-5 shadow-sm"
    >
      <h2 id="board-links" className="text-base font-semibold">
        On the board
      </h2>
      <p className="text-xs text-muted-foreground">
        These links open the board with the Inspector on the entity. They only read.
      </p>
      <ul aria-label="Board links" className="flex flex-col gap-2">
        <BoardLink label="Decision" kind="decision" id={decision} homes={homes} branch={branch} />
        {sourceDocument ? (
          <BoardLink label="Source Document" kind="document" id={sourceDocument} homes={homes} branch={branch} />
        ) : null}
      </ul>
      {documents.length > 0 ? (
        <div className="flex flex-col gap-2">
          <h3 className={captionClass}>Supporting Documents</h3>
          <ul aria-label="Supporting Documents" className="flex flex-col gap-2">
            {documents.map((id, index) => (
              // The same Document may be listed twice, so the position keeps repeats distinct.
              // oxlint-disable-next-line react/no-array-index-key
              <BoardLink
                key={`${formatId(id)}-${index}`}
                label="Document"
                kind="document"
                id={id}
                homes={homes}
                branch={branch}
              />
            ))}
          </ul>
        </div>
      ) : null}
    </section>
  );
}
