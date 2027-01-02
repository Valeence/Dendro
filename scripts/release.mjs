// npm run release -- [1.0.1] [--capture 1.0.1] [--dry-run] [--yes]
//
// The first version is that of Dendro. `--capture` gives a module its new version, and each module
// has the same option. Without a version for Dendro, only these modules are published.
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
  modulesTag,
  protocol,
  readJson,
  readTag,
  readVersion,
  releaseTitle,
  repository,
  root,
  versionFiles,
  writeVersion,
} from './project.mjs';

const usage = `Utilisation : npm run release -- [1.0.1] ${modules.map(({ id }) => `[--${id} 1.0.1]`).join(' ')} [--dry-run]`;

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

/** The tags of Dendro, from the oldest. */
const readTags = () =>
  git('tag', '--list', 'v*')
    .split('\n')
    .filter((tag) => isVersion(tag.slice(1)))
    .sort((a, b) => (isGreater(a.slice(1), b.slice(1)) ? 1 : -1));

const shown = (tag, file) => git('show', `${tag}:${file}`);

/** What has changed in these folders since a tag, as indented lines. */
const changes = (tag, ...folders) =>
  git('diff', '--name-only', tag, 'HEAD', '--', ...folders).replace(/^(?=.)/gm, '             ');

/** The tag whose run built this version of a module, which is the one people have. */
const findBuild = (id, version, tags) =>
  git('tag', '--list', `*${id}-*`)
    .split('\n')
    .find((tag) => readTag(tag).some((own) => own.id === id && own.version === version)) ??
  tags.find((tag) => {
    try {
      return JSON.parse(shown(tag, `modules/${id}/module.json`)).version === version;
    } catch {
      return false;
    }
  });

const checkModule = ({ id }, next, tags, alone) => {
  const manifest = `modules/${id}/module.json`;
  const current = readVersion(id);
  if (readJson(join(root, manifest)).protocol !== protocol()) {
    throw Error(`Le protocole de ${manifest} n’est pas celui de link/src/lib.rs.`);
  }
  const built = findBuild(id, current, tags);
  if (next !== undefined) {
    // A version written beforehand can be published as it is.
    const fits = isVersion(next) && (isGreater(next, current) || (next === current && !built));
    if (!fits) throw Error(`${id} est en ${current} : ${next} ne convient pas.`);
    return next === current ? `${current}, première publication` : `${current} → ${next}`;
  }
  if (!built) {
    if (alone) throw Error(`${id} ${current} n’a jamais été publié. Ajoute --${id} ${current}.`);
    return `${current}, première publication`;
  }
  if (JSON.parse(shown(built, manifest)).protocol !== protocol()) {
    throw Error(`Le lien avec Dendro a changé depuis ${id} ${current}. Ajoute --${id} suivi d’une version plus grande.`);
  }
  return describe(current, built, `modules/${id}`, 'link', 'shared');
};

const describe = (version, tag, ...folders) => {
  const changed = changes(tag, ...folders);
  return changed
    ? `${version}, sans nouvelle version. Ce qui a changé depuis ${tag} ne sera pas publié :\n${changed}`
    : `${version}, inchangé`;
};

const checkDendro = (next, tags) => {
  const current = readVersion('dendro');
  const last = tags.at(-1)?.slice(1);
  if (next === undefined) {
    // People keep the Dendro they have, so the modules must understand it.
    if (last !== current) throw Error(`Dendro ${current} n’a jamais été publié. Publie-le d’abord.`);
    if (!shown(`v${last}`, 'link/src/lib.rs').includes(`PROTOCOL: u32 = ${protocol()};`)) {
      throw Error(`Le lien avec les modules a changé depuis Dendro ${last}. Publie aussi Dendro.`);
    }
    return describe(current, `v${last}`, 'src', 'src-tauri', 'link', 'shared', 'index.html');
  }
  if (last && !isGreater(next, last)) throw Error(`La version ${last} existe déjà : ${next} doit être plus grande.`);
  if (isGreater(current, next)) throw Error(`Dendro est en ${current} : ${next} est plus petite.`);
  return `${current === next ? next : `${current} → ${next}`}${last ? '' : ', première publication'}`;
};

const confirm = async () => {
  if (!stdin.isTTY) throw Error('Ajoute --yes pour publier sans question.');
  const terminal = createInterface({ input: stdin, output: stdout });
  const answer = await terminal.question('\nPublier ? [o/N] ');
  terminal.close();
  return /^o(ui)?$/i.test(answer.trim());
};

const send = (tag, title, versions) => {
  const before = git('rev-parse', 'HEAD');
  try {
    for (const { id, version } of versions) writeVersion(id, version);
    if (git('status', '--porcelain')) {
      git('add', '--', ...versionFiles);
      git('commit', '--quiet', '-m', `Publier ${title}`);
    }
    git('tag', '--annotate', tag, '-m', title);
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
  const bumped = modules.filter(({ id }) => values[id] !== undefined).map(({ id }) => ({ id, version: values[id] }));
  const alone = version === undefined;
  if (positionals.length > 1 || (alone ? !bumped.length : !isVersion(version))) throw Error(usage);
  checkRepository();

  const tags = readTags();
  const lines = [
    ['dendro', checkDendro(version, tags)],
    ...modules.map((module) => [module.id, checkModule(module, values[module.id], tags, alone)]),
  ];
  for (const [name, line] of lines) console.log(`${name.padEnd(12)} ${line}`);

  const brought = alone ? bumped : [{ id: 'dendro', version }];
  const tag = alone ? modulesTag(bumped) : `v${version}`;
  const title = releaseTitle(brought);
  console.log(`\nCommit « Publier ${title} » et tag ${tag}, envoyés à ${repository}.`);
  if (values['dry-run']) return console.log('Essai : rien n’a été changé.');
  if (!values.yes && !(await confirm())) return console.log('Rien n’a été changé.');

  send(tag, title, alone ? bumped : [...brought, ...bumped]);
  console.log(`\nEnvoyé. La suite se passe ici : https://github.com/${repository}/actions`);
});
