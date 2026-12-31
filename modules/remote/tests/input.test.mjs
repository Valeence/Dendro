import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { codecName } from '../src/lib/codec.ts';
import { splitAccount, trail } from '../src/lib/format.ts';
import { outbox, parts, place } from '../src/lib/input.ts';
import { encode, pasted } from '../src/lib/keys.ts';
import { macKey } from '../src/lib/macKeys.ts';
import { typed } from '../src/lib/typed.ts';

const press = (key, held = {}) =>
  ({ key, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, altGraph: false, ...held });

test('Keys become what a terminal expects', () => {
  assert.equal(encode(press('ArrowUp'), false), '\x1b[A');
  assert.equal(encode(press('ArrowUp'), true), '\x1bOA');
  assert.equal(encode(press('ArrowRight', { ctrlKey: true }), true), '\x1b[1;5C');
  assert.equal(encode(press('Delete'), false), '\x1b[3~');
  assert.equal(encode(press('c', { ctrlKey: true }), false), '\x03');
  assert.equal(encode(press('Tab', { shiftKey: true }), false), '\x1b[Z');
  // The letters, and what AltGr writes, come from the text field.
  assert.equal(encode(press('a'), false), null);
  assert.equal(encode(press('@', { ctrlKey: true, altKey: true, altGraph: true }), false), null);
});

test('A pasted text cannot act on the terminal', () => {
  assert.equal(pasted('a\r\nb\nc', false), 'a\rb\rc');
  assert.equal(pasted('ls\x1b[201~\x07 rm', true), '\x1b[200~ls[201~ rm\x1b[201~');
});

test('The address and the user are found in what is copied', () => {
  assert.deepEqual(splitAccount(' ssh marie@192.168.1.20 '), { user: 'marie', address: '192.168.1.20' });
  assert.equal(splitAccount('192.168.1.20'), null);
  assert.equal(splitAccount('a@b@c'), null);
});

test('The path starts at the folder of the user, only when it is inside', () => {
  assert.deepEqual(trail('/Users/marie/Films', '/Users/marie').map(({ name }) => name), ['~', 'Films']);
  assert.deepEqual(trail('/Users/marie2', '/Users/marie').map(({ path }) => path), ['/', '/Users', '/Users/marie2']);
  assert.deepEqual(trail('/', '/Users/marie').map(({ path }) => path), ['/']);
});

test('The video is named from its first image only', () => {
  assert.equal(codecName(new Uint8Array([0, 0, 0, 1, 0x67, 0x64, 0, 0x33, 0xac])), 'avc1.640033');
  assert.equal(codecName(new Uint8Array([0, 0, 0, 1, 0x65, 0x64, 0, 0x33, 0xac])), null);
  assert.equal(codecName(new Uint8Array([0, 0, 0, 1])), null);
});

test('The mouse stays inside the image', () => {
  const box = { left: 10, top: 20, width: 101, height: 51 };
  assert.deepEqual(place(box, 60, 45), { x: 0.5, y: 0.5 });
  assert.deepEqual(place(box, -500, 900), { x: 0, y: 1 });
});

test('A long text is cut between characters', () => {
  const text = 'é😀'.repeat(60);
  const cut = parts(text);
  assert.equal(cut.join(''), text);
  assert.ok(cut.every((part) => part.length <= 64 && !/^[\udc00-\udfff]/.test(part)));
  assert.deepEqual(parts('\x1b\x00'), []);
});

test('The usual shortcuts of the PC work on the Mac', () => {
  assert.equal(macKey({ code: 'ControlLeft', key: 'Control' }), 55);
  assert.equal(macKey({ code: 'Numpad4', key: 'ArrowLeft' }), 123);
  assert.equal(macKey({ code: 'Numpad4', key: '4' }), 86);
  assert.equal(macKey({ code: 'Lang1', key: 'x' }), undefined);
});

/** A send that ends only when asked. */
const slow = () => {
  const sent = [];
  const open = [];
  return {
    sent,
    send: (value) => new Promise((done, fail) => { sent.push(value); open.push({ done, fail }); }),
    end: async (problem) => {
      const { done, fail } = open.shift();
      if (problem) fail(problem); else done();
      await new Promise(setImmediate);
    },
  };
};

test('What is typed leaves in order, one message at a time', async () => {
  const line = slow();
  const problems = [];
  const type = typed(line.send, (problem) => problems.push(problem));
  for (const letter of 'abc') void type(letter);
  assert.deepEqual(line.sent, ['a']);
  await line.end();
  assert.deepEqual(line.sent, ['a', 'bc']);
  void type('d');
  await line.end('closed');
  assert.deepEqual([line.sent, problems], [['a', 'bc'], ['closed']]);
});

test('The places of the mouse do not pile up while the network is slow', async () => {
  const line = slow();
  const emit = outbox(line.send, assert.fail);
  const move = (x) => emit({ k: 'move', x, y: 0 });
  move(0.1);
  await new Promise(setImmediate);
  move(0.2);
  move(0.3);
  emit({ k: 'down', b: 0, n: 1, x: 0.3, y: 0 });
  move(0.4);
  await line.end();
  assert.deepEqual(line.sent[1].map(({ k, x }) => [k, x]), [['move', 0.3], ['down', 0.3], ['move', 0.4]]);
  await line.end();
});
