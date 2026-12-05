// Native regression for the explicit Tauri title-bar minimize/close ACL grants.
// Runs the built fix in its own portable directory. No IPC mocking or preview restart.
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync, existsSync, mkdirSync, copyFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const root = fileURLToPath(new URL('../', import.meta.url));
const base = path.join(root, 'release/qa/update-e2e');
const dir = path.join(base, 'app', 'window-test-' + Date.now());
const executable = path.join(dir, 'CasualRecord.exe');
const report = { passed: false, startedAt: new Date().toISOString(), checks: [], appDirectory: dir };
const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
async function until(check, message, timeout = 30000) {
  const end = Date.now() + timeout;
  do { const result = await check(); if (result) return result; await wait(100); } while (Date.now() < end);
  throw Error(message);
}
function shell(command) {
  const result = spawnSync('powershell.exe', ['-NoProfile', '-Command', "$ErrorActionPreference='Stop';" + command], { encoding: 'utf8', windowsHide: true });
  if (result.status !== 0) throw Error(result.stderr || result.stdout); return result.stdout.trim();
}
function pass(text) { report.checks.push(text); console.log('PASS ' + text); }
let socket, launcher, pid;
try {
  assert(existsSync(path.join(base, 'fixed/CasualRecord.exe')), 'Build ACL fix fixture first');
  mkdirSync(path.join(dir, 'data/webview'), { recursive: true });
  copyFileSync(path.join(base, 'fixed/CasualRecord.exe'), executable);
  const config = JSON.parse(readFileSync(path.join(root, 'data/config.json')));
  Object.assign(config, { hotkeyEnabled: false, pauseHotkeyEnabled: false, outputDirectory: path.join(dir, 'Recordings') });
  writeFileSync(path.join(dir, 'data/config.json'), JSON.stringify(config, null, 2));
  let stdout = '';
  launcher = spawn(path.join(base, 'launcher.exe'), [executable], { cwd: dir, env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0' }, stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true });
  launcher.stdout.on('data', value => { stdout += value.toString(); });
  launcher.stderr.on('data', value => console.log(value.toString().trim()));
  pid = await until(() => /^\d+/m.test(stdout) ? Number(stdout.match(/^\d+/m)[0]) : false, 'Test native process not launched');
  report.pid = pid;
  const endpoint = await until(async () => {
    for (const name of ['data/webview/EBWebView/DevToolsActivePort', 'data/webview/DevToolsActivePort']) {
      try {
        const port = Number(readFileSync(path.join(dir, name), 'utf8').split('\n')[0]);
        const pages = await (await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(1000) })).json();
        const page = pages.find(item => item.type === 'page' && item.webSocketDebuggerUrl && item.url.includes('localhost'));
        if (page) return page.webSocketDebuggerUrl;
      } catch { /* Wait for native WebView. */ }
    }
    return false;
  }, 'Native WebView debug endpoint not ready', 45000);
  socket = new WebSocket(endpoint);
  const pending = new Map(); let id = 0;
  socket.onmessage = event => {
    const response = JSON.parse(event.data); const waiter = pending.get(response.id); if (!waiter) return;
    clearTimeout(waiter.timer); pending.delete(response.id);
    response.error ? waiter.reject(Error(JSON.stringify(response.error))) : waiter.resolve(response.result);
  };
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
  socket.onclose = () => { for (const waiter of pending.values()) { clearTimeout(waiter.timer); waiter.reject(Error('WebView closed')); } pending.clear(); };
  const evaluate = async expression => {
    const result = await new Promise((resolve, reject) => {
      if (socket.readyState !== WebSocket.OPEN) { reject(Error('WebView closed')); return; }
      const current = ++id; const timer = setTimeout(() => { pending.delete(current); reject(Error('CDP timeout')); }, 10000);
      pending.set(current, { resolve, reject, timer });
      socket.send(JSON.stringify({ id: current, method: 'Runtime.evaluate', params: { expression, awaitPromise: true, returnByValue: true } }));
    });
    if (result.exceptionDetails) throw Error(JSON.stringify(result.exceptionDetails)); return result.result.value;
  };
  await until(() => evaluate("Boolean(document.querySelector('.window-close') && document.querySelector('.window-button[aria-label=最小化]'))"), 'Native title-bar buttons not loaded');
  pass('Fixed release-mode app loads embedded frontend with real title-bar controls');
  await evaluate("document.querySelector('.window-button[aria-label=最小化]').click();true");
  await until(() => evaluate("window.__TAURI_INTERNALS__.invoke('plugin:window|is_minimized',{label:'main'})"), 'Real title-bar minimize button failed', 10000);
  pass('Clicking the actual minimize button minimizes the native window through granted ACL');
  // CDP can activate the real close handler while minimized. Restoring via an
  // unrelated Win32 test shim is not part of either ACL behavior under test.
  await evaluate("document.querySelector('.window-close[aria-label=关闭]').click();true").catch(error => { if (!String(error).includes('WebView closed')) throw error; });
  await until(() => !shell(`$p=Get-CimInstance Win32_Process -Filter 'ProcessId = ${pid}';if($p){'running'};exit 0`), 'Real close button did not terminate native app', 15000);
  pass('Clicking the actual close button closes the native window and exits the app');
  assert.equal(readFileSync(path.join(dir, 'data/config.json'), 'utf8'), JSON.stringify(config, null, 2));
  pass('Control regression leaves isolated configuration unchanged');
  report.passed = true;
} catch (error) { report.error = error.stack ?? String(error); console.error(report.error); process.exitCode = 1; }
finally {
  socket?.close();
  if (pid) {
    try { shell(`$p=Get-CimInstance Win32_Process -Filter 'ProcessId = ${pid}';if($p -and $p.ExecutablePath -eq '${executable.replaceAll("'", "''")}'){Stop-Process -Id ${pid} -Force}`); } catch (error) { report.cleanupError = String(error); }
  }
  report.finishedAt = new Date().toISOString();
  writeFileSync(path.join(base, 'window-controls-result.json'), JSON.stringify(report, null, 2));
  console.log(JSON.stringify(report, null, 2));
}
