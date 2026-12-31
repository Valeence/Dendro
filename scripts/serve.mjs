// Serves `release/feed` to a Dendro installed on this computer, to try a module without
// publishing anything. `npm run feed` prints the command that starts Dendro with it.
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { basename, join } from 'node:path';
import { output } from './project.mjs';

/** Starts the server and returns its address, which goes in `DENDRO_FEED`. */
export const serve = async () => {
  const server = createServer((request, response) => {
    try {
      const { pathname } = new URL(request.url, 'http://localhost');
      response.end(readFileSync(join(output, 'feed', basename(pathname))));
    } catch {
      response.writeHead(404).end();
    }
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  return { address: `http://127.0.0.1:${server.address().port}/`, close: () => server.close() };
};

if (import.meta.main) {
  const { address } = await serve();
  console.log(`$env:DENDRO_FEED = "${address}"; & "$env:LOCALAPPDATA\\Dendro\\Dendro.exe"`);
}
