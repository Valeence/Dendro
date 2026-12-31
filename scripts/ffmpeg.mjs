// Brings the FFmpeg that Capture ships into `release/`. It was built once, from the sources
// published beside it as its licence requires, and never changes without its hash changing here.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { ffmpegTag, main, output, published, sha256 } from './project.mjs';

const HASH = '65270c1c76792b90381c3d26668a1e0a30fa0cf91428603338843f7fef619dd1';
const address = published(ffmpegTag, 'ffmpeg.exe');
const file = join(output, 'ffmpeg.exe');

await main(async () => {
  if (existsSync(file) && sha256(readFileSync(file)) === HASH) return;
  const response = await fetch(address);
  if (!response.ok) throw Error(`FFmpeg est introuvable (${response.status}) : ${address}`);
  const bytes = Buffer.from(await response.arrayBuffer());
  if (sha256(bytes) !== HASH) throw Error('Le fichier FFmpeg reçu n’est pas celui attendu.');
  mkdirSync(output, { recursive: true });
  writeFileSync(file, bytes);
  console.log(`FFmpeg · ${bytes.length} octets`);
});
