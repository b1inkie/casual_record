// Create the signed updater manifest for an already-built Windows portable executable.
// The public key must match src-tauri/update-config.json. Never emit the private key.
import { createHash, createPrivateKey, createPublicKey, sign, verify } from 'node:crypto';
import { readFileSync, writeFileSync, statSync, mkdirSync } from 'node:fs';
import path from 'node:path';
const args=process.argv.slice(2);
function arg(name,fallback){const i=args.indexOf(name);return i>=0?args[i+1]:fallback;}
const executable=arg('--exe');
const out=arg('--out','release/update');
if(!executable)throw Error('--exe is required');
const config=JSON.parse(readFileSync(new URL('../src-tauri/update-config.json',import.meta.url)));
const version=JSON.parse(readFileSync(new URL('../package.json',import.meta.url))).version;
const rust=readFileSync(new URL('../src-tauri/Cargo.toml',import.meta.url),'utf8').match(/^version\s*=\s*"([^"]+)"/m)?.[1];
const tauri=JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json',import.meta.url))).version;
if(rust!==version||tauri!==version||!/^\d+\.\d+\.\d+$/.test(version))throw Error('Release versions must match and use stable SemVer');
if(process.env.GITHUB_REF_TYPE==='tag'&&process.env.GITHUB_REF_NAME!==`v${version}`)throw Error('Git tag differs from application version');
const privateText=process.env.CASUAL_RECORD_UPDATE_PRIVATE_KEY;
if(!privateText)throw Error('Missing CASUAL_RECORD_UPDATE_PRIVATE_KEY (PEM; store in CI Secrets, not the repository)');
const key=createPrivateKey(privateText);
const raw=Buffer.from(createPublicKey(key).export({format:'jwk'}).x,'base64url');
if(raw.toString('base64')!==config.publicKey)throw Error('Release signing key does not match the application public key');
const binary=readFileSync(executable);
if(binary.length<1024||binary.length>128*1024*1024||binary.subarray(0,2).toString()!=='MZ')throw Error('Not a valid size/format for a portable update');
const notesPath=arg('--notes');
const notes=notesPath?readFileSync(notesPath,'utf8'):`轻录 ${version} 更新。`;
const manifest={version,notes,publishedAt:new Date().toISOString(),platform:'windows-x86_64',url:`https://github.com/${config.repository}/releases/download/v${version}/CasualRecord-windows-x64.exe`,size:statSync(executable).size,sha256:createHash('sha256').update(binary).digest('hex')};
const bytes=Buffer.from(JSON.stringify(manifest,null,2)+'\n');
const signature=sign(null,bytes,key);
if(!verify(null,bytes,createPublicKey(key),signature))throw Error('Release signature self-test failed');
mkdirSync(out,{recursive:true});
writeFileSync(path.join(out,'update.json'),bytes);
writeFileSync(path.join(out,'update.json.sig'),signature.toString('base64')+'\n');
console.log(`Signed ${version} Windows x64 manifest; ${manifest.size} bytes, sha256=${manifest.sha256}`);
