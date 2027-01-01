// Gathers in `release/trial` what someone needs to try this version on their own computer, without
// Node.js: the installer, the modules and `Essayer.cmd`, which brings them together. With `--check`,
// starts it as they would. Only for a trial: what is published does not need it.
import { execFileSync, spawn } from 'node:child_process';
import { copyFileSync, cpSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { emptyFolder, main, output, root } from './project.mjs';

const source = join(root, 'scripts/trial');
const folder = join(output, 'trial');
const inside = join(folder, 'essai');

const gather = () => {
  emptyFolder(folder);
  mkdirSync(inside);
  const windowsLines = (name) => readFileSync(join(source, name), 'utf8').replace(/\r?\n/g, '\r\n');
  writeFileSync(join(folder, 'Essayer.cmd'), windowsLines('Essayer.cmd'));
  // Without this mark, the PowerShell of Windows garbles the accents.
  writeFileSync(join(inside, 'Essayer.ps1'), `﻿${windowsLines('Essayer.ps1')}`);
  cpSync(join(output, 'feed'), inside, { recursive: true });
  copyFileSync(join(output, 'assets/Dendro-Setup.exe'), join(inside, 'Dendro-Setup.exe'));
};

const check = async () => {
  const launcher = spawn('cmd', ['/c', join(folder, 'Essayer.cmd')], { stdio: ['ignore', 'pipe', 'inherit'] });
  try {
    const address = await new Promise((resolve, reject) => {
      let text = '';
      const limit = setTimeout(() => reject(Error(`Essayer.cmd n’a pas ouvert Dendro :\n${text}`)), 120_000);
      launcher.stdout.on('data', (data) => {
        text += data;
        const found = /http:\/\/127\.0\.0\.1:\d+\//.exec(text);
        if (!found) return;
        clearTimeout(limit);
        resolve(found[0]);
      });
      launcher.on('exit', (code) => reject(Error(`Essayer.cmd s’est arrêté (${code}) :\n${text}`)));
    });
    for (const name of readdirSync(join(output, 'feed'))) {
      const response = await fetch(address + name);
      const received = Buffer.from(await response.arrayBuffer());
      if (!response.ok || !received.equals(readFileSync(join(output, 'feed', name)))) throw Error(`${name} est mal transmis.`);
      console.log(`ok  ${name}`);
    }
    execFileSync('taskkill', ['/f', '/im', 'Dendro.exe'], { stdio: 'inherit' });
    await new Promise((resolve, reject) => {
      const limit = setTimeout(() => reject(Error('Essayer.cmd reste ouvert après Dendro.')), 20_000);
      const done = () => (clearTimeout(limit), resolve());
      if (launcher.exitCode !== null) done();
      else launcher.on('exit', done);
    });
    console.log('ok  Essayer.cmd se ferme avec Dendro');
  } finally {
    launcher.kill();
  }
};

await main(async () => {
  if (process.argv.includes('--check')) await check();
  else gather();
});
