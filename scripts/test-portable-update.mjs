// Exercise the REAL portable helper in a temporary directory with signed synthetic x64 programs.
// This is not a published-version upgrade and never replaces the user's running app.
import assert from 'node:assert/strict';
import { createHash, sign } from 'node:crypto';
import { spawn, spawnSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, copyFileSync, readFileSync, writeFileSync, existsSync, rmSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const root=fileURLToPath(new URL('../',import.meta.url));
const helper=path.join(root,'src-tauri/target/debug/casual-record.exe');
const key=readFileSync(path.join(os.homedir(),'.casual-record/update-signing-private.pem'));
const compiler=path.join(process.env.SystemRoot,'Microsoft.NET/Framework64/v4.0.30319/csc.exe');
assert(existsSync(helper)&&existsSync(compiler),'Built dev executable and .NET Framework compiler required');
const temporary=mkdtempSync(path.join(os.tmpdir(),'casual-update-fixture-'));
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(check,message,timeout=15000){const start=Date.now();while(Date.now()-start<timeout){if(check())return;await wait(60);}throw Error(message);}
const hash=file=>createHash('sha256').update(readFileSync(file)).digest('hex');
const report={checks:[],mode:'real helper, synthetic signed executables; no real release update',passed:false};
let parent,child;
try {
  const fixture=path.join(temporary,'fixture.cs');
  writeFileSync(fixture,`using System;using System.IO;class Fixture {static void Main(string[] args){if(args.Length==2&&args[0]=="--updated-from"){var stage=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,args[1]);File.WriteAllText(Path.Combine(stage,"healthy"),"9.9.9");}else File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"old-restarted"),"old");}}`);
  const built=path.join(temporary,'fixture.exe');
  const compile=spawnSync(compiler,['/nologo','/target:winexe','/platform:x64',`/out:${built}`,fixture],{encoding:'utf8',windowsHide:true});assert.equal(compile.status,0,compile.stdout+compile.stderr);
  for(const scenario of ['success','bad-hash','bad-signature','launch-failure','extra-config','staged-exe','legacy-exe']){
    const dir=path.join(temporary,scenario);mkdirSync(dir);mkdirSync(path.join(dir,'data'));mkdirSync(path.join(dir,'Recordings'));
    writeFileSync(path.join(dir,'data/config.json'),'KEEP-CONFIG');writeFileSync(path.join(dir,'Recordings/video.mp4'),'KEEP-VIDEO');
    const target=path.join(dir,'CasualRecord.exe');copyFileSync(built,target);const original=hash(target);
    const stage=path.join(dir,`.casual-update-${Date.now()}-${scenario}`);mkdirSync(stage);copyFileSync(helper,path.join(stage,'helper.exe'));
    const next=path.join(stage,'next.exe');copyFileSync(built,next);
    // Make a valid-hash PE that Windows cannot launch, to exercise actual rollback.
    if(scenario==='launch-failure'){const bytes=readFileSync(next);bytes.writeUInt16LE(0,bytes.readUInt32LE(60)+24);writeFileSync(next,bytes);}
    const legacy=scenario==='legacy-exe';
    const artifact=legacy?next:path.join(stage,'package.zip');
    if(!legacy){
      const folder=path.join(stage,'CasualRecord-portable-x64');mkdirSync(folder);copyFileSync(next,path.join(folder,'CasualRecord.exe'));writeFileSync(path.join(folder,'README.txt'),'Portable readme');
      if(scenario==='extra-config'){mkdirSync(path.join(folder,'data'));writeFileSync(path.join(folder,'data/config.json'),'MUST-NOT-EXTRACT');}
      const quote=value=>"'"+value.replaceAll("'","''")+"'";
      const packed=spawnSync('powershell.exe',['-NoProfile','-Command',`$ErrorActionPreference='Stop'; Compress-Archive -LiteralPath ${quote(folder)} -DestinationPath ${quote(artifact)}`],{encoding:'utf8',windowsHide:true});assert.equal(packed.status,0,packed.stderr);
      rmSync(folder,{recursive:true});rmSync(next);
      if(scenario==='staged-exe')copyFileSync(built,next);
    }
    const bytes=readFileSync(artifact);
    const manifest={version:'9.9.9',notes:'Synthetic helper self-test; never publish',publishedAt:'2026-01-01T00:00:00Z',platform:'windows-x86_64',url:`https://github.com/b1inkie/casual_record/releases/download/v9.9.9/${legacy?'CasualRecord-windows-x64.exe':'CasualRecord-portable-x64.zip'}`,size:bytes.length,sha256:createHash('sha256').update(bytes).digest('hex')};
    const raw=Buffer.from(JSON.stringify(manifest));const signature=sign(null,raw,key);
    writeFileSync(path.join(stage,'update.json'),raw);writeFileSync(path.join(stage,'update.json.sig'),scenario==='bad-signature'?Buffer.alloc(64).toString('base64'):signature.toString('base64'));
    if(scenario==='bad-hash'){const tampered=readFileSync(artifact);tampered[tampered.length-1]^=1;writeFileSync(artifact,tampered);}
    parent=spawn(process.execPath,['-e','setInterval(()=>{},1000)'],{stdio:'ignore',windowsHide:true});
    writeFileSync(path.join(stage,'request.json'),JSON.stringify({targetName:'CasualRecord.exe',parentPid:parent.pid}));
    child=spawn(path.join(stage,'helper.exe'),['--apply-portable-update'],{cwd:stage,stdio:'ignore',windowsHide:true});
    const exit=new Promise(resolve=>{child.once('exit',resolve);child.once('error',resolve);});
    if(scenario==='success'||scenario==='legacy-exe'||scenario==='launch-failure'){
      await until(()=>existsSync(path.join(stage,'helper-ready')),'Helper did not reach readiness');
      assert.equal(hash(target),original,'Helper replaced the target before parent exit');
      parent.kill();await until(()=>parent.exitCode!==null||parent.signalCode!==null,'Parent did not exit');
    }
    let timeout;
    try { await Promise.race([exit,new Promise((_,reject)=>{timeout=setTimeout(()=>reject(Error('Helper did not finish')),35000);})]); }
    finally { clearTimeout(timeout); }
    assert.equal(readFileSync(path.join(dir,'data/config.json'),'utf8'),'KEEP-CONFIG');
    assert.equal(readFileSync(path.join(dir,'Recordings/video.mp4'),'utf8'),'KEEP-VIDEO');
    assert(!existsSync(path.join(dir,'README.txt')),'ZIP README must not overwrite user files');
    assert(!existsSync(path.join(dir,'CasualRecord-portable-x64')),'ZIP must not be expanded over the portable directory');
    if(scenario==='success'||scenario==='legacy-exe'){
      assert(existsSync(path.join(stage,'installed')));assert(existsSync(path.join(stage,'previous.exe')));assert.equal(readFileSync(path.join(stage,'healthy'),'utf8'),'9.9.9');
    }else{
      assert(existsSync(path.join(stage,'update-error.txt')),'Failure was not reported');assert.equal(hash(target),original,'Failed update did not preserve/restore old executable');
      if(scenario==='launch-failure')await until(()=>existsSync(path.join(dir,'old-restarted')),'Old program did not restart after rollback');
    }
    if(parent.exitCode===null&&parent.signalCode===null)parent.kill();parent=null;child=null;
    report.checks.push(scenario);console.log(`PASS real portable helper: ${scenario}; data and recordings preserved`);
  }
  report.passed=true;
}finally{
  if(parent&&parent.exitCode===null&&parent.signalCode===null)parent.kill();
  if(child&&child.exitCode===null&&child.signalCode===null)child.kill();
  await wait(300);rmSync(temporary,{recursive:true,force:true,maxRetries:10,retryDelay:200});
  mkdirSync(path.join(root,'release/qa'),{recursive:true});writeFileSync(path.join(root,'release/qa/portable-update-result.json'),JSON.stringify(report,null,2));
}
