import { toJson, type JsonValue } from '@bufbuild/protobuf';
import { createConnectRouter, type ServiceImpl } from '@connectrpc/connect';
import { createFetchHandler } from '@connectrpc/connect/protocol';
import { vi } from 'vitest';
import { AtlasService } from './rpc';

// Route the generated browser client's binary requests through Connect's own
// gRPC-Web handlers, so tests observe what the upstream service actually gets.
export function mockAtlas(implementation: Partial<ServiceImpl<typeof AtlasService>>) {
  const calls: { method: string; input: JsonValue; headers: Headers; signal: AbortSignal }[] = [];
  const router = createConnectRouter({
    grpc: false,
    connect: false,
    interceptors: [
      (next) => (req) => {
        if (!req.stream) {
          calls.push({
            method: req.method.localName,
            input: toJson(req.method.input, req.message),
            headers: req.header,
            signal: req.signal,
          });
        }
        return next(req);
      },
    ],
  }).service(AtlasService, implementation);
  const handlers = new Map(
    router.handlers.map((handler) => ['/api/rpc' + handler.requestPath, createFetchHandler(handler)]),
  );
  vi.stubGlobal('fetch', (url: string, init: RequestInit) => {
    const handle = handlers.get(url);
    if (!handle) throw new Error('Unexpected Studio request: ' + url);
    return handle(new Request(new URL(url, 'http://localhost'), init));
  });
  return calls;
}
