// Full native update smoke: a version-only downgraded fixture of the CURRENT updater
// downloads the REAL public release over HTTPS, installs it and restarts it.
// No IPC mocking, false Release, TLS override, private key use, or production data writes.
// Build fixture instructions and provenance are documented in docs/releases.md.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync, mkdirSync, readdirSync, copyFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const testRoot = path.join(root, "release/qa/update-e2e");
const appRoot = path.join(testRoot, "app", "run-" + Date.now());
mkdirSync(appRoot, { recursive: true });
copyFileSync(path.join(testRoot, 'app/CasualRecord.exe'), path.join(appRoot, 'CasualRecord.exe'));
const executable = path.join(appRoot, "CasualRecord.exe");
// Retain reproducible v0.1.2 acceptance after the project's current version advances.
const expectedVersion = process.env.CASUAL_RECORD_E2E_TARGET_VERSION ?? "0.1.2";
const fixtureVersion = "0.1.1";
const hash = bytes => createHash("sha256").update(bytes).digest("hex");
const fileHash = name => hash(readFileSync(name));
const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
async function until(check, message, timeout = 30000) {
  const deadline = Date.now() + timeout;
  do { const result = await check(); if (result) return result; await wait(150); } while (Date.now() < deadline);
  throw Error(message);
}
const shell = command => {
  const result = spawnSync("powershell.exe", ["-NoProfile", "-Command", "$ErrorActionPreference='Stop';" + command], { encoding: "utf8", windowsHide: true });
  if (result.status !== 0) throw Error(result.stderr || result.stdout);
  return result.stdout.trim();
};
const quote = value => "'" + value.replaceAll("'", "''") + "'";
const processes = () => {
  const result = shell(`$items=@(Get-CimInstance Win32_Process | Where-Object {$_.Name -eq 'CasualRecord.exe' -or $_.Name -eq 'casual-record.exe' -or $_.Name -eq 'helper.exe'} | Select-Object ProcessId,ParentProcessId,ExecutablePath,CommandLine); ConvertTo-Json -InputObject $items -Compress`);
  return JSON.parse(result || "[]");
};
let cdp, app, stage;
const report = {
  startedAt: new Date().toISOString(), passed: false,
  mode: "native version-only downgraded fixture -> real published ZIP via GitHub HTTPS; real WebView2 UI and IPC",
  fixtureVersion, targetVersion: expectedVersion,
  checks: [], nativeStates: [], stages: [],
  boundaries: ["Source is NOT the historical v0.1.1 binary: it is v0.1.2 code with version metadata downgraded only.", "The target is the unchanged real GitHub v0.1.2 publication. No synthetic high version is published.", "Startup acknowledgement proves native startup; DOM checks separately verify that the restarted UI is usable."]
};
function pass(text) { report.checks.push(text); console.log("PASS " + text); }
async function connect(profile) {
  const endpoint = await until(async () => {
    for (const portFile of [path.join(profile, "DevToolsActivePort"), path.join(profile, "EBWebView/DevToolsActivePort")]) {
      try {
        const port = Number(readFileSync(portFile, "utf8").split("\n")[0]);
        const items = await (await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(1500) })).json();
        const page = items.find(item => item.type === "page" && item.webSocketDebuggerUrl && (item.url.includes("tauri") || item.url.includes("localhost")));
        if (page) return { port, page };
      } catch { /* A previous WebView may be exiting; wait for this profile's new endpoint. */ }
    }
    return false;
  }, "Native WebView2 app debug endpoint not ready", 45000);
  const { port, page } = endpoint;
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  let sequence = 0; const pending = new Map();
  socket.onmessage = event => {
    const message = JSON.parse(event.data);
    if (!message.id) return;
    const waiter = pending.get(message.id); if (!waiter) return;
    clearTimeout(waiter.timer); pending.delete(message.id);
    message.error ? waiter.reject(Error(JSON.stringify(message.error))) : waiter.resolve(message.result);
  };
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
  socket.onclose = () => { for (const waiter of pending.values()) { clearTimeout(waiter.timer); waiter.reject(Error("WebView closed")); } pending.clear(); };
  const call = (method, params = {}, timeout = 15000) => new Promise((resolve, reject) => {
    if (socket.readyState !== WebSocket.OPEN) { reject(Error('WebView closed')); return; }
    const id = ++sequence;
    const timer = setTimeout(() => { pending.delete(id); reject(Error(`CDP timeout ${method}`)); }, timeout);
    pending.set(id, { resolve, reject, timer }); socket.send(JSON.stringify({ id, method, params }));
  });
  const evaluate = async expression => {
    const result = await call("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (result.exceptionDetails) throw Error(JSON.stringify(result.exceptionDetails));
    return result.result.value;
  };
  const click = selector => evaluate(`(()=>{const el=document.querySelector(${JSON.stringify(selector)});if(!el||el.disabled)throw Error('Missing/disabled control: '+${JSON.stringify(selector)});el.click();return true;})()`);
  await call("Runtime.enable");
  return { evaluate, click, close: () => socket.close(), port };
}
try {
  assert(existsSync(executable), "First build the isolated release-mode fixture");
  assert.equal(expectedVersion, "0.1.2", "Test must be reviewed before targeting another release");
  // Prove no transport/security/installer code was changed in the fixture.
  const critical = ["src/updater/mod.rs", "src/updater/manifest.rs", "src/updater/package.rs", "src/updater/installer.rs", "src/lib.rs", "src/portable.rs", "update-config.json"];
  report.provenance = critical.map(name => {
    const canonical = fileHash(path.join(root, "src-tauri", name));
    assert.equal(fileHash(path.join(testRoot, "source/src-tauri", name)), canonical, `Fixture source differs: ${name}`);
    return { file: name, sha256: canonical };
  });
  report.gitHead = spawnSync("git", ["rev-parse", "HEAD"], { encoding: "utf8", cwd: root }).stdout.trim();
  const fixtureHead = spawnSync("git", ["rev-parse", "v0.1.2^{}"], { encoding: "utf8", cwd: root }).stdout.trim();
  assert.equal(fixtureHead, "eba2973700ca03c8d682f341ea0f92c8d2663775");
  const releaseResult = JSON.parse(readFileSync(path.join(root, "release/qa/local-v0.1.2-published-verified.json")));
  const targetHash = JSON.parse(readFileSync(path.join(root, "release/qa/local-v0.1.2-release-result.json"))).exeHash;
  assert(releaseResult.passed && releaseResult.signature.includes("verified"));
  report.expectedExeSha256 = targetHash;
  report.oldExeSha256 = fileHash(executable);
  assert.notEqual(report.oldExeSha256, targetHash);
  const data = path.join(appRoot, "data"), profile = path.join(data, "webview"), recordings = path.join(appRoot, "Recordings");
  assert(!processes().some(item => item.ExecutablePath?.toLowerCase().startsWith(appRoot.toLowerCase() + path.sep)), "An isolated test process is still running");
  assert(!existsSync(data), 'Refusing to reuse existing test data');
  report.appDirectory = appRoot;
  mkdirSync(profile, { recursive: true }); mkdirSync(recordings, { recursive: true });
  const settings = JSON.parse(readFileSync(path.join(root, "data/config.json")));
  Object.assign(settings, { theme: "sand", hotkeyEnabled: false, pauseHotkeyEnabled: false, outputDirectory: recordings });
  // Use a real valid output snapshot for the preset; disable hotkeys to leave preview alone.
  settings.userPresets = [{ name: "升级保留测试", createdAt: 1, ...Object.fromEntries(["videoCodec", "encoderMode", "frameRate", "quality", "qualityValue", "rateControl", "bitrate", "audioFormat", "audioBitrate", "audioChannels", "audioSampleRate"].filter(name => name in settings).map(name => [name, settings[name]])) }];
  const configPath = path.join(data, "config.json");
  writeFileSync(configPath, JSON.stringify(settings, null, 2));
  writeFileSync(path.join(recordings, "keep-recording.mp4"), "E2E existing recording sentinel; must not be replaced");
  writeFileSync(path.join(profile, "keep-webview.txt"), "E2E cache sentinel");
  writeFileSync(path.join(appRoot, "README.txt"), "E2E user's readme; never extract ZIP readme over it");
  const preserve = [configPath, path.join(recordings, "keep-recording.mp4"), path.join(profile, "keep-webview.txt"), path.join(appRoot, "README.txt")];
  const before = preserve.map(name => ({ name: path.relative(appRoot, name), sha256: fileHash(name) }));
  const preview = processes().filter(item => item.ExecutablePath && !item.ExecutablePath.toLowerCase().startsWith(appRoot.toLowerCase()));
  report.existingAppPids = preview.map(item => item.ProcessId);
  const proxy = spawnSync("git", ["config", "--get-urlmatch", "http.proxy", "https://github.com"], { encoding: "utf8", cwd: root }).stdout.trim();
  const env = { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=0" };
  if (proxy) { env.HTTPS_PROXY = proxy; env.HTTP_PROXY = proxy; env.NO_PROXY = "127.0.0.1,localhost"; }
  const launcher = path.join(testRoot, 'launcher.exe');
  assert(existsSync(launcher), 'Build scripts/update-e2e-launcher.cs first');
  app = spawn(launcher, [executable], { cwd: appRoot, env, stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true });
  let launchOutput = ''; app.stdout.on('data', bytes => { launchOutput += bytes.toString(); });
  app.stderr.on('data', bytes => console.log('LAUNCHER ' + bytes.toString().trim()));
  app.on('error', error => console.error(error.message));
  report.oldPid = await until(() => /^\d+/m.test(launchOutput) ? Number(launchOutput.match(/^\d+/m)[0]) : false, 'Non-elevated launcher failed', 10000);
  cdp = await connect(profile);
  await until(() => cdp.evaluate("!!document.querySelector('.app-shell') && !!document.querySelector('.nav-item[aria-label=关于轻录]')"), "Old native frontend did not load");
  await cdp.click(".nav-item[aria-label=关于轻录]");
  await until(() => cdp.evaluate(`document.querySelector('.about-details')?.textContent.includes('${fixtureVersion}')`), "Old fixture version not displayed");
  pass("Old release-mode native app loaded its real embedded frontend and displays the lower version");
  // Native state read only; no fake invoke/listeners. The regular React startup timer checks GitHub.
  const status = await until(async () => {
    const value = await cdp.evaluate("window.__TAURI_INTERNALS__.invoke('update_status')");
    report.nativeStates.push(value);
    if (value.phase === "error") throw Error(`Native check failed: ${value.error}`);
    return value.phase === "available" ? value : false;
  }, "Native GitHub check did not find real published update", 90000);
  assert.equal(status.version, expectedVersion); assert.equal(status.canInstall, true);
  assert.equal(status.total, releaseResult.assets.find(a => a.name.endsWith(".zip")).bytes);
  const availableDom = await cdp.evaluate("({dot:!!document.querySelector('.update-dot'), text:document.querySelector('.app-update-card')?.textContent, install:[...document.querySelectorAll('.update-actions button')].find(el=>el.textContent==='下载并更新')?.disabled})");
  report.availableUi = availableDom;
  assert(availableDom.text.includes(`新版本 ${expectedVersion}`));
  assert.equal(availableDom.dot, true);
  assert.equal(availableDom.install, false);
  pass("Real HTTPS check verifies the published signature, detects 0.1.2 and enables install in the native UI");
  await cdp.click(".update-actions .primary-button");
  await until(() => cdp.evaluate("!!document.querySelector('dialog[open]')"), "Update confirmation did not open");
  assert((await cdp.evaluate("document.querySelector('dialog[open]').textContent")).includes(expectedVersion));
  pass("User-facing confirmation opens with the actual target version");
  await cdp.click("dialog[open] .primary-button");
  stage = await until(() => readdirSync(appRoot, { withFileTypes: true }).find(item => item.isDirectory() && item.name.startsWith(".casual-update-"))?.name, "Native app did not create an update staging directory", 15000);
  stage = path.join(appRoot, stage);
  await until(async () => {
    try { const state = await cdp.evaluate("window.__TAURI_INTERNALS__.invoke('update_status')"); report.nativeStates.push(state); if (state.phase === "error") throw Error(`Native download/install failed: ${state.error}`); } catch (error) { if (!String(error).includes("WebView closed") && !String(error).includes("CDP timeout")) throw error; }
    return existsSync(path.join(stage, "installed"));
  }, "Native download/replacement/startup handshake did not finish", 360000);
  cdp.close(); cdp = null;
  report.stageName = path.basename(stage);
  assert.equal(readFileSync(path.join(stage, "installed"), "utf8"), expectedVersion);
  assert.equal(readFileSync(path.join(stage, "healthy"), "utf8"), expectedVersion);
  assert.equal(fileHash(path.join(stage, "previous.exe")), report.oldExeSha256);
  assert.equal(fileHash(executable), targetHash);
  assert.equal(fileHash(path.join(stage, "helper.exe")), report.oldExeSha256);
  const manifest = JSON.parse(readFileSync(path.join(stage, "update.json")));
  assert.equal(manifest.url, releaseResult.assets.find(a => a.name.endsWith(".zip")).url);
  assert.equal(hash(readFileSync(path.join(stage, "package.zip"))), manifest.sha256);
  assert(!existsSync(path.join(stage, "update-error.txt")));
  const installed = processes();
  assert(!installed.some(item => item.ProcessId === report.oldPid), "Old process did not exit");
  const restarted = installed.find(item => item.ExecutablePath?.toLowerCase() === executable.toLowerCase() && item.CommandLine.includes("--updated-from"));
  assert(restarted, "New native process is not running"); report.newPid = restarted.ProcessId;
  pass("Old app downloaded the real ZIP, launched its real helper, exited, replaced itself and restarted the unchanged published EXE");
  cdp = await connect(profile);
  await until(() => cdp.evaluate("!!document.querySelector('.nav-item[aria-label=关于轻录]')"), "Restarted published frontend did not load", 45000);
  await cdp.click(".nav-item[aria-label=关于轻录]");
  await until(() => cdp.evaluate(`document.querySelector('.about-details')?.textContent.includes('${expectedVersion}')`), "Restarted UI version mismatch");
  assert.equal(await cdp.evaluate("document.documentElement.dataset.theme"), settings.theme);
  const configAfter = await cdp.evaluate("window.__TAURI_INTERNALS__.invoke('get_portable_state')");
  assert.equal(configAfter.warning, null);
  assert.deepEqual(configAfter.settings.userPresets, settings.userPresets);
  assert.equal(configAfter.settings.outputDirectory, recordings);
  assert.equal(configAfter.settings.hotkeyEnabled, false);
  for (const item of before) assert.equal(fileHash(path.join(appRoot, item.name)), item.sha256, `Preserved file changed: ${item.name}`);
  report.preserved = before;
  pass("Restarted real app displays 0.1.2 and preserves configuration, preset, theme, recording, WebView sentinel and user README");
  await cdp.click(".update-actions .secondary-button");
  await until(async () => {
    const value = await cdp.evaluate("window.__TAURI_INTERNALS__.invoke('update_status')");
    if (value.phase === "error") throw Error(`New version recheck failed: ${value.error}`);
    return value.phase === "current";
  }, "Restarted app did not reject same-version reinstallation", 90000);
  assert(!(await cdp.evaluate("!!document.querySelector('.update-actions .primary-button')")));
  pass("Restarted version checks GitHub again and reports latest, without offering same-version reinstall");
  const after = processes();
  for (const previous of preview) assert(after.some(item => item.ProcessId === previous.ProcessId), "An existing user/preview app was stopped");
  pass("Existing user/preview processes remained running throughout the update test");
  // The published 0.1.2 ACL predates explicit minimize/close grants. Record this
  // independent product defect; OS WM_CLOSE is cleanup, not an updater assertion.
  report.updateFlowPassed = true;
  report.knownPublishedIssues = [{ version: expectedVersion, issue: 'Title-bar minimize/close lack explicit Tauri ACL grants; fixed in source, not in the immutable published binary.' }];
  shell(`$p=Get-Process -Id ${report.newPid};if(!$p.CloseMainWindow()){throw 'Cannot send native WM_CLOSE to isolated test app'}`);
  cdp.close(); cdp = null;
  await until(() => !processes().some(item => item.ExecutablePath?.toLowerCase() === executable.toLowerCase()), "Test app did not close cleanly after native WM_CLOSE", 15000);
  pass("Updated app handles native OS close and releases the isolated test process");
  report.passed = true;
} catch (error) {
  report.error = error.stack ?? String(error); console.error(report.error); process.exitCode = 1;
} finally {
  cdp?.close();
  // Touch only this isolated path's processes, never kill by image name.
  try {
    for (const item of processes().filter(item => item.ExecutablePath?.toLowerCase().startsWith(appRoot.toLowerCase() + path.sep))) shell(`Stop-Process -Id ${item.ProcessId} -Force -ErrorAction SilentlyContinue`);
  } catch (error) { report.cleanupError = String(error); }
  report.finishedAt = new Date().toISOString();
  writeFileSync(path.join(appRoot, 'test-result.json'), JSON.stringify(report, null, 2));
  writeFileSync(path.join(testRoot, "result.json"), JSON.stringify(report, null, 2));
  console.log(JSON.stringify({ passed: report.passed, checks: report.checks, error: report.error, result: path.join(testRoot, "result.json") }, null, 2));
}
