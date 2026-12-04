// Generate once. The private key stays OUTSIDE the repository and is never printed.
import { generateKeyPairSync, createPublicKey } from 'node:crypto';
import { mkdirSync, existsSync, readFileSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
const directory = path.join(os.homedir(), '.casual-record');
const privatePath = path.join(directory, 'update-signing-private.pem');
mkdirSync(directory, { recursive: true, mode: 0o700 });
if (!existsSync(privatePath)) {
  if (existsSync(new URL('../src-tauri/update-config.json', import.meta.url))) throw Error('A public update key is already committed. Restore its original private key; do not accidentally rotate signing keys.');
  const { privateKey } = generateKeyPairSync('ed25519');
  writeFileSync(privatePath, privateKey.export({ type: 'pkcs8', format: 'pem' }), { flag: 'wx', mode: 0o600 });
}
const publicKey = createPublicKey(readFileSync(privatePath));
const raw = publicKey.export({ format: 'jwk' }).x;
const config = { repository: 'b1inkie/casual_record', publicKey: Buffer.from(raw, 'base64url').toString('base64') };
const configPath = new URL('../src-tauri/update-config.json', import.meta.url);
if (existsSync(configPath) && JSON.parse(readFileSync(configPath)).publicKey !== config.publicKey) throw Error('Local signing key differs from the committed public key. Refusing to rotate it.');
writeFileSync(new URL('../src-tauri/update-config.json', import.meta.url), JSON.stringify(config, null, 2) + '\n');
console.log('Public update configuration generated. Private key kept outside repository at ~/.casual-record/update-signing-private.pem (back it up; never commit it).');
