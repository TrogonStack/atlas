import { expect, it } from 'vitest';
import { type BoardEdgeData, type SliceHeaderData, type StickyData, layoutBoard } from './layout';
import { buildModel } from './model';
import { layoutReview } from './review-layout';

const id = (slug: string, version = '1') => ({ namespace: 'orders', slug, version });

it('keeps repeated commands, emissions and projections in their own columns without changing Studio layout', () => {
  const model = buildModel([
    { command: { id: id('submit') } },
    { event: { id: id('submitted') } },
    { readModel: { id: id('history') } },
    {
      commandSlice: {
        id: id('write'),
        command: { command: { id: id('submit') } },
        emittedEvents: [{ event: { id: id('submitted') } }],
      },
    },
    {
      readModelSlice: {
        id: id('read'),
        sourceEvents: [{ event: { id: id('submitted') } }],
        readModel: { readModel: { id: id('history') } },
      },
    },
    { storyboard: { id: id('flow'), slices: ['write', 'read', 'write', 'read'].map((slug) => ({ id: id(slug) })) } },
  ]);
  const { nodes, edges } = layoutReview(model);
  const headers = nodes.filter((n) => n.type === 'sliceHeader').sort((a, b) => a.position.x - b.position.x);
  expect(headers).toHaveLength(4);
  expect(new Set(headers.map((n) => n.id)).size).toBe(4);
  const write = model.byKey.get('commandSlice:orders/write@1');
  const read = model.byKey.get('readModelSlice:orders/read@1');
  for (const [index, expected] of [write, read, write, read].entries()) {
    expect(expected).toBeDefined();
    expect((headers[index].data as SliceHeaderData).entity).toBe(expected);
  }
  const stickies = nodes.filter((n) => n.type === 'sticky');
  expect(stickies).toHaveLength(6);
  expect(new Set(stickies.map((s) => s.id)).size).toBe(6);
  expect(stickies.map((s) => (s.data as StickyData).entity.id.slug)).toEqual([
    'submit',
    'submitted',
    'history',
    'submit',
    'submitted',
    'history',
  ]);
  expect(edges.map((edge) => [edge.source, edge.target])).toEqual([
    [stickies[0].id, stickies[1].id],
    [stickies[3].id, stickies[4].id],
    [stickies[1].id, stickies[2].id],
    [stickies[4].id, stickies[5].id],
  ]);
  for (const edge of edges) {
    const { source, target, slice } = edge.data as BoardEdgeData;
    for (const entity of [source, target, slice]) {
      expect(entity).toBeDefined();
      expect(entity).toBe(model.byKey.get(entity?.key ?? ''));
    }
  }
  expect(layoutBoard(model).nodes.filter((n) => n.type === 'sticky')).toHaveLength(3);
});

it('keeps different pins of one slice and event in storyboard order, including full uint64 versions', () => {
  const versions = ['18446744073709551615', '18446744073709551614'];
  const model = buildModel([
    ...versions.flatMap((version) => [
      { event: { id: id('paid', version) } },
      {
        commandSlice: {
          id: id('pay', version),
          emittedEvents: [{ event: { id: id('paid', version) } }],
        },
      },
    ]),
    { storyboard: { id: id('flow'), slices: versions.map((version) => ({ id: id('pay', version) })) } },
  ]);
  const { nodes } = layoutReview(model);
  for (const type of ['sliceHeader', 'sticky']) {
    expect(
      nodes.filter((node) => node.type === type).map((node) => (node.data as StickyData).entity.id.version),
    ).toEqual(versions);
  }
});
