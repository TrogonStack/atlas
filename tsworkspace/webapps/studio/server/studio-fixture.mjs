import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { createServer } from 'node:net';
import { setTimeout as delay } from 'node:timers/promises';
import { afterAll } from 'vitest';
import { startFakeGrpcServer } from '../e2e/fixtures/fake-grpc-server.mjs';
import { buildStudio } from '../e2e/fixtures/build-studio.mjs';

let binary;
const instances = [];
afterAll(async () => {
  await Promise.all(instances.map(async ({ child, grpc }) => {
    if (child.exitCode == null && child.signalCode == null) {
      const closed = once(child, 'exit');
      child.kill('SIGTERM');
      await closed;
    }
    await grpc.stop();
  }));
});

export async function studio(handlers, overrides = {}) {
  binary ??= buildStudio();
  const grpc = await startFakeGrpcServer(handlers);
  const socket = createServer().listen(0, '127.0.0.1');
  await once(socket, 'listening');
  const port = socket.address().port;
  await new Promise(resolve => socket.close(resolve));
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) =>
    /^(TROGON_ATLAS_(STUDIO_|AUTH_)|NODE_ENV$|NATS_WS_AUTH_TOKEN$)/.test(name) && !name.includes('OIDC_')));
  const child = spawn(binary, [], {
    env: { TOKIO_WORKER_THREADS: "2", ...env, ...overrides, HOST: '127.0.0.1', PORT: String(port), TROGON_ATLAS_GRPC: grpc.url },
    stdio: 'ignore',
  });
  instances.push({ child, grpc });
  const app = 'http://127.0.0.1:' + port;
  for (let attempt = 0; attempt < 200 && child.exitCode === null; attempt++) {
    const res = await fetch(app + '/-/readiness').catch(() => null);
    if (res?.ok) return { app };
    await delay(20);
  }
  throw new Error('Studio did not become ready');
}
