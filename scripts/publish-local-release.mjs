// Publish the explicitly requested, locally built portable ZIP. No cloud rebuild,
// credential logging, private-key files, or overwriting published versions.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash, createPublicKey, verify } from 'node:crypto';
import path from 'node:path';
import os from 'node:os';
const tag = process.argv[2];
const version = JSON.parse(readFileSync('package.json')).version;
assert.equal(tag, `v${version}`, 'Pass the exact authorized version tag');
assert(/^v\d+\.\d+\.\d+$/.test(tag), 'Stable tag required');
const git = (...args) => {
  const result = spawnSync('git', args, { encoding: 'utf8', windowsHide: true });
  assert.equal(result.status, 0, `git ${args[0]} failed`); return result.stdout.trim();
};
const commit = git('rev-parse', 'HEAD');
assert.equal(commit, git('rev-parse', `${tag}^{}`), 'Tag must refer to the tested source commit');
assert.equal(git('status', '--porcelain'), '', 'Commit all release inputs first');
const repo = JSON.parse(readFileSync('src-tauri/update-config.json')).repository;
assert.equal(repo, 'b1inkie/casual_record');
const zip = 'release/CasualRecord-portable-x64.zip';
const exe = 'src-tauri/target/release/casual-record.exe';
const check = spawnSync('powershell.exe', ['-NoProfile', '-Command', `
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$version=(Get-Item '${exe}').VersionInfo.ProductVersion
if($version -ne '${version}'){throw "Built executable version mismatch: $version"}
$z=[IO.Compression.ZipFile]::OpenRead((Resolve-Path '${zip}'))
try {
 $items=@()
 foreach($e in $z.Entries) {
  if(!$e.Name){continue}
  $n=$e.FullName.Replace('\\','/')
  if($n -notin @('CasualRecord-portable-x64/CasualRecord.exe','CasualRecord-portable-x64/README.txt')){throw 'Unexpected ZIP entry'}
  if($e.Length -gt 134217728){throw 'Oversized entry'}
  $s=$e.Open();$m=New-Object IO.MemoryStream
  try {$s.CopyTo($m);$b=$m.ToArray();$sha=[Security.Cryptography.SHA256]::Create();try{$hash=[BitConverter]::ToString($sha.ComputeHash($b)).Replace('-','').ToLower()}finally{$sha.Dispose()};$items+=@{name=$n;sha256=$hash;bytes=$b.Length}}
  finally {$s.Dispose();$m.Dispose()}
 }
 if($items.Count -ne 2){throw 'Wrong ZIP entry count'}
 $items|ConvertTo-Json -Compress
} finally {$z.Dispose()}
`], { encoding: 'utf8', windowsHide: true });
assert.equal(check.status, 0, `Portable ZIP validation failed: ${check.stderr}`);
const entries = JSON.parse(check.stdout);
const binary = readFileSync(exe), exeHash = createHash('sha256').update(binary).digest('hex');
assert.equal(binary.subarray(0, 2).toString(), 'MZ');
assert.equal(binary.readUInt16LE(binary.readUInt32LE(60) + 4), 0x8664, 'Expected x64 PE');
assert.equal(entries.find(entry => entry.name.endsWith('/CasualRecord.exe'))?.sha256, exeHash);
const changelog = readFileSync('CHANGELOG.md', 'utf8');
const section = changelog.split(`## ${version}\n`)[1]?.split(/\n## /)[0]?.trim();
assert(section, 'Current release notes missing');
writeFileSync('release/RELEASE-NOTES.md', section + '\n');
const keyText = readFileSync(path.join(os.homedir(), '.casual-record/update-signing-private.pem'), 'utf8');
const signed = spawnSync(process.execPath, ['scripts/create-update-manifest.mjs', '--zip', zip, '--out', 'release', '--notes', 'release/RELEASE-NOTES.md'], { encoding: 'utf8', windowsHide: true, env: { ...process.env, CASUAL_RECORD_UPDATE_PRIVATE_KEY: keyText } });
assert.equal(signed.status, 0, 'Update manifest signing failed'); console.log(signed.stdout.trim());
const raw = readFileSync('release/update.json'), signature = readFileSync('release/update.json.sig', 'utf8').trim();
const config = JSON.parse(readFileSync('src-tauri/update-config.json'));
const publicKey = createPublicKey({ format: 'jwk', key: { kty: 'OKP', crv: 'Ed25519', x: Buffer.from(config.publicKey, 'base64').toString('base64url') } });
assert(verify(null, raw, publicKey, Buffer.from(signature, 'base64')), 'Signature self-check failed');
const manifest = JSON.parse(raw), zipBytes = readFileSync(zip);
assert.equal(manifest.version, version);
assert.equal(manifest.size, zipBytes.length);
assert.equal(manifest.sha256, createHash('sha256').update(zipBytes).digest('hex'));
const credential = spawnSync('git', ['-c', 'credential.interactive=never', 'credential', 'fill'], { input: 'protocol=https\nhost=github.com\n\n', encoding: 'utf8', windowsHide: true, env: { ...process.env, GIT_TERMINAL_PROMPT: '0' } });
const token = credential.stdout.split('\n').find(line => line.startsWith('password='))?.slice(9).trim();
assert(token, 'GitHub credential unavailable');
const headers = { Authorization: `Bearer ${token}`, Accept: 'application/vnd.github+json', 'User-Agent': 'CasualRecord-local-release', 'X-GitHub-Api-Version': '2022-11-28' };
const base = `https://api.github.com/repos/${repo}`;
async function request(url, options = {}) {
  const response = await fetch(url, { ...options, headers: { ...headers, ...options.headers }, signal: AbortSignal.timeout(180000) });
  assert(response.ok, `GitHub ${response.status}: ${new URL(url).pathname}`);
  return response.status === 204 ? null : response.json();
}
const existing = await fetch(`${base}/releases/tags/${tag}`, { headers, signal: AbortSignal.timeout(30000) });
assert.equal(existing.status, 404, 'Release already exists; never replace it');
// Local builds are the default. Stop this tag's redundant cloud job before upload.
for (let attempt = 0; attempt < 30; attempt++) {
  const runs = await request(`${base}/actions/workflows/release.yml/runs?per_page=20`);
  const active = runs.workflow_runs.filter(run => run.head_branch === tag && run.status !== 'completed');
  if (!active.length) break;
  for (const run of active) {
    if (attempt === 0 || attempt % 5 === 0) {
      const cancel = await fetch(`${base}/actions/runs/${run.id}/cancel`, { method: 'POST', headers, signal: AbortSignal.timeout(30000) });
      assert(cancel.ok || cancel.status === 409, `Cloud cancellation failed: ${cancel.status}`);
      console.log(`Cancelled duplicate cloud run ${run.id}`);
    }
  }
  assert(attempt < 29, 'Cloud run did not stop; refusing to race publication');
  await new Promise(resolve => setTimeout(resolve, 2000));
}
const release = await request(`${base}/releases`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ tag_name: tag, name: `轻录 ${tag}`, body: section, draft: true, prerelease: false }) });
console.log(`Created draft ${release.id}`);
const assets = [];
for (const [file, type] of [[zip, 'application/zip'], ['release/update.json', 'application/json'], ['release/update.json.sig', 'text/plain']]) {
  const bytes = readFileSync(file), name = path.basename(file);
  const asset = await request(`https://uploads.github.com/repos/${repo}/releases/${release.id}/assets?name=${encodeURIComponent(name)}`, { method: 'POST', headers: { 'Content-Type': type }, body: bytes });
  const digest = `sha256:${createHash('sha256').update(bytes).digest('hex')}`;
  assert.equal(asset.size, bytes.length); if (asset.digest) assert.equal(asset.digest, digest);
  assets.push({ name, bytes: asset.size, digest }); console.log(`Uploaded ${name}: ${bytes.length} bytes`);
}
const uploaded = await request(`${base}/releases/${release.id}/assets`);
assert.equal(uploaded.length, 3);
assert(uploaded.every(asset => ['CasualRecord-portable-x64.zip', 'update.json', 'update.json.sig'].includes(asset.name) && asset.state === 'uploaded'));
await request(`${base}/releases/${release.id}`, { method: 'PATCH', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ draft: false, make_latest: 'true' }) });
const published = await request(`${base}/releases/tags/${tag}`);
assert(!published.draft && !published.prerelease);
for (const item of assets) {
  item.url = published.assets.find(asset => asset.name === item.name)?.browser_download_url;
  assert(item.url?.includes(`/download/${tag}/`), 'Asset URL not finalized');
}
const result = { passed: true, tag, url: published.html_url, build: 'local', commit, manifestSignature: 'verified', manifestVersion: version, assets, entries, exeHash };
writeFileSync(`release/qa/local-${tag}-release-result.json`, JSON.stringify(result, null, 2));
console.log(JSON.stringify(result, null, 2));
