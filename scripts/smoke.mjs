// Installs the Dendro of `release/assets` as a friend would, then opens it, installs the modules
// of `release/feed`, starts them and uninstalls everything. Only for Windows.
import { execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import { connect } from './page.mjs';
import { main, output, readJson } from './project.mjs';
import { serve } from './serve.mjs';

const { LOCALAPPDATA = '', APPDATA = '', USERPROFILE = '' } = process.env;
const DEBUG_PORT = 9222;
const folder = join(LOCALAPPDATA, 'Dendro');
const data = join(LOCALAPPDATA, 'com.dendrostudios.dendro');
const windowsKey = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion';
const debugKey = 'HKLM:\\Software\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments';
const debugArguments = `--remote-debugging-port=${DEBUG_PORT} --remote-allow-origins=*`;
const { modules } = readJson(join(output, 'feed/modules.json'));
const programs = ['Dendro', ...modules.map(({ exe }) => exe.replace(/\.exe$/, ''))];

const powershell = (script) =>
  execFileSync('powershell', ['-NoProfile', '-NonInteractive', '-Command', `$ProgressPreference = 'SilentlyContinue'; ${script}`], {
    encoding: 'utf8',
  }).trim();

const words = (text) => text.split(/\s+/).filter(Boolean);
const processes = () =>
  words(powershell(`Get-Process ${programs.join(',')} -ErrorAction SilentlyContinue | ForEach-Object Name; exit 0`));
/** The programs with a window on screen. Tauri keeps others that nobody sees, of another class. */
const visible = () =>
  words(powershell(`
    Add-Type -Namespace Smoke -Name User -MemberDefinition '
      [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string type, string title);
      [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
      [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);'
    $window = [IntPtr]::Zero
    while (($window = [Smoke.User]::FindWindowEx([IntPtr]::Zero, $window, 'Tauri Window', [NullString]::Value)) -ne [IntPtr]::Zero) {
      if ([Smoke.User]::IsWindowVisible($window)) {
        $id = 0
        [void][Smoke.User]::GetWindowThreadProcessId($window, [ref]$id)
        (Get-Process -Id $id -ErrorAction SilentlyContinue).Name
      }
    }
    exit 0`));
const startup = () => powershell(`(Get-ItemProperty '${windowsKey}\\Run' -ErrorAction SilentlyContinue).Dendro; exit 0`);

/** Waits for a condition, and returns what it found. */
const until = async (what, seconds, condition) => {
  const limit = Date.now() + seconds * 1000;
  for (;;) {
    const found = await condition();
    if (found) {
      console.log(`ok  ${what}`);
      return found;
    }
    if (Date.now() > limit) throw Error(`Après ${seconds} s, toujours pas : ${what}.`);
    await pause(400);
  }
};

const expect = (what, condition) => {
  if (!condition) throw Error(`Raté : ${what}.`);
  console.log(`ok  ${what}`);
};

/** Kept with the results of the run, to see what the trial saw. A failure here changes nothing. */
const photograph = (name) => {
  mkdirSync(join(output, 'smoke'), { recursive: true });
  try {
    powershell(`Add-Type -AssemblyName System.Windows.Forms, System.Drawing
      $area = [Windows.Forms.SystemInformation]::VirtualScreen
      $image = New-Object Drawing.Bitmap $area.Width, $area.Height
      [Drawing.Graphics]::FromImage($image).CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
      $image.Save('${join(output, 'smoke', `${name}.png`)}')`);
  } catch {
    console.log(`Pas d’image pour ${name}.`);
  }
};

const install = () => {
  execFileSync(join(output, 'assets/Dendro-Setup.exe'), ['/S'], { stdio: 'inherit' });
  for (const file of ['Dendro.exe', 'uninstall.exe', 'LICENSE.txt', 'Notices.txt']) {
    expect(`${file} est installé`, existsSync(join(folder, file)));
  }
};

/**
 * Lets this script talk to the page of Dendro, or takes this right away again. Run as administrator,
 * as on GitHub, WebView2 only obeys this key. Otherwise only the variable of `open` is within reach.
 */
const allowDebug = (on) =>
  powershell(`$ErrorActionPreference = 'SilentlyContinue'
    ${on ? `New-Item -Force '${debugKey}'; Set-ItemProperty '${debugKey}' Dendro.exe '${debugArguments}'` : `Remove-ItemProperty '${debugKey}' Dendro.exe`}
    exit 0`);

const open = async (feed) => {
  const dendro = spawn(join(folder, 'Dendro.exe'), {
    env: {
      ...process.env,
      DENDRO_FEED: feed,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: debugArguments,
    },
    stdio: 'ignore',
  });
  // It stays open near the clock, and must not keep this script from ending after a failure.
  dendro.unref();
  await until('la fenêtre de Dendro est affichée', 60, () => visible().includes('Dendro'));
  const page = await until('la page de Dendro répond', 30, () => connect(DEBUG_PORT, 'http://tauri.localhost'));
  return { dendro, page };
};

const tryModule = async (page, { id, version, exe }) => {
  const program = exe.replace(/\.exe$/, '');
  const entry = async () => {
    const { modules: listed } = await page.invoke('store_state');
    const found = listed.find((candidate) => candidate.id === id);
    if (found?.problem) throw Error(`${id} : ${found.problem}`);
    return found;
  };
  await until(`${id} est proposé`, 30, async () => (await entry())?.latest === version);
  await page.invoke('module_install', { id });
  await until(`${id} ${version} est installé`, 90, async () => {
    const found = await entry();
    return found.installed === version && !found.step;
  });
  await page.invoke('hub_open', { route: id });
  await until(`la fenêtre de ${id} remplace celle de Dendro`, 60, async () => {
    await entry();
    const shown = visible();
    return shown.includes(program) && !shown.includes('Dendro');
  });
  await pause(2000);
  photograph(id);
  await page.invoke('hub_open', { route: 'modules' });
  await until('celle de Dendro revient', 30, () => {
    const shown = visible();
    return shown.includes('Dendro') && !shown.includes(program);
  });
  // A program that ends by itself is reported by Dendro.
  await pause(5000);
  await entry();
  expect(`${id} fonctionne encore`, processes().includes(program));
};

const uninstall = async () => {
  // It copies itself elsewhere and returns at once.
  execFileSync(join(folder, 'uninstall.exe'), ['/S'], { stdio: 'inherit' });
  const gone = {
    'le dossier de Dendro': () => !existsSync(folder),
    'les modules': () => !existsSync(join(data, 'modules')),
    'les programmes en cours': () => !processes().length,
    'le démarrage avec Windows': () => !startup(),
    'la ligne des applications installées': () => powershell(`Test-Path '${windowsKey}\\Uninstall\\Dendro'`) === 'False',
    'les raccourcis': () =>
      !existsSync(join(APPDATA, 'Microsoft/Windows/Start Menu/Programs/Dendro.lnk')) &&
      !existsSync(join(USERPROFILE, 'Desktop/Dendro.lnk')),
  };
  for (const [what, condition] of Object.entries(gone)) await until(`${what} : plus rien`, 60, condition);
  const kept = [LOCALAPPDATA, APPDATA]
    .flatMap((base) => readdirSync(base).filter((name) => name.startsWith('com.dendrostudios.')).map((name) => join(base, name)))
    .flatMap((base) => readdirSync(base, { recursive: true }).map((name) => join(base, name)));
  expect('aucun programme ne reste', !kept.some((name) => /(dendro\w*|ffmpeg)\.exe$/i.test(name)));
  console.log(`Réglages et données conservés : ${kept.length} fichiers et dossiers.`);
};

await main(async () => {
  if (process.platform !== 'win32') throw Error('Cet essai se fait sous Windows.');
  if (existsSync(folder)) throw Error(`Dendro est déjà installé dans ${folder}. Désinstalle-le avant cet essai.`);
  const feed = await serve();
  let page;
  try {
    install();
    allowDebug(true);
    const opened = await open(feed.address);
    page = opened.page;
    photograph('dendro');
    await page.invoke('hub_startup', { on: true });
    await until('Dendro démarre avec Windows', 10, () => startup().includes('Dendro.exe'));
    await page.invoke('store_check');
    for (const module of modules) await tryModule(page, module);
    expect('Dendro fonctionne encore', opened.dendro.exitCode === null);
    page.close();
    await uninstall();
  } catch (error) {
    photograph('echec');
    throw error;
  } finally {
    page?.close();
    allowDebug(false);
    feed.close();
  }
});
