import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { en } from '../src/lib/locales/en.ts';
import { fr } from '../src/lib/locales/fr.ts';
import { searchLibrary } from '../src/lib/search.ts';

const DAY = 86_400_000;
const capture = (id, age, more = {}) => ({ id, capturedAt: new Date(Date.now() - age * DAY).toISOString(), ...more });
const library = [
  capture('now', 0, { appName: 'Notes', ocrText: 'Ouvrir l’église à midi' }),
  capture('old', 40, { appName: 'Photos', ocrText: 'Rien de particulier' }),
];
const found = (query) => searchLibrary(library, query, 'all').map((hit) => hit.item.id);

test('The "today" hints of the library page find the captures of the day', () => {
  for (const hint of [en['library.hint.today'], fr['library.hint.today'], "aujourd'hui"]) {
    assert.deepEqual(found(hint), ['now'], hint);
  }
});

test('Searching ignores accents, case and the kind of apostrophe', () => {
  for (const query of ["l'eglise", 'L’Église', '"ouvrir l\'église"']) assert.deepEqual(found(query), ['now'], query);
  assert.equal(searchLibrary(library, "l'eglise", 'all')[0].snippet.match, 'l’église');
});
