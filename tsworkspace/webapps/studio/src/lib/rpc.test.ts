import { mockAtlas } from './rpc.fixture';
import { create, fromJson } from '@bufbuild/protobuf';
import { AnySchema, anyPack, StructSchema } from '@bufbuild/protobuf/wkt';
import { Code } from '@connectrpc/connect';
import { afterEach, expect, it, vi } from 'vitest';
import { NoteAnnotationSchema, BadgesAnnotationSchema } from '../gen/trogonatlas/annotation/v1alpha1/annotations_pb';
import { LatencyThresholdSchema } from '../gen/trogonatlas/architecture/v1alpha1/reliability_pb';
import { RetainedContentSchema } from '../gen/trogonatlas/decision/v1alpha1/decision_document_pb';
import { CommandSliceSchema } from '../gen/trogonatlas/eventmodel/v1alpha1/slices_pb';
import { AtlasService, atlasClient, decisionClient, rpcInput, studioView } from './rpc';

afterEach(() => vi.unstubAllGlobals());

it('sends both generated clients through the same-origin binary gRPC-Web endpoint', async () => {
  const fetch = vi.fn(
    async (_url: string, _init: RequestInit) =>
      new Response(null, {
        headers: { 'Content-Type': 'application/grpc-web+proto', 'grpc-status': '16' },
      }),
  );
  vi.stubGlobal('fetch', fetch);
  await expect(atlasClient.listNamespaces({})).rejects.toMatchObject({ code: Code.Unauthenticated });
  await expect(decisionClient.listDecisionLogs({})).rejects.toMatchObject({ code: Code.Unauthenticated });
  expect(fetch.mock.calls.map(([url]) => url)).toEqual([
    '/api/rpc/trogonatlas.api.v1alpha1.AtlasService/ListNamespaces',
    '/api/rpc/trogonatlas.api.adr.v1alpha1.DecisionLogService/ListDecisionLogs',
  ]);
  for (const [, init] of fetch.mock.calls) {
    expect(init.method).toBe('POST');
    expect(new Headers(init.headers).get('content-type')).toBe('application/grpc-web+proto');
  }
});

it('round-trips identifiers without losing precision, enum names or nested durations', () => {
  const input = { kind: 'ENTITY_KIND_EVENT', id: { namespace: 'shop', slug: 'ordered', version: '9007199254740993' } };
  expect(studioView(rpcInput(AtlasService.method.getEntity, input))).toEqual(input);
  const threshold = create(LatencyThresholdSchema, { value: { seconds: 2n, nanos: 20 } });
  expect(studioView(threshold)).toEqual({ value: { seconds: '2', nanos: 20 } });
});

it('keeps unknown annotations readable next to decoded metadata and malformed native annotations', () => {
  const metadata = [
    anyPack(NoteAnnotationSchema, create(NoteAnnotationSchema, { text: 'Hello' })),
    anyPack(StructSchema, fromJson(StructSchema, { flags: [true, 7] })),
    create(AnySchema, { typeUrl: 'example.org/Unknown', value: new Uint8Array([17, 255]) }),
    create(AnySchema, {
      typeUrl: 'type.googleapis.com/' + BadgesAnnotationSchema.typeName,
      value: new Uint8Array([255]),
    }),
  ];
  expect(studioView(create(CommandSliceSchema, { metadata }))).toEqual({
    metadata: [
      { '@type': metadata[0].typeUrl, text: 'Hello' },
      { '@type': metadata[1].typeUrl, value: { flags: [true, 7] } },
      { typeUrl: metadata[2].typeUrl, value: { type: 'Buffer', data: [17, 255] } },
      { '@type': metadata[3].typeUrl, '@decodeError': 'Malformed native annotation' },
    ],
  });
});

it('uses canonical base64 for retained document bytes and keeps vocabulary defaults', () => {
  expect(studioView(create(RetainedContentSchema, { content: new Uint8Array([0, 255]) }))).toEqual({ content: 'AP8=' });
  expect(studioView(create(AtlasService.method.exploreVocabularies.output))).toMatchObject({
    vocabularies: [],
    turtle: '',
  });
});

it('decodes a generated response and sends the branch with the binary request', async () => {
  const calls = mockAtlas({ getServerInfo: () => ({ serverVersion: 'sample' }) });
  const response = await atlasClient.getServerInfo({}, { headers: { 'x-trogon-atlas-branch': 'review' } });
  expect(response.serverVersion).toBe('sample');
  expect(calls[0].headers.get('x-trogon-atlas-branch')).toBe('review');
});
