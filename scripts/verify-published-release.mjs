// Re-download all three formal release assets and verify the same signed ZIP
// delivered to users. Never trust draft attachment URLs or upload-only checks.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash, createPublicKey, verify } from 'node:crypto';
const tag = process.argv[2];
const version = JSON.parse(readFileSync('package.json')).version;
assert.equal(tag, `v${version}`, 'Pass the exact release tag to verify');
const config = JSON.parse(readFileSync('src-tauri/update-config.json'));
assert.equal(config.repository, 'b1inkie/casual_record');
const credential = spawnSync('git', ['-c', 'credential.interactive=never', 'credential', 'fill'], { input: 'protocol=https\nhost=github.com\n\n', encoding: 'utf8', windowsHide: true, env: { ...process.env, GIT_TERMINAL_PROMPT: '0' } });
const token = credential.stdout.split('\n').find(line => line.startsWith('password='))?.slice(9).trim();
assert(token, 'GitHub credential unavailable');
const headers = { Authorization: `Bearer ${token}`, Accept: 'application/vnd.github+json', 'User-Agent': 'CasualRecord-release-verification' };
const base = `https://api.github.com/repos/${config.repository}`;
async function get(url, bytes = false) {
  const response = await fetch(url, { headers: { ...headers, Accept: bytes ? 'application/octet-stream' : headers.Accept }, signal: AbortSignal.timeout(120000) });
  assert(response.ok, `GitHub ${response.status}: ${new URL(url).pathname}`);
  return bytes ? Buffer.from(await response.arrayBuffer()) : response.json();
}
const release = await get(`${base}/releases/tags/${tag}`);
const latest = await get(`${base}/releases/latest`);
assert(!release.draft && !release.prerelease && latest.tag_name === tag, 'Expected latest stable release');
const local = JSON.parse(readFileSync(`release/qa/local-${tag}-release-result.json`));
assert.equal(release.target_commitish === 'main' ? local.commit : release.target_commitish, local.commit);
const names = ['CasualRecord-portable-x64.zip', 'update.json', 'update.json.sig'];
assert.equal(release.assets.length, names.length);
assert(release.assets.every(asset => names.includes(asset.name) && asset.state === 'uploaded'));
const files = await Promise.all(names.map(async name => {
  const asset = release.assets.find(item => item.name === name);
  assert(asset.browser_download_url.includes(`/download/${tag}/`), 'Unfinalized download URL');
  const bytes = await get(asset.url, true);
  const digest = `sha256:${createHash('sha256').update(bytes).digest('hex')}`;
  assert.equal(bytes.length, asset.size); if (asset.digest) assert.equal(asset.digest, digest);
  return { asset, bytes, digest };
}));
const publicKey = createPublicKey({ format: 'jwk', key: { kty: 'OKP', crv: 'Ed25519', x: Buffer.from(config.publicKey, 'base64').toString('base64url') } });
assert(verify(null, files[1].bytes, publicKey, Buffer.from(files[2].bytes.toString().trim(), 'base64')), 'Downloaded signature invalid');
const manifest = JSON.parse(files[1].bytes);
assert.equal(manifest.version, version);
assert.equal(manifest.url, files[0].asset.browser_download_url);
assert.equal(manifest.size, files[0].bytes.length);
assert.equal(`sha256:${manifest.sha256}`, files[0].digest);
assert.equal(manifest.sha256, createHash('sha256').update(readFileSync('release/CasualRecord-portable-x64.zip')).digest('hex'));
const result = { passed: true, url: release.html_url, tag, build: 'local', latest: true, signature: 'verified after re-download', assets: files.map(file => ({ name: file.asset.name, bytes: file.asset.size, url: file.asset.browser_download_url, digest: file.digest })) };
writeFileSync(`release/qa/local-${tag}-published-verified.json`, JSON.stringify(result, null, 2));
console.log(JSON.stringify(result, null, 2));
