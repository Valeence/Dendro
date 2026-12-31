// Writes the licences of what each program ships. The lists come from what is compiled in, so
// they follow the dependencies. A library without a licence text stops the publication.
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { ffmpegTag, published, readJson, repository, root } from './project.mjs';

/** Packages without the text of their licence, and the package that has the same one. */
const sameText = {
  'alloc-stdlib': 'alloc-no-stdlib',
  'clipboard-win': 'error-code',
  selectors: 'cssparser',
  '@tauri-apps/plugin-global-shortcut': '@tauri-apps/api',
  '@tauri-apps/plugin-opener': '@tauri-apps/api',
};

/** The same, when the text had to be taken from the project itself. It is in `licences/`. */
const ownText = {
  'webview2-com': 'webview2-com.txt',
  'webview2-com-macros': 'webview2-com.txt',
  'webview2-com-sys': 'webview2-com.txt',
  '@tesseract.js-data/eng': 'tesseract-core.txt',
  '@tesseract.js-data/fra': 'tesseract-core.txt',
  delegate: 'apache-2.0.txt',
  pageant: 'apache-2.0.txt',
  russh: 'apache-2.0.txt',
  'russh-cryptovec': 'apache-2.0.txt',
  'russh-util': 'apache-2.0.txt',
};

/** Declared by a dependency for Node.js or for its own build, and absent from the pages. */
const notShipped = ['node-fetch', 'opencollective-postinstall', 'loose-envify'];

const licence = (name) => readFileSync(join(root, 'scripts/licences', name), 'utf8');
const font = (name) => readFileSync(join(root, 'shared/fonts', name), 'utf8');

const common = () => [
  { name: 'Archivo', licence: 'OFL-1.1', texts: [font('OFL-archivo.txt')] },
  { name: 'Martian Mono', licence: 'OFL-1.1', texts: [font('OFL-martian-mono.txt')] },
  { name: 'Microsoft WebView2 SDK', licence: 'BSD-3-Clause', texts: [licence('webview2-sdk.txt')] },
  { name: 'Rust', licence: 'MIT OR Apache-2.0', texts: [licence('rust.txt')] },
];

