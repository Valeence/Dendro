// What the other scripts share: where things are, and how versions are written.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const repository = 'Valeence/Dendro';
export const root = fileURLToPath(new URL('..', import.meta.url));

/** Everything the scripts produce goes there. Git ignores it. */
export const output = join(root, 'release');

/** The key made on the spot for trials, with its public half in `trial.key.pub`. */
export const trialKey = join(output, 'trial.key');

/** The modules published with Dendro, and the files that travel with their program. */
export const modules = [
  { id: 'capture', crate: 'dendro-capture', extra: ['ffmpeg.exe'] },
  { id: 'pc', crate: 'dendro-pc', extra: ['DendroPCSensors.exe'] },
  { id: 'windows', crate: 'dendro-windows', extra: [] },
  { id: 'components', crate: 'dendro-components', extra: [] },
  { id: 'devices', crate: 'dendro-devices', extra: [] },
  { id: 'remote', crate: 'dendro-remote', extra: ['DendroWireGuard.exe'] },
];

/** The release that offers `ffmpeg.exe` and its sources. */
export const ffmpegTag = 'ffmpeg-9.1-win64-1';

export const packageName = (id, version) => `${id}-${version}.zip`;
export const published = (tag, name) => `https://github.com/${repository}/releases/download/${tag}/${name}`;
export const latest = (name) => `https://github.com/${repository}/releases/latest/download/${name}`;

export const readJson = (file) => JSON.parse(readFileSync(file, 'utf8'));
export const writeJson = (file, value) => writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
export const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');

/** The public key of the installed Dendro. */
export const officialKey = () => readJson(join(root, 'src-tauri/tauri.conf.json')).plugins.updater.pubkey;

export const emptyFolder = (folder) => {
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
  return folder;
};

/** Runs the Tauri CLI of the project. Windows cannot start `tauri.cmd` without a shell. */
export const tauri = (args, options) =>
  execFileSync(process.execPath, [join(root, 'node_modules/@tauri-apps/cli/tauri.js'), ...args], options);

/** The tar of Windows writes ZIP files. The one of Git, first in the path on GitHub, does not. */
export const tar = (args, options) =>
  execFileSync(process.platform === 'win32' ? join(process.env.SystemRoot, 'System32/tar.exe') : 'tar', args, options);

/** Runs a script and prints its failure as a sentence. */
export const main = (action) =>
  action().catch((error) => {
    console.error(`\n${error.message}`);
    process.exitCode = 1;
  });

/** The version of the link between Dendro and its modules. */
export const protocol = (folder = root) =>
  Number(/^pub const PROTOCOL: u32 = (\d+);/m.exec(readFileSync(join(folder, 'link/src/lib.rs'), 'utf8'))[1]);

const inCargo = /^version = "([^"]+)"/m;
const inLock = (crate) => new RegExp(`^name = "${crate}"\\r?\\nversion = "([^"]+)"`, 'm');

/** Every place where the version of Dendro or of a module is written. */
const places = {
  dendro: [
    ['package.json', /^ {2}"version": "([^"]+)"/m],
    ['package-lock.json', /^ {2}"version": "([^"]+)"/m],
    ['package-lock.json', /^ {6}"version": "([^"]+)"/m],
    ['src-tauri/Cargo.toml', inCargo],
    ['Cargo.lock', inLock('dendro')],
  ],
};
for (const { id, crate } of modules) {
  places[id] = [
    [`modules/${id}/module.json`, /^ {2}"version": "([^"]+)"/m],
    [`modules/${id}/src-tauri/Cargo.toml`, inCargo],
    ['Cargo.lock', inLock(crate)],
  ];
}

/** The version of Dendro (`dendro`) or of a module, which must be the same everywhere. */
export const readVersion = (name, folder = root) => {
  const found = places[name].map(([file, pattern]) => {
    const version = pattern.exec(readFileSync(join(folder, file), 'utf8'))?.[1];
    if (!version) throw Error(`Version introuvable dans ${file}.`);
    return [file, version];
  });
  if (new Set(found.map(([, version]) => version)).size > 1) {
    throw Error(`Versions différentes :\n${found.map(([file, version]) => `  ${version}  ${file}`).join('\n')}`);
  }
  return found[0][1];
};

/** Writes a version everywhere. */
export const writeVersion = (name, version, folder = root) => {
  for (const [file, pattern] of places[name]) {
    const path = join(folder, file);
    const change = (match, previous) => match.replace(`"${previous}"`, `"${version}"`);
    writeFileSync(path, readFileSync(path, 'utf8').replace(pattern, change));
  }
};

/** The files that hold versions. */
export const versionFiles = [...new Set(Object.values(places).flatMap((list) => list.map(([file]) => file)))];

/** Whether the text is a plain version, such as 1.0.1. */
export const isVersion = (text) => /^(0|[1-9]\d{0,4})(\.(0|[1-9]\d{0,4})){2}$/.test(text);

/** The tag of a release that only brings modules, such as `components-1.2.1`. That of Dendro is `v1.3.0`. */
export const modulesTag = (list) => list.map(({ id, version }) => `${id}-${version}`).join('_');

/** What the tag of a release brings, as `{ id, version }`, with `dendro` for Dendro. Empty for another tag. */
export const readTag = (tag) => {
  if (tag.startsWith('v') && isVersion(tag.slice(1))) return [{ id: 'dendro', version: tag.slice(1) }];
  const list = tag.split('_').map((part) => {
    const at = part.lastIndexOf('-');
    return { id: part.slice(0, at), version: part.slice(at + 1) };
  });
  return list.every(({ id, version }) => modules.some((own) => own.id === id) && isVersion(version)) ? list : [];
};

/** How a release is called, such as « Composants 1.2.1 ». */
export const releaseTitle = (list, folder = root) =>
  list
    .map(({ id, version }) => {
      const title = id === 'dendro' ? 'Dendro' : readJson(join(folder, 'modules', id, 'module.json')).fr.title;
      return `${title} ${version}`;
    })
    .join(', ');

/** Whether the first version is greater than the second. */
export const isGreater = (a, b) => {
  const [left, right] = [a, b].map((version) => version.split('.').map(Number));
  const index = left.findIndex((part, place) => part !== right[place]);
  return index >= 0 && left[index] > right[index];
};
