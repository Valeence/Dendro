// Builds the programs of the modules that `prepare.mjs` found to be published.
import { join } from 'node:path';
import { main, modules, output, readJson, root, tauri } from './project.mjs';

await main(async () => {
  const { reused } = readJson(join(output, 'plan.json'));
  for (const { id } of modules) {
    if (reused.some((entry) => entry.id === id)) continue;
    tauri(['build', '--no-bundle'], { cwd: join(root, 'modules', id), stdio: 'inherit' });
  }
});