const programs = {
  dendro: { title: 'DENDRO', crate: 'dendro', pages: ['src', 'shared'], files: common },
  capture: {
    title: 'DENDRO CAPTURE',
    crate: 'dendro-capture',
    // Its text recognition is copied next to the pages rather than imported by them.
    pages: null,
    files: () => [
      ...common(),
      { name: 'Tesseract et ses données', licence: 'Apache-2.0', texts: [licence('tesseract-core.txt')] },
      { name: 'Emscripten (Tesseract)', licence: 'MIT OR NCSA', texts: [licence('emscripten.txt')] },
      // Already inside a file of Tesseract.js, where `package.json` does not show them.
      { name: 'buffer 6.0.3, base64-js 1.5.1, ieee754 1.2.1 (Tesseract.js)', licence: 'MIT, BSD-3-Clause', texts: [licence('tesseract-worker.txt')] },
      { name: 'zlib 1.4 (FFmpeg)', licence: 'Zlib', texts: [licence('zlib.txt')] },
      { name: 'MinGW-w64 11.0.1 (FFmpeg)', licence: 'ZPL-2.1 et autres', texts: [licence('mingw-w64-runtime.txt')] },
    ],
    note: [
      'ffmpeg.exe est FFmpeg 9.1, un programme séparé compilé avec x264 et zlib, sous GPL-3.0-or-later.',
      'ffmpeg.exe is FFmpeg 9.1, a separate program built with x264 and zlib, under GPL-3.0-or-later.',
      `Sources : ${published(ffmpegTag, 'ffmpeg-9.1-sources.tar.gz')}`,
    ],
  },
  pc: {
    title: 'DENDRO MON PC',
    crate: 'dendro-pc',
    pages: ['modules/pc/src', 'shared'],
    files: () => [
      ...common(),
      { name: 'LibreHardwareMonitorLib 0.9.6', licence: 'MPL-2.0', texts: [licence('librehardwaremonitor.txt'), licence('mpl-2.0.txt')] },
      {
        name: 'BlackSharp.Core 1.0.7, DiskInfoToolkit 1.1.2, RAMSPDToolkit-NDD 1.4.2',
        licence: 'MPL-2.0',
        texts: [licence('blacktempel.txt'), licence('mpl-2.0.txt')],
      },
      { name: 'CrystalDiskInfo (DiskInfoToolkit)', licence: 'MIT', texts: [licence('crystaldiskinfo.txt')] },
      { name: 'pci.ids, usb.ids (DiskInfoToolkit)', licence: 'BSD-3-Clause', texts: [licence('hardware-ids.txt')] },
      { name: 'HidSharp 2.6.4', licence: 'Apache-2.0', texts: [licence('hidsharp.txt'), licence('apache-2.0.txt')] },
      {
        name: 'System.Buffers 4.6.1, System.Memory 4.6.3, System.Numerics.Vectors 4.6.1, System.Runtime.CompilerServices.Unsafe 6.1.2',
        licence: 'MIT',
        texts: [licence('dotnet.txt')],
      },
      {
        name: 'PawnIO.Modules 0.2.2 (LibreHardwareMonitorLib)',
        licence: 'LGPL-2.1-or-later, 0BSD',
        texts: [licence('pawnio-modules.txt'), licence('lgpl-2.1.txt')],
      },
    ],
    note: [
      'DendroPCSensors.exe contient les bibliothèques de LibreHardwareMonitor 0.9.6, sans modification.',
      'DendroPCSensors.exe contains the libraries of LibreHardwareMonitor 0.9.6, unmodified.',
      'Le pilote PawnIO n’est pas fourni. / The PawnIO driver is not included.',
      '',
      'Sources :',
      `https://github.com/${repository}/tree/main/modules/pc/helper`,
      'https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/archive/3d331e3370efb858411f19511373eff65a218701.zip',
      'https://github.com/Blacktempel/BlackSharp/archive/c70b735c6cec123ee8a046ac4a0bc6c606f52cf0.zip',
      'https://github.com/Blacktempel/DiskInfoToolkit/archive/25319eae5781e75bcf141e844ceab2afe94d40ea.zip',
      'https://github.com/Blacktempel/RAMSPDToolkit/archive/3b47b960e0830fef344624ad5e389675d5f0a1ce.zip',
      'https://github.com/namazso/PawnIO.Modules/archive/refs/tags/0.2.2.zip',
    ],
  },
  windows: { title: 'DENDRO FENÊTRES', crate: 'dendro-windows', pages: ['modules/windows/src', 'shared'], files: common },
  components: { title: 'DENDRO COMPOSANTS', crate: 'dendro-components', pages: ['modules/components/src', 'shared'], files: common },
  devices: { title: 'DENDRO PÉRIPHÉRIQUES', crate: 'dendro-devices', pages: ['modules/devices/src', 'shared'], files: common },
  remote: {
    title: 'DENDRO ACCÈS DISTANT',
    crate: 'dendro-remote',
    pages: ['modules/remote/src', 'shared'],
    files: () => [
      ...common(),
      // In `DendroWireGuard.exe`. A test compares them with its `go.mod`.
      { name: 'Go, golang.org/x/crypto, golang.org/x/net, golang.org/x/sys, golang.org/x/time', licence: 'BSD-3-Clause', texts: [licence('go.txt')] },
      { name: 'golang.zx2c4.com/wireguard, golang.zx2c4.com/wintun', licence: 'MIT', texts: [licence('wireguard-go.txt')] },
      { name: 'gvisor.dev/gvisor', licence: 'Apache-2.0 et MIT', texts: [licence('gvisor.txt')] },
      { name: 'github.com/google/btree', licence: 'Apache-2.0', texts: [licence('apache-2.0.txt')] },
    ],
  },
};

const licenceTexts = (folder, name, terms) => {
  if (ownText[name]) return [licence(ownText[name])];
  const files = readdirSync(folder, { withFileTypes: true })
    .filter((entry) => entry.isFile() && /^(licen[cs]e|copying|notice|copyright|unlicense)([._-].*)?$/i.test(entry.name))
    .map((entry) => entry.name)
    .filter((file) => !/\.(rs|js|json|html|spdx)$/i.test(file));
  // Offered under several licences, the MIT is enough when it has its own file.
  const mit = / AND /.test(terms) ? undefined : files.find((file) => /[-_.]mit/i.test(file));
  return (mit ? [mit] : files).map((file) => readFileSync(join(folder, file), 'utf8'));
};

