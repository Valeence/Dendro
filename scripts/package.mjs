// Runs once the programs are built. Makes `release/assets`, the files of the release, and
// `release/feed`, the same modules for a local trial (see `serve.mjs`). Everything is signed here,
// then checked with the public key that the installed Dendro uses.
import { copyFileSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { check, pack } from './feed.mjs';
import { sign, signedVersion } from './minisign.mjs';
import {
  emptyFolder,
  main,
  modules,
  officialKey,
  output,
  packageName,
  protocol,
  published,
  readJson,
  readVersion,
  root,
  trialKey,
  writeJson,
} from './project.mjs';

const built = join(root, 'target/release');

/** The runtime of Visual C++ is missing on many computers, so the programs must not need it. */
const checkRuntime = (program) => {
  if (readFileSync(program).includes('VCRUNTIME140.dll')) throw Error(`${program} dépend de VCRUNTIME140.dll.`);
};

/** What a release holds about Dendro itself. */
const dendroFiles = ['Dendro-Setup.exe', 'Dendro-Setup.exe.sig', 'latest.json'];

const packDendro = ({ version, tag, key, publicKey, assets }) => {
  checkRuntime(join(built, 'Dendro.exe'));
  const installer = join(assets, 'Dendro-Setup.exe');
  copyFileSync(join(built, `bundle/nsis/Dendro_${version}_x64-setup.exe`), installer);
  const signature = sign(installer, version, key);
  if (signedVersion(readFileSync(installer), signature, publicKey) !== version) {
    throw Error('La version signée de Dendro est différente.');
  }
  writeFileSync(`${installer}.sig`, signature);
  writeJson(join(assets, 'latest.json'), {
    version,
    pub_date: new Date().toISOString(),
    platforms: { 'windows-x86_64': { signature, url: published(tag, 'Dendro-Setup.exe') } },
  });
};

await main(async () => {
  const { publish, tag, hub, reused } = readJson(join(output, 'plan.json'));
  const publicKey = publish ? officialKey() : readFileSync(`${trialKey}.pub`, 'utf8').trim();
  const key = publish ? process.env.TAURI_SIGNING_PRIVATE_KEY : readFileSync(trialKey, 'utf8');
  if (!key) throw Error('Le secret TAURI_SIGNING_PRIVATE_KEY est vide.');
  const version = readVersion('dendro');
  const assets = emptyFolder(join(output, 'assets'));
  const feed = emptyFolder(join(output, 'feed'));

  const entries = modules.map(({ id, extra }) => {
    const kept = reused.find((entry) => entry.id === id);
    const manifest = readJson(join(root, 'modules', id, 'module.json'));
    const name = packageName(id, manifest.version);
    if (kept) {
      copyFileSync(join(output, 'reused', name), join(feed, name));
      return kept;
    }
    checkRuntime(join(built, manifest.exe));
    const files = {
      'module.json': join(root, 'modules', id, 'module.json'),
      [manifest.exe]: join(built, manifest.exe),
      ...Object.fromEntries(extra.map((file) => [file, join(output, file)])),
      'LICENSE.txt': join(root, 'LICENSE'),
      'Notices.txt': join(output, 'notices', `${id}.txt`),
    };
    const entry = pack({ manifest, files, folder: assets, stage: join(output, 'stage'), tag, key });
    copyFileSync(join(assets, name), join(feed, name));
    return entry;
  });
  for (const entry of entries) check(entry, join(feed, packageName(entry.id, entry.version)), publicKey);
  writeJson(join(assets, 'modules.json'), { protocol: protocol(), modules: entries });
  writeJson(join(feed, 'modules.json'), {
    protocol: protocol(),
    modules: entries.map(({ url, ...entry }) => ({ ...entry, file: packageName(entry.id, entry.version) })),
  });

  if (hub) packDendro({ version, tag, key, publicKey, assets });
  else for (const name of dendroFiles) copyFileSync(join(output, 'reused', name), join(assets, name));
  console.log(`${tag} · dendro ${version}, ${entries.map(({ id, version: own }) => `${id} ${own}`).join(', ')}`);
});
