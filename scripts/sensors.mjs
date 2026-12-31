// Makes the sensor reader of My PC in `release/`: a small C# program that carries the libraries of
// LibreHardwareMonitor inside it. Its compiler comes with Windows. Everywhere else, the module is
// still built and tested, and says that this program is missing.
import { execFileSync } from 'node:child_process';
import { copyFileSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { emptyFolder, main, output, root, sha256, tar } from './project.mjs';

const address =
  'https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/releases/download/v0.9.6/LibreHardwareMonitor.zip';
const HASH = '086d9f1b5a99e643edc2cfaaac16051685b551e4c5ac0b32a57c58c0e529c001';

/** What the archive must hold. Nothing else of it is used. */
const libraries = {
  'BlackSharp.Core': 'cafb93afcc8d8a367e21f619673d05c06887d8964867fed1371f02ded1cd3e23',
  DiskInfoToolkit: '1acbf51b3c10c51c986cf43021680d34a2e38d9a5ba652bcfa9a1b5f7fc09800',
  HidSharp: 'd86690efde30ea9179f669320f39148853793b743a98b531afeaf30598e22f54',
  LibreHardwareMonitorLib: '6ebc194316536ba61af5be24508ad9fcbb2ecc685e716c12e787c79530f66bf0',
  'RAMSPDToolkit-NDD': 'b6882354c7c8ec186617e421507743dbfae09c5c1fc24cef76a1d0c0c26651de',
  'System.Buffers': '2d78d770c9cb997199154ae8c018b9f1d1efbc86729f7264dde6dbad2a12cac3',
  'System.Memory': 'd5e8e4866f9cfa66f7765660f84b210198893e55335487afe5ebda342c0e913d',
  'System.Numerics.Vectors': '20c2fa81b8c70d651099d762954f285fd4f942e63b2d7217c145dab8d4b2f4c9',
  'System.Runtime.CompilerServices.Unsafe': '08cbd7278b66f1e68425a82d4b97181a4130d93e3dd91831407aba7212ccdacf',
};

const name = 'DendroPCSensors.exe';
const source = join(root, 'modules/pc/helper');

await main(async () => {
  if (process.platform !== 'win32') throw Error('Le programme des capteurs se construit sous Windows.');
  const response = await fetch(address);
  if (!response.ok) throw Error(`LibreHardwareMonitor est introuvable (${response.status}) : ${address}`);
  const bytes = Buffer.from(await response.arrayBuffer());
  if (sha256(bytes) !== HASH) throw Error('L’archive LibreHardwareMonitor reçue n’est pas celle attendue.');

  const folder = emptyFolder(join(output, 'sensors'));
  writeFileSync(join(folder, 'libraries.zip'), bytes);
  const files = Object.keys(libraries).map((library) => `${library}.dll`);
  tar(['-xf', 'libraries.zip', ...files], { cwd: folder, stdio: 'inherit' });
  for (const [library, hash] of Object.entries(libraries)) {
    if (sha256(readFileSync(join(folder, `${library}.dll`))) !== hash) throw Error(`${library}.dll n’est pas celui attendu.`);
  }

  const compiler = join(process.env.SystemRoot, 'Microsoft.NET/Framework64/v4.0.30319/csc.exe');
  execFileSync(
    compiler,
    [
      ...['/nologo', '/optimize+', '/target:winexe', '/platform:x64', '/utf8output', '/codepage:65001'],
      ...['System.dll', 'System.Core.dll', 'System.Management.dll', 'LibreHardwareMonitorLib.dll'].map((file) => `/r:${file}`),
      ...files.map((file) => `/resource:${file},${file}`),
      `/out:${name}`,
      ...readdirSync(source).filter((file) => file.endsWith('.cs')).map((file) => join(source, file)),
    ],
    { cwd: folder, stdio: 'inherit' },
  );
  copyFileSync(join(folder, name), join(output, name));
  console.log(`Capteurs · ${readFileSync(join(output, name)).length} octets`);
});