/** The libraries compiled into a program for Windows, macros included. */
const rustLibraries = (crate) => {
  const metadata = JSON.parse(
    execFileSync('cargo', ['metadata', '--locked', '--format-version', '1', '--filter-platform', 'x86_64-pc-windows-msvc'], {
      cwd: root,
      encoding: 'utf8',
      maxBuffer: 1 << 28,
      stdio: ['ignore', 'pipe', 'inherit'],
    }),
  );
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const packages = new Map(metadata.packages.map((item) => [item.id, item]));
  const found = new Set();
  const visit = (id) => {
    if (found.has(id)) return;
    found.add(id);
    // Tests and build scripts are not in the program.
    for (const { pkg, dep_kinds } of nodes.get(id).deps) if (dep_kinds.some(({ kind }) => kind === null)) visit(pkg);
  };
  visit(metadata.packages.find(({ name, source }) => name === crate && !source).id);
  return [...found]
    .map((id) => packages.get(id))
    .filter(({ source }) => source)
    .map(({ name, version, license, manifest_path }) => ({ name, version, licence: license, folder: dirname(manifest_path) }));
};

/** The packages imported by the pages in these folders, or all of them, and what they depend on. */
const pageLibraries = (folders) => {
  const direct = Object.keys(readJson(join(root, 'package.json')).dependencies);
  const code = (folders ?? [])
    .flatMap((folder) => readdirSync(join(root, folder), { recursive: true }).map((file) => join(root, folder, file)))
    .filter((file) => /\.tsx?$/.test(file))
    .map((file) => readFileSync(file, 'utf8'))
    .join('\n');
  const found = new Map();
  const visit = (name) => {
    if (found.has(name) || notShipped.includes(name)) return;
    const folder = join(root, 'node_modules', name);
    const { version, license, dependencies = {} } = readJson(join(folder, 'package.json'));
    found.set(name, { name, version, licence: license, folder });
    Object.keys(dependencies).forEach(visit);
  };
  direct.filter((name) => !folders || new RegExp(`from '${name}['/]`).test(code)).forEach(visit);
  return [...found.values()];
};

const byName = (a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0);
const label = ({ name, version }) => (version ? `${name} ${version}` : name);

/** The text of `Notices.txt` for `dendro` or for a module. */
export const notices = (program) => {
  const { title, crate, pages, files, note = [] } = programs[program];
  const libraries = [...rustLibraries(crate), ...pageLibraries(pages)].sort(byName);
  const folders = new Map(libraries.map(({ name, folder }) => [name, folder]));
  const missing = [];
  // The same text often comes with many libraries: it is written once.
  const texts = new Map();
  const items = [
    ...files(),
    ...libraries.map((library) => {
      const folder = folders.get(sameText[library.name]) ?? library.folder;
      return { ...library, texts: licenceTexts(folder, library.name, library.licence) };
    }),
  ];
  for (const item of items) {
    if (!item.texts.length) missing.push(label(item));
    for (const text of item.texts) {
      const clean = text.replace(/^﻿/, '').replace(/[ \t]*\r?\n/g, '\n').trim();
      const key = clean.replace(/\s+/g, ' ');
      if (!texts.has(key)) texts.set(key, { clean, names: new Set() });
      texts.get(key).names.add(label(item));
    }
  }
  if (missing.length) throw Error(`Licence introuvable pour : ${missing.join(', ')}. Voir scripts/notices.mjs.`);

  const line = '-'.repeat(80);
  const sources = libraries.filter(({ licence: terms }) => /MPL/.test(terms));
  return [
    `${title} · LICENCES DES COMPOSANTS / THIRD-PARTY LICENCES`,
    '',
    'Ce programme est sous GPL-3.0-only, voir LICENSE.txt. Les composants ci-dessous gardent leur licence.',
    'This program is under GPL-3.0-only, see LICENSE.txt. The components below keep their own licence.',
    `https://github.com/${repository}`,
    ...(note.length ? ['', ...note] : []),
    '',
    'Sources des bibliothèques sous MPL-2.0 / Sources of the MPL-2.0 libraries',
    ...sources.map(({ name, version }) => `https://crates.io/crates/${name}/${version}`),
    '',
    line,
    ...items.map((item) => `${label(item)} · ${item.licence}`),
    ...[...texts.values()].flatMap(({ clean, names }) => ['', line, [...names].join(', '), '', clean]),
    '',
  ].join('\n');
};
