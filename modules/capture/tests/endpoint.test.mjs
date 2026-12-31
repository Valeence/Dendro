import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { apiEndpoint, pairedDevice, transferOptions, validChunkSize, webAddress } from '../src/lib/endpoint.ts';

test('Remote uploads need HTTPS, with no credentials in the settings', () => {
  assert.equal(apiEndpoint('  https://EXAMPLE.com:443/api// '), 'https://example.com/api');
  assert.equal(apiEndpoint('https://api.example.com:8443/v2'), 'https://api.example.com:8443/v2');
  for (const host of ['localhost', '127.0.0.1']) {
    const local = 'http://' + host + ':3001/api';
    assert.equal(apiEndpoint(local), local);
  }
  for (const invalid of [null, 12, 'http://example.org/api', 'http://localhost.example.org', 'http://[::1]:3001',
    '/api', 'file:///local', 'https://name@example.org', 'https://example.org/api?test',
    'https://example.org/#test', '  ', 'https://example.org\\path']) {
    assert.equal(apiEndpoint(invalid), null);
  }
  assert.equal(transferOptions.redirect, 'error');
  assert.equal(transferOptions.credentials, 'omit');
  assert.equal(transferOptions.referrerPolicy, 'no-referrer');
  assert.equal(transferOptions.cache, 'no-store');
  assert.equal(webAddress('file:///test'), null);
  assert.equal(webAddress('https://example.com/?id=123')?.href, 'https://example.com/?id=123');
});

test('A pairing stays tied to the address it was made with', () => {
  const apiBaseUrl = 'https://example.org/api';
  const device = { deviceId: 'demo', publicKey: 'example', apiBaseUrl };
  assert.deepEqual(pairedDevice(device, apiBaseUrl), device);
  assert.deepEqual(pairedDevice({ ...device, deviceId: ' demo ' }, apiBaseUrl), device);
  assert.equal(pairedDevice(device, 'https://other.example.org/api'), null);
  assert.equal(pairedDevice(device, 'https://example.org/other'), null);
  assert.equal(pairedDevice({ ...device, apiBaseUrl: 'http://example.org/api' }, 'http://example.org/api'), null);
  assert.equal(pairedDevice({ ...device, apiBaseUrl: undefined }, apiBaseUrl), null);
  assert.equal(pairedDevice({ ...device, apiBaseUrl: '' }, apiBaseUrl), null);
  assert.equal(pairedDevice({ ...device, deviceId: 3 }, apiBaseUrl), null);
  assert.equal(pairedDevice(null, apiBaseUrl), null);
});

test('A chunk stays within the native limit of 16 MiB', () => {
  for (const n of [1, 8 * 1024 ** 2, 16 * 1024 ** 2]) assert.ok(validChunkSize(n));
  for (const n of [0, -1, 1.5, '2', null, NaN, 16 * 1024 ** 2 + 1]) assert.equal(validChunkSize(n), false);
});
