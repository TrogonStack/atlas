import { execFileSync } from 'node:child_process';
import path from 'node:path';

export function buildStudio() {
  const manifest = path.resolve(import.meta.dirname, '../../../../../rsworkspace/Cargo.toml');
  const output = execFileSync(
    'mise',
    [
      'exec', '--', 'cargo', 'build', '--locked', '--manifest-path', manifest,
      '-p', 'trogon-atlas-studio', '--message-format=json-render-diagnostics',
    ],
    { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 16 * 1024 * 1024 },
  );
  for (const line of output.trim().split('\n')) {
    const artifact = JSON.parse(line);
    if (artifact.target?.name === 'trogon-atlas-studio' && artifact.executable) return artifact.executable;
  }
  throw new Error('Cargo did not produce the Studio binary');
}
