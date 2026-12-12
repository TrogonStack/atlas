import { withBranchQuery } from '@/lib/branch';
import { asId, type Entity, wireKind } from '@/lib/model';
import { isSafeNamespace } from '../../shared/safe-namespace.mjs';

export type BoardKind = 'decision' | 'document';

export interface BoardTarget {
  kind: BoardKind;
  namespace: string;
  slug: string;
}

const homeKey = (kind: string, namespace: string, slug: string) => `${kind}:${namespace}/${slug}`;

/** Event models that list each entity as a member, keyed by kind, namespace and slug. */
export function buildHomeIndex(eventModels: Entity[]): Map<string, Entity[]> {
  const homes = new Map<string, Entity[]>();
  for (const em of eventModels) {
    const members = Array.isArray(em.raw.members) ? em.raw.members : [];
    for (const member of members) {
      const rec = member as Record<string, unknown>;
      const kind = wireKind(rec.kind);
      const id = asId(rec.id);
      if (!kind || !id.namespace || !id.slug) continue;
      const key = homeKey(kind, id.namespace, id.slug);
      homes.set(key, [...(homes.get(key) ?? []), em]);
    }
  }
  return homes;
}

/**
 * The board URL that opens the Inspector on a Decision or Document. The
 * entity is focused on the first event model that lists it; undefined when no
 * event model does, so a page never links to a board that cannot show it.
 */
export function boardHref(
  homes: Map<string, Entity[]>,
  target: BoardTarget,
  branch: string | undefined,
): string | undefined {
  const home = homes.get(homeKey(target.kind, target.namespace, target.slug))?.[0];
  if (!home || !isSafeNamespace(home.id.namespace) || !isSafeNamespace(home.id.slug)) return undefined;
  const focus = `${target.kind}:${target.namespace}/${target.slug}`;
  return withBranchQuery(
    `/em/${encodeURIComponent(home.id.namespace)}/${encodeURIComponent(home.id.slug)}?focus=${encodeURIComponent(focus)}`,
    branch,
  );
}
