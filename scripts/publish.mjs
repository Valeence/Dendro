// Publishes `release/assets`. The release stays a draft, which nobody else sees, until every
// file has arrived whole. It becomes the latest one in a single step.
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import { latest, main, output, readJson, repository, sha256 } from './project.mjs';

const assets = join(output, 'assets');
const { version } = readJson(join(assets, 'latest.json'));
const tag = `v${version}`;

const gh = (...args) => execFileSync('gh', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
const api = (...args) => JSON.parse(gh('api', ...args));
/** Drafts have no address of their own, so the release is looked up in the list. */
const find = () => api(`repos/${repository}/releases?per_page=100`).find(({ tag_name: name }) => name === tag);

const notes = [
  `Télécharge **Dendro-Setup.exe**, puis suis les trois étapes du [README](https://github.com/${repository}#installer-dendro).`,
  'Si Dendro est déjà installé, il te propose cette version lui-même.',
  '',
  `Download **Dendro-Setup.exe**, then follow the [README](https://github.com/${repository}#english). An installed Dendro offers this version by itself.`,
].join('\n');

/** What the release holds that is not exactly `release/assets`, missing files included. */
const differences = ({ assets: sent }, names) => {
  const whole = names.filter((name) => {
    const bytes = readFileSync(join(assets, name));
    const file = sent.find((candidate) => candidate.name === name);
    return file?.state === 'uploaded' && file.size === bytes.length && file.digest === `sha256:${sha256(bytes)}`;
  });
  return [...new Set([...names, ...sent.map(({ name }) => name)])].filter((name) => !whole.includes(name));
};

/** The addresses that friends and installed copies use. GitHub can take a moment to change them. */
const checkPublic = async () => {
  const { modules } = readJson(join(assets, 'modules.json'));
  for (let attempt = 1; ; attempt += 1) {
    try {
      const response = await fetch(latest('latest.json'), { cache: 'no-store' });
      const found = response.ok ? (await response.json()).version : response.status;
      if (found !== version) throw Error(`La dernière version publique est ${found} au lieu de ${version}.`);
      const files = [[latest('Dendro-Setup.exe'), readFileSync(join(assets, 'Dendro-Setup.exe')).length]];
      for (const [address, size] of [...files, ...modules.map(({ url, size: own }) => [url, own])]) {
        const { ok, status, headers } = await fetch(address, { method: 'HEAD' });
        if (!ok || Number(headers.get('content-length')) !== size) throw Error(`${address} répond mal (${status}).`);
      }
      return;
    } catch (error) {
      if (attempt === 12) throw error;
      await pause(10_000);
    }
  }
};

await main(async () => {
  const names = readdirSync(assets);
  const existing = find();
  const isPublic = existing?.draft === false;
  // The same files are there when only the last check failed: it can be started again.
  if (isPublic && differences(existing, names).length) throw Error(`${tag} est déjà publiée. Choisis une version plus grande.`);
  if (!isPublic) {
    // Left by a run that stopped halfway.
    if (existing) gh('api', '--method', 'DELETE', `repos/${repository}/releases/${existing.id}`);
    gh(
      ...['release', 'create', tag, '--repo', repository, '--draft', '--verify-tag'],
      ...['--title', `Dendro ${version}`, '--notes', notes],
      ...names.map((name) => join(assets, name)),
    );
    const wrong = differences(find(), names);
    if (wrong.length) throw Error(`Mal arrivé : ${wrong.join(', ')}. La version reste un brouillon.`);
    gh('release', 'edit', tag, '--repo', repository, '--draft=false', '--latest');
  }
  await checkPublic();
  console.log(`https://github.com/${repository}/releases/tag/${tag}`);
});
