// Signatures as Dendro checks them before installing anything. The private key is only given to
// the Tauri CLI. Checking is done here, with the public key, so nothing is published by mistake
// with another key.
import { createHash, createPublicKey, verify } from 'node:crypto';
import { readFileSync, rmSync } from 'node:fs';
import { tauri } from './project.mjs';

/** Signs a file and returns the text that Tauri writes beside it. */
export const sign = (file, version, key) => {
  tauri(['signer', 'sign', '--app-version', version, file], {
    env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY: key, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '' },
    stdio: ['ignore', 'ignore', 'inherit'],
  });
  const written = `${file}.sig`;
  const signature = readFileSync(written, 'utf8').trim();
  rmSync(written);
  return signature;
};

const lines = (text) => Buffer.from(text, 'base64').toString('utf8').split('\n');

const isSignedBy = (key, message, signature) =>
  verify(
    null,
    message,
    createPublicKey({ key: { kty: 'OKP', crv: 'Ed25519', x: key.toString('base64url') }, format: 'jwk' }),
    signature,
  );

/** Returns the version written in a signature, or throws when it was not made for these bytes. */
export const signedVersion = (bytes, signature, publicKey) => {
  // Two letters for the algorithm, eight bytes to tell keys apart, then the key.
  const key = Buffer.from(lines(publicKey)[1] ?? '', 'base64');
  const [, encoded = '', trusted = '', global = ''] = lines(signature);
  const own = Buffer.from(encoded, 'base64');
  const comment = trusted.trimEnd().replace(/^trusted comment: /, '');
  const sound =
    key.length === 42 &&
    own.length === 74 &&
    own.toString('latin1', 0, 2) === 'ED' &&
    own.subarray(2, 10).equals(key.subarray(2, 10)) &&
    isSignedBy(key.subarray(10), createHash('blake2b512').update(bytes).digest(), own.subarray(10)) &&
    isSignedBy(key.subarray(10), Buffer.concat([own.subarray(10), Buffer.from(comment)]), Buffer.from(global, 'base64'));
  if (!sound) throw Error('La signature ne correspond pas à la clé publique de Dendro.');
  return /(?:^|\t)version:([^\t]+)/.exec(comment)?.[1];
};
