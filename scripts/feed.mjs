// The packages of the modules and `modules.json`, which lists them for Dendro.
import { copyFileSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { sign, signedVersion } from './minisign.mjs';
import { emptyFolder, isGreater, packageName, published, tar } from './project.mjs';

/**
 * The entries already published that stay as they are, because the version of their module has
 * not changed. They keep their address and their signature, and nobody is offered them again.
 */
export const unchanged = (manifests, previous) =>
  manifests.flatMap(({ id, version, protocol }) => {
    const entry = previous.find((candidate) => candidate.id === id && candidate.version === version);
    if (!entry) return [];
    if (entry.protocol !== protocol) {
      throw Error(`Le lien avec Dendro a changé depuis ${id} ${version} : ce module doit aussi changer de version.`);
    }
    return [entry];
  });

/**
 * What would go back to an older version if `next` took the place of `current`, both given as the
 * version of Dendro and the entries of the modules. It happens when an old run is started again.
 */
export const setBack = (current, next) =>
  [{ id: 'dendro', version: current.version }, ...current.modules].flatMap(({ id, version }) => {
    const own = id === 'dendro' ? next : next.modules.find((entry) => entry.id === id);
    return own && isGreater(version, own.version) ? [`${id} ${version}`] : [];
  });

/** Makes the package of a module, signs it and returns its entry. `files` maps names to paths. */
export const pack = ({ manifest, files, folder, stage, tag, key }) => {
  const name = packageName(manifest.id, manifest.version);
  const file = join(folder, name);
  const names = Object.keys(files);
  emptyFolder(stage);
  for (const item of names) copyFileSync(files[item], join(stage, item));
  // Without this, macOS adds its own files to the archive.
  tar(['-a', '-c', '-f', file, '-C', stage, ...names], {
    env: { ...process.env, COPYFILE_DISABLE: '1' },
    stdio: 'inherit',
  });
  return {
    ...manifest,
    size: readFileSync(file).length,
    url: published(tag, name),
    signature: sign(file, manifest.version, key),
  };
};

/** Throws unless Dendro would accept to install this package. */
export const check = (entry, file, publicKey) => {
  const bytes = readFileSync(file);
  const refuse = (reason) => {
    throw Error(`${packageName(entry.id, entry.version)} : ${reason}.`);
  };
  if (bytes.length !== entry.size) refuse('la taille annoncée est fausse');
  if (signedVersion(bytes, entry.signature, publicKey) !== entry.version) refuse('la version signée est différente');
  const names = tar(['-t', '-f', file], { encoding: 'utf8' }).trim().split(/\r?\n/);
  for (const name of ['module.json', entry.exe, 'LICENSE.txt', 'Notices.txt']) {
    if (!names.includes(name)) refuse(`${name} manque`);
  }
  const inside = JSON.parse(tar(['-x', '-O', '-f', file, 'module.json'], { encoding: 'utf8' }));
  if (inside.id !== entry.id || inside.version !== entry.version) refuse('module.json annonce autre chose');
};
