// npm run release -- 1.0.1 [--capture 1.0.1] [--dry-run] [--yes]
//
// `--capture` gives a module its new version. Each module has the same option.
// Writes the new versions, commits, tags and pushes. The tag starts `release.yml` on GitHub,
// which builds everything and publishes it. Nothing is changed or sent before the question.
import { execFileSync } from 'node:child_process';
import { join } from 'node:path';
import { stdin, stdout } from 'node:process';
import { createInterface } from 'node:readline/promises';
import { parseArgs } from 'node:util';
import {
  isGreater,
  isVersion,
  main,
  modules,
  protocol,
  readJson,
  readVersion,
  repository,
  root,
  versionFiles,
  writeVersion,
} from './project.mjs';

const usage = `Utilisation : npm run release -- 1.0.1 ${modules.map(({ id }) => `[--${id} 1.0.1]`).join(' ')} [--dry-run]`;

const git = (...args) =>
  execFileSync('git', args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();

const readOptions = () => {
  const named = Object.fromEntries(modules.map(({ id }) => [id, { type: 'string' }]));
  const options = { ...named, 'dry-run': { type: 'boolean' }, yes: { type: 'boolean' } };
  try {
    return parseArgs({ allowPositionals: true, options });
  } catch {
    throw Error(usage);
  }
};

const checkRepository = () => {
  const origin = git('remote', 'get-url', 'origin');
  if (!origin.replace(/\.git$/, '').endsWith(repository)) {
    throw Error(`Le dépôt distant est ${origin}, et non ${repository}.`);
  }
  const branch = git('branch', '--show-current');
  if (branch !== 'main') throw Error(`Une version se publie depuis main, et tu es sur ${branch || 'aucune branche'}.`);
  if (git('status', '--porcelain')) throw Error('Des changements ne sont pas enregistrés dans Git. Commence par eux.');
  git('fetch', '--quiet', '--tags', 'origin', 'main');
  if (git('rev-parse', 'HEAD') !== git('rev-parse', 'origin/main')) {
    throw Error('main n’est pas identique à celle de GitHub. Récupère ou envoie les changements d’abord.');
  }
};

/** The versions already published, from the oldest. */
const readTags = () =>
  git('tag', '--list', 'v*')
    .split('\n')
    .filter((tag) => isVersion(tag.slice(1)))
    .sort((a, b) => (isGreater(a.slice(1), b.slice(1)) ? 1 : -1));

const checkModule = ({ id }, next, tags) => {
  const manifest = `modules/${id}/module.json`;
  const current = readVersion(id);
  if (readJson(join(root, manifest)).protocol !== protocol()) {
    throw Error(`Le protocole de ${manifest} n’est pas celui de link/src/lib.rs.`);
  }
  if (next !== undefined) {
    if (!isVersion(next) || !isGreater(next, current)) throw Error(`${id} est en ${current} : ${next} ne convient pas.`);
    return `${current} → ${next}`;
  }
  // The package that people have was built at the first tag that carries this version.
  const built = tags.find((tag) => {
    try {
      return JSON.parse(git('show', `${tag}:${manifest}`)).version === current;
    } catch {
      return false;
    }
  });
  if (!built) return `${current}, première publication`;
  if (JSON.parse(git('show', `${built}:${manifest}`)).protocol !== protocol()) {
    throw Error(`Le lien avec Dendro a changé depuis ${id} ${current}. Ajoute --${id} suivi d’une version plus grande.`);
  }
  const changed = git('diff', '--name-only', built, 'HEAD', '--', `modules/${id}`, 'link', 'shared');
  return changed
    ? `${current}, sans nouvelle version. Ce qui a changé depuis ${built} ne sera pas publié :\n${changed.replace(/^/gm, '             ')}`
    : `${current}, inchangé`;
};

const confirm = async () => {
  if (!stdin.isTTY) throw Error('Ajoute --yes pour publier sans question.');
  const terminal = createInterface({ input: stdin, output: stdout });
  const answer = await terminal.question('\nPublier ? [o/N] ');
  terminal.close();
  return /^o(ui)?$/i.test(answer.trim());
};

const send = (version, versions) => {
  const tag = `v${version}`;
  const before = git('rev-parse', 'HEAD');
  try {
    for (const [name, next] of versions) writeVersion(name, next);
    if (git('status', '--porcelain')) {
      git('add', '--', ...versionFiles);
      git('commit', '--quiet', '-m', `Publier Dendro ${version}`);
    }
    git('tag', '--annotate', tag, '-m', `Dendro ${version}`);
    git('push', '--quiet', '--atomic', 'origin', 'main', tag);
  } catch (error) {
    // The tree was clean, so this only takes back what has just been written.
    git('reset', '--quiet', '--hard', before);
    if (git('tag', '--list', tag)) git('tag', '--delete', tag);
    throw Error(`Rien n’a été envoyé, et tout est revenu comme avant.\n${error.stderr || error.message}`);
  }
};

await main(async () => {
  const { values, positionals } = readOptions();
  const [version] = positionals;
  if (positionals.length !== 1 || !isVersion(version)) throw Error(usage);
  checkRepository();

  const tags = readTags();
  const current = readVersion('dendro');
  const last = tags.at(-1)?.slice(1);
  if (last && !isGreater(version, last)) throw Error(`La version ${last} existe déjà : ${version} doit être plus grande.`);
  if (isGreater(current, version)) throw Error(`Dendro est en ${current} : ${version} est plus petite.`);

  console.log(`Dendro       ${current === version ? version : `${current} → ${version}`}${last ? '' : ', première publication'}`);
  for (const module of modules) console.log(`${module.id.padEnd(12)} ${checkModule(module, values[module.id], tags)}`);
  console.log(`\nCommit « Publier Dendro ${version} » et tag v${version}, envoyés à ${repository}.`);
  if (values['dry-run']) return console.log('Essai : rien n’a été changé.');
  if (!values.yes && !(await confirm())) return console.log('Rien n’a été changé.');

  const bumped = modules.filter(({ id }) => values[id]).map(({ id }) => [id, values[id]]);
  send(version, [['dendro', version], ...bumped]);
  console.log(`\nEnvoyé. La suite se passe ici : https://github.com/${repository}/actions`);
});
