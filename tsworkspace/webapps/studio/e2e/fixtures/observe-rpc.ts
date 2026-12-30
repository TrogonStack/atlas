import { fromBinary, type DescMethodUnary } from '@bufbuild/protobuf';
import { createEnvelopeReadableStream } from '@connectrpc/connect/protocol';
import { createGrpcWebTransport } from '@connectrpc/connect-web';
import { expect, type Page } from '@playwright/test';
import { studioView } from '../../src/lib/rpc';

// Inspect the browser's actual exchange, including trailers, without making another call.
export async function observeRpc(page: Page, method: DescMethodUnary) {
  const path = `/api/rpc/${method.parent.typeName}/${method.name}`;
  const response = await page.waitForResponse((value) => new URL(value.url()).pathname === path);
  const request = response.request();
  expect(request.method()).toBe('POST');
  expect(await request.headerValue('content-type')).toBe('application/grpc-web+proto');
  expect((await request.headerValue('authorization'))?.startsWith('Bearer ')).toBe(true);
  expect(response.status()).toBe(200);
  const body = request.postDataBuffer();
  if (!body) throw new Error('Missing RPC request');
  const stream = new Response(new Uint8Array(body)).body;
  if (!stream) throw new Error('Missing RPC stream');
  const reader = createEnvelopeReadableStream(stream).getReader();
  const envelope = await reader.read();
  if (envelope.done || envelope.value.flags !== 0) throw new Error('Expected a unary protobuf request');
  expect((await reader.read()).done).toBe(true);
  const input = fromBinary(method.input, envelope.value.data);
  const replay = createGrpcWebTransport({
    baseUrl: '/api/rpc',
    fetch: async () => new Response(new Uint8Array(await response.body()), { headers: response.headers() }),
  });
  const { message } = await replay.unary(method, undefined, undefined, undefined, input);
  return { input: studioView(input), output: studioView(message) };
}
