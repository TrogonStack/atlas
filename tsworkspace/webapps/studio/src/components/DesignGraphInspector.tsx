import { Exact, InspectorSelect, Query, useCatalogSubject } from '@/components/DecisionDocumentInspector';
import {
  getDesignGraphDetail,
  listIncomingDesignGraphSubflows,
  listSubjectDesignGraphs,
  traverseDesignGraphTopology,
} from '@/lib/api';
import { readAsOfFromUrl, readBranchFromUrl } from '@/lib/branch';
import type { Entity } from '@/lib/model';
import { activeSnapshot } from '@/lib/snapshot';

export function DesignGraphInspector({ entity, asOf: historicalAsOf }: { entity: Entity; asOf?: string }) {
  const asOf = historicalAsOf ?? readAsOfFromUrl();
  const branch = asOf ? undefined : readBranchFromUrl();
  const { target: subject, field } = useCatalogSubject(entity, true);
  if (entity.kind !== 'designGraph') return null;
  const snapshot = activeSnapshot();
  const graph = { id: entity.id };
  const contextKey = JSON.stringify({ key: entity.key, raw: entity.raw, uid: entity.uid, branch, asOf, subject });
  return (
    <section className="flex flex-col gap-3">
      <h3 className="font-semibold">Design topology inspection</h3>
      {!snapshot && (
        <p>
          Declared steps, transitions and targets are authored topology, not execution evidence. Target resolution
          states come from the backend and hidden targets are indistinguishable from missing ones.
        </p>
      )}
      <section className="flex flex-col gap-2">
        <h4 className="font-semibold">Loaded authored topology</h4>
        <Exact value={{ id: entity.id, uid: entity.uid, ...entity.raw }} />
      </section>
      {subject && (!snapshot || field.items.length > 1) && (
        <>
          <InspectorSelect label="Exact catalog subject" {...field} />
          <Exact value={subject} />
        </>
      )}
      {snapshot ? null : asOf ? (
        <p>
          Retained historical declarations only. Historical topology hydration is unavailable; current resolution is not
          historical evidence.
        </p>
      ) : (
        <div key={contextKey} className="flex flex-col gap-3">
          <Query title="Design graph detail" load={(signal) => getDesignGraphDetail(graph, { branch, signal })} />
          <Query
            title="Topology traversal"
            load={(signal) => traverseDesignGraphTopology(graph, { followSubflows: true }, { branch, signal })}
          />
          <Query
            title="Incoming subflow references"
            load={(signal) => listIncomingDesignGraphSubflows(graph, { branch, signal })}
          />
          {subject && (
            <Query
              title="Design graphs for exact subject"
              load={(signal) => listSubjectDesignGraphs(subject, { branch, signal })}
            />
          )}
        </div>
      )}
    </section>
  );
}
