// Builds into `release/` the program with which « Accès distant » goes through WireGuard. It is
// written in Go: the other programs do not need it, and the tests of the project do without.
import { execFileSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { main, output, root } from './project.mjs';

const windows = { GOOS: 'windows', GOARCH: 'amd64', CGO_ENABLED: '0' };

const go = (args, settings) => {
  try {
    execFileSync('go', args, {
      cwd: join(root, 'modules/remote/wireguard'),
      env: { ...process.env, ...settings },
      stdio: 'inherit',
    });
  } catch (error) {
    throw Error(error.code === 'ENOENT' ? 'Il faut Go pour construire Accès distant : https://go.dev/dl' : 'La partie WireGuard d’Accès distant ne se construit pas.');
  }
};

await main(async () => {
  mkdirSync(output, { recursive: true });
  go(['test', '-mod=readonly', '.']);
  go(['build', '-mod=readonly', '-trimpath', '-buildvcs=false', '-ldflags=-s -w', '-o', join(output, 'DendroWireGuard.exe'), '.'], windows);
});
