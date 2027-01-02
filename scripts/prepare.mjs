// Runs before the programs are built. Writes in `release/` the licences they ship, the
// configuration they are built with and `plan.json`, which tells `modules.mjs` and `package.mjs`
// what is published.
//
// With `--publish`, on GitHub, it also checks the tag and the signing key, and finds the modules
// that have not changed. The tag of Dendro is `v1.3.0`. Another one, such as `components-1.2.1`,
// only brings modules: the Dendro already published is taken again as it is. Without `--publish`, the result is a trial: it carries a key made on the spot,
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
  modulesTag,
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

const checkKey = (version) => {
  // Tried now on a small file, rather than after everything has been built.
  const key = process.env.TAURI_SIGNING_PRIVATE_KEY;
  if (!key) throw Error('Le secret TAURI_SIGNING_PRIVATE_KEY est vide.');
  const file = join(output, 'key-check');
  writeFileSync(file, version);
  signedVersion(readFileSync(file), sign(file, version, key), officialKey());
  rmSync(file);
};

/** The list of the modules, or the description of Dendro, as they are published now. */
const readPublished = async (name) => {
  const response = await fetch(latest(name));
  // Nothing has been published yet.
  if (response.status === 404) return undefined;
  if (!response.ok) throw Error(`La version publiée ne répond pas (${response.status}).`);
  return response.json();
};

const download = async (address) => {
  const response = await fetch(address);
  if (!response.ok) throw Error(`${address} ne répond pas (${response.status}).`);
  return Buffer.from(await response.arrayBuffer());
};

/** Downloads again a package that is published already, to be sure it can still be installed. */
const recover = async (entry, folder) => {
  const file = join(folder, packageName(entry.id, entry.version));
  writeFileSync(file, await download(entry.url));
  check(entry, file, officialKey());
};

/** Downloads again the Dendro that people have, which a release of modules offers unchanged. */
const recoverDendro = async (version, folder) => {
  const description = await readPublished('latest.json');
  if (description?.version !== version) {
    throw Error(`Dendro ${version} n’est pas la version publiée (${description?.version ?? 'aucune'}). Publie-le d’abord.`);
  }
  const { url, signature } = description.platforms['windows-x86_64'];
  const installer = await download(url);
  if (signedVersion(installer, signature, officialKey()) !== version) {
    throw Error('La version signée de Dendro est différente.');
  }
  writeFileSync(join(folder, 'Dendro-Setup.exe'), installer);
  writeFileSync(join(folder, 'Dendro-Setup.exe.sig'), signature);
  writeJson(join(folder, 'latest.json'), description);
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

  const tag = publish ? process.env.GITHUB_REF_NAME : `v${version}`;
  const hub = tag === `v${version}`;
  let reused = [];
  if (publish) {
    checkKey(version);
    const previous = await readPublished('modules.json');
    reused = unchanged(manifests, previous?.modules ?? []);
    const folder = emptyFolder(join(output, 'reused'));
    if (!hub) {
      const expected = modulesTag(manifests.filter(({ id }) => !reused.some((entry) => entry.id === id)));
      if (tag !== expected) throw Error(`Le tag ${tag} ne correspond pas à ce qui reste à publier : v${version} ou ${expected || 'rien'}.`);
      if (previous?.protocol !== protocol()) throw Error('Le lien avec les modules a changé : publie aussi Dendro.');
      await recoverDendro(version, folder);
    }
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
      // `package.mjs` signs afterwards: the steps that build are not given the key.
      createUpdaterArtifacts: false,
      resources: { '../LICENSE': 'LICENSE.txt', '../release/notices/dendro.txt': 'Notices.txt' },
    },
    ...(publish ? {} : { plugins: { updater: { pubkey: readFileSync(`${trialKey}.pub`, 'utf8').trim() } } }),
  });
  writeJson(join(output, 'plan.json'), { publish, tag, hub, reused });
  // Tells the workflow whether Dendro itself has to be built.
  if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `hub=${hub}\n`);

  const build = modules.map(({ id }) => id).filter((id) => !reused.some((entry) => entry.id === id));
  const all = [...(hub ? ['dendro'] : []), ...build];
  console.log(`${tag} · ${publish ? 'publication' : 'essai'} · à construire : ${all.join(', ')}`);
});
