// Publishes `release/assets`. The release stays a draft, which nobody else sees, until every
// file has arrived whole. It becomes the latest one in a single step. Its tag says whether it brings
// Dendro or only modules.
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import { isDeepStrictEqual } from 'node:util';
import { setBack } from './feed.mjs';
import { latest, main, output, readJson, readTag, releaseTitle, repository, sha256 } from './project.mjs';

const assets = join(output, 'assets');
const { version } = readJson(join(assets, 'latest.json'));
const { modules } = readJson(join(assets, 'modules.json'));
const tag = process.env.GITHUB_REF_NAME ?? '';
const brought = readTag(tag);
const title = releaseTitle(brought);

const gh = (...args) => execFileSync('gh', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
const api = (...args) => JSON.parse(gh('api', ...args));
/** Drafts have no address of their own, so the release is looked up in the list. */
const find = () => api(`repos/${repository}/releases?per_page=100`).find(({ tag_name: name }) => name === tag);

const moduleNotes = () => [
  `**${title}** est disponible : Dendro le propose lui-même dans **Mises à jour**. Dendro ne change pas.`,
  `Pas encore Dendro ? Télécharge **Dendro-Setup.exe**, puis suis les trois étapes du [README](https://github.com/${repository}#installer-dendro).`,
  '',
  `An installed Dendro offers these modules by itself, under **Updates**. Dendro itself does not change. New here? Download **Dendro-Setup.exe**, then follow the [README](https://github.com/${repository}#english).`,
];

const dendroNotes = () => [
  `Télécharge **Dendro-Setup.exe**, puis suis les trois étapes du [README](https://github.com/${repository}#installer-dendro).`,
  'Si Dendro est déjà installé, il te propose cette version lui-même.',
  '',
  `Download **Dendro-Setup.exe**, then follow the [README](https://github.com/${repository}#english). An installed Dendro offers this version by itself.`,
];

/** What people are offered now, or nothing before the first release. */
const readPublic = async () => {
  const [dendro, list] = await Promise.all(
    ['latest.json', 'modules.json'].map(async (name) => {
      const response = await fetch(latest(name), { cache: 'no-store' });
      if (response.status === 404) return undefined;
      if (!response.ok) throw Error(`${name} ne répond pas (${response.status}).`);
      return response.json();
    }),
  );
  return dendro && list && { version: dendro.version, modules: list.modules };
};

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
  for (let attempt = 1; ; attempt += 1) {
    try {
      if (!isDeepStrictEqual(await readPublic(), { version, modules })) throw Error(`${tag} n’est pas encore la dernière version publique.`);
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
  const dendro = brought.some(({ id }) => id === 'dendro');
  const present = brought.every(({ id, version: own }) =>
    id === 'dendro' ? own === version : modules.some((entry) => entry.id === id && entry.version === own),
  );
  if (!brought.length || !present) throw Error(`Le tag ${tag} ne correspond pas aux fichiers à publier.`);
  const names = readdirSync(assets);
  const existing = find();
  const isPublic = existing?.draft === false;
  // The same files are there when only the last check failed: it can be started again.
  if (isPublic && differences(existing, names).length) throw Error(`${tag} est déjà publiée. Choisis une version plus grande.`);
  if (!isPublic) {
    const current = await readPublic();
    const older = current ? setBack(current, { version, modules }) : [];
    if (older.length) throw Error(`${older.join(', ')} : déjà publié, et ${tag} reviendrait en arrière.`);
    // Left by a run that stopped halfway.
    if (existing) gh('api', '--method', 'DELETE', `repos/${repository}/releases/${existing.id}`);
    gh(
      ...['release', 'create', tag, '--repo', repository, '--draft', '--verify-tag'],
      ...['--title', title, '--notes', (dendro ? dendroNotes() : moduleNotes()).join('\n')],
      ...names.map((name) => join(assets, name)),
    );
    const wrong = differences(find(), names);
    if (wrong.length) throw Error(`Mal arrivé : ${wrong.join(', ')}. La version reste un brouillon.`);
    gh('release', 'edit', tag, '--repo', repository, '--draft=false', '--latest');
  }
  await checkPublic();
  console.log(`https://github.com/${repository}/releases/tag/${tag}`);
});
