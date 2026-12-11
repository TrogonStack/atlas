import { describe, expect, it } from 'vitest';
import { boardHref, buildHomeIndex } from './board-links';
import { buildModel } from './model';

const id = (namespace: string, slug: string) => ({ namespace, slug, version: '1' });

function homes(members: unknown[], model = id('shop', 'orders')) {
  const built = buildModel([{ eventModel: { id: model, title: 'Orders', members } }] as never);
  return buildHomeIndex(built.entities.filter((e) => e.kind === 'eventModel'));
}

describe('boardHref', () => {
  const target = { kind: 'decision', namespace: 'adr', slug: 'use nats' } as const;

  it('focuses the entity on the first event model that lists it', () => {
    const index = homes([{ kind: 'ENTITY_KIND_DECISION', id: id('adr', 'use nats') }]);
    expect(boardHref(index, target, undefined)).toBe('/em/shop/orders?focus=decision%3Aadr%2Fuse+nats');
  });

  it('carries the branch', () => {
    const index = homes([{ kind: 'ENTITY_KIND_DOCUMENT', id: id('adr', 'src') }]);
    expect(boardHref(index, { kind: 'document', namespace: 'adr', slug: 'src' }, 'review')).toBe(
      '/em/shop/orders?focus=document%3Aadr%2Fsrc&branch=review',
    );
  });

  it('does not link an entity that no event model lists, or one of another kind', () => {
    const index = homes([{ kind: 'ENTITY_KIND_DOCUMENT', id: id('adr', 'use nats') }]);
    expect(boardHref(index, target, undefined)).toBeUndefined();
  });

  it('does not link through an event model whose address is unsafe', () => {
    const index = homes([{ kind: 'ENTITY_KIND_DECISION', id: id('adr', 'use nats') }], id('.hidden', 'orders'));
    expect(boardHref(index, target, undefined)).toBeUndefined();
  });
});
