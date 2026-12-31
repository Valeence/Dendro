import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { texts } from '../src/lib/texts.ts';

const file = (path) => fileURLToPath(new URL(path, import.meta.url));
const shape = (value) =>
  value && typeof value === 'object'
    ? Object.fromEntries(Object.keys(value).sort().map((key) => [key, shape(value[key])]))
    : typeof value;

test('French and English say the same things', () => {
  assert.deepEqual(shape(texts.en), shape(texts.fr));
  assert.ok(!JSON.stringify(texts.fr).includes("'"), 'French uses typographic apostrophes');
});

test('Every problem the program reports has its words', () => {
  const sources = file('../src-tauri/src/');
  const codes = new Set(
    readdirSync(sources)
      .filter((name) => name.endsWith('.rs'))
      .flatMap((name) => [...readFileSync(sources + name, 'utf8').matchAll(
        /(?:Err\(|ok_or\(|\|_\| |b"[a-z]+" => )"([a-z-]+)"/g,
      )])
      .map((match) => match[1]),
  );
  assert.ok(codes.size > 40);
  for (const code of codes) assert.ok(texts.fr.problems[code], code);
});

test('Every library of the WireGuard helper is in the notices', () => {
  const modules = [...readFileSync(file('../wireguard/go.mod'), 'utf8').matchAll(/^(?:require )?\s*(\S+\.\S+\/\S+) v\d/gm)];
  const notices = readFileSync(file('../../../scripts/notices.mjs'), 'utf8');
  const named = [...notices.matchAll(/name: '([^']+)'/g)].flatMap((match) => match[1].split(', '));
  assert.ok(modules.length >= 8);
  for (const [, name] of modules) assert.ok(named.includes(name), name);
});
