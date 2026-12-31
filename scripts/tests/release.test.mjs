import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { cpSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { isGreater, isVersion, modules, protocol, readVersion, root, versionFiles, writeVersion } from '../project.mjs';

const folder = mkdtempSync(join(tmpdir(), 'dendro-release-'));
after(() => {
  try {
    rmSync(folder, { recursive: true, force: true });
  } catch {
    // Git writes read-only files, which Windows can refuse to delete. This is a temporary folder.
  }
});

const copy = (name) => {
  const target = join(folder, name);
  for (const file of [...versionFiles, 'link/src/lib.rs', 'scripts/release.mjs', 'scripts/project.mjs']) {
    cpSync(join(root, file), join(target, file));
  }
  writeVersion('dendro', '1.0.0', target);
  for (const { id } of modules) writeVersion(id, '1.0.0', target);
  return target;
};

test('only plain versions are accepted, and compared as numbers', () => {
  for (const text of ['1.0.0', '0.1.12', '12.0.3']) assert.ok(isVersion(text), text);
  for (const text of ['1.0', 'v1.0.0', '1.0.0-beta', '01.0.0', '1.0.0.0', '']) assert.ok(!isVersion(text), text);
  assert.ok(isGreater('1.10.0', '1.9.9'));
  assert.ok(isGreater('2.0.0', '1.9.9'));
  assert.ok(!isGreater('1.0.0', '1.0.0'));
  assert.ok(!isGreater('1.0.9', '1.1.0'));
});

test('a version is written everywhere, and only for what it concerns', () => {
  const target = copy('versions');
  writeVersion('dendro', '3.4.5', target);
  assert.equal(readVersion('dendro', target), '3.4.5');
  assert.equal(readVersion('capture', target), '1.0.0');
  writeVersion('capture', '6.7.8', target);
  assert.equal(readVersion('dendro', target), '3.4.5');
  assert.equal(readVersion('capture', target), '6.7.8');

  const lines = (base, file) => readFileSync(join(base, file), 'utf8').split('\n');
  const reference = copy('reference');
  const changed = versionFiles.flatMap((file) => {
    const before = lines(reference, file);
    const count = lines(target, file).filter((line, index) => line !== before[index]).length;
    return count ? [[file, count]] : [];
  });
  assert.deepEqual(Object.fromEntries(changed), {
    'package.json': 1,
    'package-lock.json': 2,
    'src-tauri/Cargo.toml': 1,
    'Cargo.lock': 2,
    'modules/capture/module.json': 1,
    'modules/capture/src-tauri/Cargo.toml': 1,
  });

  const forgotten = join(target, 'src-tauri/Cargo.toml');
  writeFileSync(forgotten, readFileSync(forgotten, 'utf8').replace('3.4.5', '3.4.4'));
  assert.throws(() => readVersion('dendro', target), /Versions différentes/);
});

test('a module is known wherever its name is needed', () => {
  const folders = readdirSync(join(root, 'modules'), { withFileTypes: true }).filter((entry) => entry.isDirectory());
  assert.deepEqual(folders.map(({ name }) => name).sort(), modules.map(({ id }) => id).sort());
  const read = (file) => readFileSync(join(root, file), 'utf8');
  for (const { id } of modules) {
    assert.match(read('Cargo.toml'), new RegExp(`"modules/${id}/src-tauri"`));
    assert.match(read('src-tauri/installer.nsh'), new RegExp(`REMOVE_MODULE_DATA ${id}\\b`));
    assert.match(read('src-tauri/src/store.rs'), new RegExp(`modules/${id}/module\\.json`));
    const { fr, en } = JSON.parse(read(`modules/${id}/module.json`));
    for (const { title } of [fr, en]) assert.ok(read('README.md').includes(`- **${title}**`), title);
    assert.match(read('shared/lib/hub.ts'), new RegExp(`id: '${id}'`));
  }
});

test('a release is checked, committed, tagged and sent, or leaves nothing behind', () => {
  const work = copy('work');
  // An address, so with the slashes of an address on Windows too.
  const remote = `${folder.replaceAll('\\', '/')}/remote/Valeence/Dendro.git`;
  const git = (...args) => execFileSync('git', args, { cwd: work, encoding: 'utf8', stdio: 'pipe' }).trim();
  const release = (...args) => {
    const { status, stdout, stderr } = spawnSync(process.execPath, ['scripts/release.mjs', ...args], {
      cwd: work,
      encoding: 'utf8',
    });
    return { sent: status === 0, text: stdout + stderr };
  };
  git('init', '--quiet', '--bare', '--initial-branch=main', remote);
  git('init', '--quiet', '--initial-branch=main');
  for (const [name, value] of [['user.name', 'Test'], ['user.email', 'test@example.test'], ['core.autocrlf', 'false']]) {
    git('config', name, value);
  }
  git('remote', 'add', 'origin', remote);
  const save = (...push) => {
    git('add', '--all');
    git('commit', '--quiet', '--message', 'Changement');
    if (push.length) git('push', '--quiet', 'origin', 'main');
  };
  save('push');

  // The first release can carry the version already written.
  assert.ok(release('1.0.0', '--yes').sent);
  assert.match(git('ls-remote', '--tags', 'origin'), /v1\.0\.0/);
  assert.match(release('1.0.0', '--yes').text, /existe déjà/);

  const before = git('rev-parse', 'HEAD');
  assert.match(release('1.0.1', '--capture', '1.1.0', '--dry-run').text, /1\.0\.0 → 1\.1\.0/);
  assert.equal(git('rev-parse', 'HEAD'), before);
  assert.ok(release('1.0.1', '--capture', '1.1.0', '--yes').sent);
  assert.equal(git('rev-parse', 'HEAD'), git('rev-parse', 'origin/main'));
  assert.equal(git('rev-parse', 'v1.0.1^{commit}'), git('rev-parse', 'HEAD'));
  assert.equal(readVersion('dendro', work), '1.0.1');
  assert.equal(readVersion('capture', work), '1.1.0');

  // A module must follow when the link changes.
  const link = join(work, 'link/src/lib.rs');
  const next = protocol(work) + 1;
  writeFileSync(link, readFileSync(link, 'utf8').replace(/PROTOCOL: u32 = \d+/, `PROTOCOL: u32 = ${next}`));
  assert.match(release('1.0.2', '--yes').text, /pas enregistrés/);
  save();
  assert.match(release('1.0.2', '--yes').text, /pas identique/);
  git('push', '--quiet', 'origin', 'main');
  assert.match(release('1.0.2', '--yes').text, /protocole/);
  for (const { id } of modules) {
    const manifest = join(work, `modules/${id}/module.json`);
    writeFileSync(manifest, readFileSync(manifest, 'utf8').replace(/"protocol": \d+/, `"protocol": ${next}`));
  }
  save('push');
  assert.match(release('1.0.2', '--yes').text, /Ajoute --capture/);

  const all = modules.flatMap(({ id }) => [`--${id}`, '1.2.0']);
  const start = git('rev-parse', 'HEAD');
  writeFileSync(join(remote, 'hooks/pre-receive'), '#!/bin/sh\nexit 1\n', { mode: 0o755 });
  assert.match(release('1.0.2', ...all, '--yes').text, /tout est revenu comme avant/);
  assert.equal(git('rev-parse', 'HEAD'), start);
  assert.equal(git('status', '--porcelain'), '');
  assert.equal(git('tag', '--list', 'v1.0.2'), '');
});
