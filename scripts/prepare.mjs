// Runs before the programs are built. Writes in `release/` the licences they ship, the
// configuration they are built with and `plan.json`, which tells `package.mjs` what is published.
//
// With `--publish`, on GitHub, it also checks the tag and the signing key, and finds the modules
// that have not changed. Without it, the result is a trial: it carries a key made on the spot,
// so its signatures are checked like the real ones but no installed Dendro would accept it.
import { appendFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { check, unchanged } from './feed.mjs';
import { sign, signedVersion } from './minisign.mjs';
import { notices } from './notices.mjs';
import {
  emptyFolder,
  latest,
  main,
  modules,
  officialKey,
  output,
  packageName,
  protocol,
  readJson,
  readVersion,
  root,
  tauri,
  trialKey,
  writeJson,
} from './project.mjs';

const { publish } = parseArgs({ options: { publish: { type: 'boolean', default: false } } }).values;

const checkPublication = (version) => {
  if (process.env.GITHUB_REF_NAME !== `v${version}`) {
    throw Error(`Le tag ${process.env.GITHUB_REF_NAME} ne correspond pas à la version ${version}.`);
  }
  // Tried now on a small file, rather than after everything has been built.
  const key = process.env.TAURI_SIGNING_PRIVATE_KEY;
  if (!key) throw Error('Le secret TAURI_SIGNING_PRIVATE_KEY est vide.');
  const file = join(output, 'key-check');
  writeFileSync(file, version);
  signedVersion(readFileSync(file), sign(file, version, key), officialKey());
  rmSync(file);
};

const readPrevious = async () => {
  const response = await fetch(latest('modules.json'));
  // Nothing has been published yet.
  if (response.status === 404) return [];
  if (!response.ok) throw Error(`La version publiée ne répond pas (${response.status}).`);
  return (await response.json()).modules;
};

/** Downloads again a package that is published already, to be sure it can still be installed. */
const recover = async (entry, folder) => {
  const response = await fetch(entry.url);
  if (!response.ok) throw Error(`${entry.url} ne répond pas (${response.status}).`);
  const file = join(folder, packageName(entry.id, entry.version));
  writeFileSync(file, Buffer.from(await response.arrayBuffer()));
  check(entry, file, officialKey());
};

await main(async () => {
  mkdirSync(output, { recursive: true });
  const version = readVersion('dendro');
  const manifests = modules.map(({ id }) => {
    readVersion(id);
    return readJson(join(root, 'modules', id, 'module.json'));
  });
  for (const { id, protocol: own } of manifests) {
    if (own !== protocol()) throw Error(`Le protocole de ${id} (${own}) n’est pas celui de Dendro (${protocol()}).`);
  }

  let reused = [];
  if (publish) {
    checkPublication(version);
    reused = unchanged(manifests, await readPrevious());
    const folder = emptyFolder(join(output, 'reused'));
    for (const entry of reused) await recover(entry, folder);
  } else if (!existsSync(trialKey)) {
    tauri(['signer', 'generate', '--ci', '-w', trialKey], { stdio: 'ignore' });
  }

  const folder = emptyFolder(join(output, 'notices'));
  for (const name of ['dendro', ...modules.map(({ id }) => id)]) {
    writeFileSync(join(folder, `${name}.txt`), notices(name));
  }
  writeJson(join(output, 'tauri.json'), {
    bundle: {
      // `package.mjs` signs, so the key is never within reach of what builds the programs.
      createUpdaterArtifacts: false,
      resources: { '../LICENSE': 'LICENSE.txt', '../release/notices/dendro.txt': 'Notices.txt' },
    },
    ...(publish ? {} : { plugins: { updater: { pubkey: readFileSync(`${trialKey}.pub`, 'utf8').trim() } } }),
  });
  writeJson(join(output, 'plan.json'), { publish, reused });

  const build = modules.map(({ id }) => id).filter((id) => !reused.some((entry) => entry.id === id));
  if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `modules=${JSON.stringify(build)}\n`);
  console.log(`Dendro ${version} · ${publish ? 'publication' : 'essai'} · à construire : ${build.join(', ') || 'aucun module'}`);
});
