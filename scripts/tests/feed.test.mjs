import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { check, pack, setBack, unchanged } from '../feed.mjs';
import { sign, signedVersion } from '../minisign.mjs';
import { tauri } from '../project.mjs';

const folder = mkdtempSync(join(tmpdir(), 'dendro-feed-'));
after(() => rmSync(folder, { recursive: true, force: true }));

const makeKey = (name) => {
  const file = join(folder, name);
  tauri(['signer', 'generate', '--ci', '-w', file], { stdio: 'ignore' });
  return { secret: readFileSync(file, 'utf8'), open: readFileSync(`${file}.pub`, 'utf8').trim() };
};
const key = makeKey('one.key');
const manifest = { id: 'capture', version: '1.2.0', protocol: 1, exe: 'DendroCapture.exe', fr: { title: 'Capture' } };

const source = (name, content) => {
  const file = join(folder, name);
  writeFileSync(file, content);
  return file;
};

const make = (inside = manifest) =>
  pack({
    manifest,
    files: {
      'module.json': source('source.json', JSON.stringify(inside)),
      'DendroCapture.exe': source('source.exe', Buffer.alloc(200_000, 'program')),
      'LICENSE.txt': source('licence', 'GPL'),
      'Notices.txt': source('notices', 'texte accentué'),
    },
    folder,
    stage: join(folder, 'stage'),
    tag: 'v3.0.0',
    key: key.secret,
  });
const file = join(folder, 'capture-1.2.0.zip');

test('a signature is only valid for its file and its key', () => {
  const target = source('target.bin', 'bytes');
  const signature = sign(target, '1.2.3', key.secret);
  assert.equal(signedVersion(Buffer.from('bytes'), signature, key.open), '1.2.3');
  assert.throws(() => signedVersion(Buffer.from('byteS'), signature, key.open));
  assert.throws(() => signedVersion(Buffer.from('bytes'), signature, makeKey('two.key').open));
  // The version is signed too, so it cannot be raised to make an old file look new.
  const text = Buffer.from(signature, 'base64').toString('utf8');
  const raised = Buffer.from(text.replace('version:1.2.3', 'version:9.0.0')).toString('base64');
  assert.throws(() => signedVersion(Buffer.from('bytes'), raised, key.open));
  for (const broken of ['', 'bm90IGEgc2lnbmF0dXJl']) {
    assert.throws(() => signedVersion(Buffer.from('bytes'), broken, key.open));
  }
});

test('a package holds its files at its root and is described by its entry', () => {
  const entry = make();
  const bytes = readFileSync(file);
  assert.equal(bytes.toString('latin1', 0, 2), 'PK');
  assert.ok(bytes.length < 50_000, 'the package is compressed');
  assert.equal(entry.size, bytes.length);
  assert.equal(entry.url, 'https://github.com/Valeence/Dendro/releases/download/v3.0.0/capture-1.2.0.zip');
  assert.deepEqual(entry.fr, manifest.fr);
  check(entry, file, key.open);
});

test('a package that Dendro would refuse is refused here', () => {
  const entry = make();
  assert.throws(() => check({ ...entry, size: entry.size + 1 }, file, key.open), /taille/);
  assert.throws(() => check({ ...entry, version: '1.3.0' }, file, key.open), /version signée/);
  assert.throws(() => check({ ...entry, exe: 'Other.exe' }, file, key.open), /Other\.exe manque/);
  assert.throws(() => check(entry, file, makeKey('three.key').open), /clé publique/);
  assert.throws(() => check(make({ ...manifest, version: '1.1.0' }), file, key.open), /module\.json/);
});

test('a module keeps its entry until its version changes', () => {
  const entry = { ...manifest, size: 1, url: 'https://example.test/v1/capture.zip', signature: 's' };
  const other = { ...entry, id: 'other' };
  assert.deepEqual(unchanged([manifest], [other, entry]), [entry]);
  assert.deepEqual(unchanged([{ ...manifest, version: '1.2.1' }], [entry]), []);
  assert.deepEqual(unchanged([manifest], []), []);
  assert.throws(() => unchanged([{ ...manifest, protocol: 2 }], [entry]), /changer de version/);
});

test('a release never goes back to an older version', () => {
  const current = { version: '1.3.0', modules: [{ id: 'pc', version: '1.0.9' }, { id: 'capture', version: '1.0.1' }] };
  const next = (version, pc) => ({ version, modules: [{ id: 'pc', version: pc }, { id: 'capture', version: '1.0.1' }] });
  assert.deepEqual(setBack(current, next('1.3.0', '1.0.10')), []);
  assert.deepEqual(setBack(current, next('1.4.0', '1.0.8')), ['pc 1.0.9']);
  assert.deepEqual(setBack(current, next('1.2.0', '1.0.9')), ['dendro 1.3.0']);
});
