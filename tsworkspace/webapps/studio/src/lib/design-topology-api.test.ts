import { mockAtlas } from './rpc.fixture';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  getDesignGraphDetail,
  listIncomingDesignGraphSubflows,
  listSubjectDesignGraphs,
  traverseDesignGraphTopology,
} from './api';

const id = { namespace: 'catalog', slug: 'checkout-flow', version: '9007199254740993' };
const subject = { entity: { kind: 'ENTITY_KIND_COMPONENT', id } };
afterEach(() => vi.unstubAllGlobals());
describe('design topology RPCs', () => {
  it('sends exact read-only requests on the matching catalog methods', async () => {
    const result = { incomplete: true, scope: { revision: 'checked' } };
    const calls = mockAtlas({
      getDesignGraphDetail: () => result,
      listSubjectDesignGraphs: () => result,
      traverseDesignGraphTopology: () => result,
      listIncomingDesignGraphSubflows: () => result,
    });
    const opts = { branch: 'review' };
    for (const call of [
      () => getDesignGraphDetail({ id }, opts),
      () => listSubjectDesignGraphs(subject, opts),
      () => traverseDesignGraphTopology({ id }, { followSubflows: true, maxDepth: 3 }, opts),
      () => traverseDesignGraphTopology({ id }, {}, opts),
      () => listIncomingDesignGraphSubflows({ id }, opts),
    ])
      await expect(call()).resolves.toEqual(result);
    for (const call of calls) expect(call.headers.get('x-trogon-atlas-branch')).toBe('review');
    expect(calls.map(({ method, input }) => [method, input])).toEqual([
      ['getDesignGraphDetail', { graph: { id } }],
      ['listSubjectDesignGraphs', { subject }],
      ['traverseDesignGraphTopology', { root: { id }, followSubflows: true, maxDepth: 3 }],
      ['traverseDesignGraphTopology', { root: { id } }],
      ['listIncomingDesignGraphSubflows', { graph: { id } }],
    ]);
  });
});
