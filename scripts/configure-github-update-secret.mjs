// One-time repository setup. Uses Git's existing credential helper without logging credentials.
// Official GitHub CLI is downloaded into TEMP, checksum-verified, then removed.
import { spawnSync } from 'node:child_process';
import { readFileSync, mkdtempSync, writeFileSync, rmSync, existsSync } from 'node:fs';
import { createHash } from 'node:crypto';
import os from 'node:os';
import path from 'node:path';
const repository='b1inkie/casual_record';
const keyPath=path.join(os.homedir(),'.casual-record/update-signing-private.pem');
if(!existsSync(keyPath))throw Error('Private signing key missing; restore the original key, do not rotate deployed keys.');
const credential=spawnSync('git',['-c','credential.interactive=never','credential','fill'],{input:'protocol=https\nhost=github.com\n\n',encoding:'utf8',env:{...process.env,GIT_TERMINAL_PROMPT:'0'},windowsHide:true});
if(credential.status!==0)throw Error('GitHub credential helper has no usable credential. Log in to GitHub before configuring CI.');
const token=credential.stdout.split('\n').find(line=>line.startsWith('password='))?.slice(9).trim();
if(!token)throw Error('Credential helper returned no authentication token.');
const headers={Authorization:`Bearer ${token}`,Accept:'application/vnd.github+json','User-Agent':'CasualRecord-repository-setup','X-GitHub-Api-Version':'2022-11-28'};
const repoResponse=await fetch(`https://api.github.com/repos/${repository}`,{headers});
if(!repoResponse.ok)throw Error(`Repository authorization failed (${repoResponse.status}).`);
const repo=await repoResponse.json();
if(!repo.permissions?.admin)throw Error('Repository admin permission is required to configure the release signing secret.');
const releaseResponse=await fetch('https://api.github.com/repos/cli/cli/releases/latest',{headers});
if(!releaseResponse.ok)throw Error(`Cannot resolve official GitHub CLI release (${releaseResponse.status}).`);
const release=await releaseResponse.json();
const zip=release.assets.find(asset=>/^gh_[\d.]+_windows_amd64\.zip$/.test(asset.name));
const checksum=release.assets.find(asset=>asset.name.endsWith('_checksums.txt'));
if(!zip||!checksum)throw Error('Official GitHub CLI Windows/checksum assets missing.');
const temporary=mkdtempSync(path.join(os.tmpdir(),'casual-github-cli-'));
try {
  const archive=path.join(temporary,'cli.zip');
  const checksumPath=path.join(temporary,'checksums.txt');
  const proxy=spawnSync('git',['config','--get-urlmatch','http.proxy','https://github.com'],{encoding:'utf8',windowsHide:true}).stdout?.trim();
  function download(url,file){
    const args=['--fail','--location','--retry','2','--connect-timeout','20','--max-time','180','--silent','--show-error','--output',file];
    if(proxy)args.push('--proxy',proxy);
    args.push(url);
    const result=spawnSync('curl.exe',args,{encoding:'utf8',windowsHide:true});
    if(result.status!==0)throw Error(`Official CLI download failed (${result.status}); check network/proxy configuration.`);
  }
  download(zip.browser_download_url,archive);download(checksum.browser_download_url,checksumPath);
  const expected=readFileSync(checksumPath,'utf8').split(/\r?\n/).find(line=>line.trim().endsWith(zip.name))?.split(/\s+/)[0];
  if(!expected||createHash('sha256').update(readFileSync(archive)).digest('hex')!==expected)throw Error('Official GitHub CLI checksum mismatch.');
  const expand=spawnSync('powershell.exe',['-NoProfile','-Command','Expand-Archive -LiteralPath $env:CASUAL_CLI_ZIP -DestinationPath $env:CASUAL_CLI_DIR'],{env:{...process.env,CASUAL_CLI_ZIP:archive,CASUAL_CLI_DIR:temporary},encoding:'utf8',windowsHide:true});
  if(expand.status!==0)throw Error('Cannot extract official GitHub CLI.');
  const gh=path.join(temporary,'bin','gh.exe');
  if(!existsSync(gh))throw Error('Unexpected GitHub CLI archive structure.');
  const result=spawnSync(gh,['secret','set','CASUAL_RECORD_UPDATE_PRIVATE_KEY','--repo',repository],{input:readFileSync(keyPath),env:{...process.env,GH_TOKEN:token},encoding:'utf8',windowsHide:true});
  if(result.status!==0)throw Error('Failed to configure encrypted release signing secret; check GitHub permissions (no credential details printed).');
  console.log(`PASS ${repository}: encrypted Actions signing secret configured; no private key committed.`);
} finally {rmSync(temporary,{recursive:true,force:true,maxRetries:5,retryDelay:200});}
