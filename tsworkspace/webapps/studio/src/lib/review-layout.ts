import { asId, assembleModel, type Entity, type EntityId, type Model } from './model';
import { layoutBoard } from './layout';

// Live Studio groups by namespace and slug. Give that layout a private ID per
// pinned version and per repeated storyboard step. The cards, links and review
// statuses must still address the original entities, so only layout sees these IDs.
export function layoutReview(model: Model): ReturnType<typeof layoutBoard> {
  const entities = structuredClone(model.entities);
  pinIds(entities);
  const pinned = assembleModel(entities);
  const slices = new Map(pinned.slices.map((slice) => [slice.entity.id.slug, slice.entity]));
  const seen = new Set<string>();
  const originals = new Map(model.byKey);

  for (const story of pinned.storyboards) {
    if (!Array.isArray(story.raw.slices)) continue;
    for (const step of story.raw.slices) {
      const { slug } = asId(step.id);
      const slice = slices.get(slug);
      if (!slice) continue;
      if (!seen.has(slug)) {
        seen.add(slug);
        continue;
      }
      const id = { ...slice.id, slug: `${slug}#${entities.length}` };
      const key = `${slice.key}#${entities.length}`;
      step.id = id;
      originals.set(key, model.byKey.get(slice.key) ?? slice);
      entities.push({ ...slice, key, id, raw: { ...slice.raw, id } });
    }
  }

  const layout = layoutBoard(assembleModel(entities), { repeatCommands: true, omitEmptyLanes: true });
  for (const node of layout.nodes) {
    node.data.offlineReview = true;
    restore(node.data, 'entity', originals);
    restore(node.data, 'moment', originals);
  }
  for (const edge of layout.edges) {
    if (!edge.data) continue;
    restore(edge.data, 'source', originals);
    restore(edge.data, 'target', originals);
    restore(edge.data, 'slice', originals);
  }
  return layout;
}

function restore(data: Record<string, unknown>, field: string, originals: Map<string, Entity>) {
  const entity = data[field] as Entity | undefined;
  if (entity) data[field] = originals.get(entity.key);
}

function pinIds(value: unknown, seen = new WeakSet<object>()) {
  if (!value || typeof value !== 'object' || seen.has(value)) return;
  seen.add(value);
  const id = value as Partial<EntityId>;
  if (id.namespace && id.slug && id.version) {
    id.slug = `${id.slug}@${id.version}`;
    return;
  }
  for (const item of Object.values(value)) pinIds(item, seen);
}
