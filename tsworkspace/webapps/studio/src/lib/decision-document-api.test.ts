import { fromJson } from '@bufbuild/protobuf';
import { AtlasService } from './rpc';
import { Code, ConnectError } from '@connectrpc/connect';
import { mockAtlas } from './rpc.fixture';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  getDecisionDetail,
  listDecisionAmendments,
  getDocumentDetail,
  listIncomingDecisionDeclarations,
  listIncomingDocumentDeclarations,
  listSubjectDecisions,
  listSubjectDocuments,
} from './api';

const id = { namespace: 'catalog', slug: 'note', version: '9007199254740993' };
const subject = {
  member: {
    specification: { id },
    ownerUid: 'spec-uid',
    kind: 'CONTRACT_MEMBER_KIND_ARTIFACT',
    memberId: { value: 'artifact-b' },
    expectedDigest: { sha256: 'a'.repeat(64) },
  },
};
const document = {
  anchor: {
    document: { id },
    ownerUid: 'doc-uid',
    anchorId: { value: 'anchor-b' },
    expectedDigest: { sha256: 'b'.repeat(64) },
  },
};
afterEach(() => vi.unstubAllGlobals());
describe('native catalog RPCs', () => {
  it('preserves selector/pin presence and checked results for every read-only query', async () => {
    const result = {
      incomplete: true,
      scope: { revision: 'checked', visitedDocuments: [document] },
      failures: [{ code: 14, message: 'Unavailable' }],
    };
    const calls = mockAtlas({
      listSubjectDecisions: () => fromJson(AtlasService.method.listSubjectDecisions.output, result),
      listSubjectDocuments: () => fromJson(AtlasService.method.listSubjectDocuments.output, result),
      getDecisionDetail: () => fromJson(AtlasService.method.getDecisionDetail.output, result),
      getDocumentDetail: () => fromJson(AtlasService.method.getDocumentDetail.output, result),
      listIncomingDecisionDeclarations: () =>
        fromJson(AtlasService.method.listIncomingDecisionDeclarations.output, result),
      listIncomingDocumentDeclarations: () =>
        fromJson(AtlasService.method.listIncomingDocumentDeclarations.output, result),
    });
    const opts = { branch: 'review' };
    for (const call of [
      () => listSubjectDecisions(subject, undefined, opts),
      () => listSubjectDocuments(subject, opts),
      () => getDecisionDetail({ id }, false, opts),
      () => getDocumentDetail(document, opts),
      () => listIncomingDecisionDeclarations({ id }, opts),
      () => listIncomingDocumentDeclarations(document, opts),
    ])
      await expect(call()).resolves.toEqual(result);
    for (const call of calls) expect(call.headers.get('x-trogon-atlas-branch')).toBe('review');
    expect(calls.map(({ method, input }) => [method, input])).toEqual([
      ['listSubjectDecisions', { subject }],
      ['listSubjectDocuments', { subject }],
      ['getDecisionDetail', { decision: { id } }],
      ['getDocumentDetail', { document }],
      ['listIncomingDecisionDeclarations', { decision: { id } }],
      ['listIncomingDocumentDeclarations', { document }],
    ]);
  });
  it('retains backend failure rather than manufacturing complete empty declarations', async () => {
    mockAtlas({
      getDocumentDetail: () => {
        throw new ConnectError('budget exhausted', Code.ResourceExhausted);
      },
    });
    await expect(getDocumentDetail(document)).rejects.toThrow('budget exhausted');
  });
});

it('preserves amendment direction, opaque page context and branch', async () => {
  const calls = mockAtlas({ listDecisionAmendments: () => ({ nextPageToken: 'next' }) });
  await expect(
    listDecisionAmendments({ id }, 'DECISION_AMENDMENT_DIRECTION_INCOMING', 'opaque-page', { branch: 'review' }),
  ).resolves.toMatchObject({ nextPageToken: 'next' });
  expect(calls[0].input).toEqual({
    decision: { id },
    direction: 'DECISION_AMENDMENT_DIRECTION_INCOMING',
    pageSize: 100,
    pageToken: 'opaque-page',
  });
  expect(calls[0].headers.get('x-trogon-atlas-branch')).toBe('review');
});
