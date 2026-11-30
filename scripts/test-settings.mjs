import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const url = process.env.CASUAL_RECORD_TEST_URL ?? "http://127.0.0.1:1420/";
const output = path.join(root, "release", "qa");
const executable = process.env.CASUAL_RECORD_TEST_BROWSER ?? [
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
].find(candidate => existsSync(candidate));
const report = { startedAt: new Date().toISOString(), url, checks: [], pageErrors: [] };
const pause = ms => new Promise(resolve => setTimeout(resolve, ms));

async function until(check, message, timeout = 6000) {
  const deadline = Date.now() + timeout;
  do {
    const result = await check();
    if (result) return result;
    await pause(80);
  } while (Date.now() < deadline);
  throw new Error(message);
}

await mkdir(output, { recursive: true });
if (!executable) throw new Error("找不到 Chrome/Edge；可用 CASUAL_RECORD_TEST_BROWSER 指定浏览器。");
const response = await fetch(url);
if (!response.ok) throw new Error("开发预览尚未就绪，请先从 Portkeeper 启动 web 或 desktop。");
const profile = await mkdtemp(path.join(os.tmpdir(), "casual-record-settings-"));
const browser = spawn(executable, [
  "--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`,
  "--no-first-run", "--no-default-browser-check", "--disable-background-networking", "about:blank",
], { stdio: ["ignore", "ignore", "pipe"], windowsHide: true });
let launchError;
let browserOutput = "";
browser.on("error", error => { launchError = error; });
browser.stderr.on("data", data => { browserOutput = (browserOutput + data).slice(-8000); });
const closed = new Promise(resolve => { browser.once("exit", resolve); browser.once("error", resolve); });
let socket;
let call;

try {
  const port = await until(async () => {
    if (launchError) throw launchError;
    try { return Number((await readFile(path.join(profile, "DevToolsActivePort"), "utf8")).split("\n")[0]) || false; }
    catch (error) { if (["ENOENT", "EBUSY"].includes(error.code)) return false; throw error; }
  }, "浏览器调试端口未就绪。", 15000);
  const pages = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  const page = pages.find(item => item.type === "page");
  assert(page, "Missing isolated browser test page");
  socket = new WebSocket(page.webSocketDebuggerUrl);
  const pending = new Map();
  let sequence = 0;
  socket.onmessage = event => {
    const message = JSON.parse(event.data);
    if (message.id) {
      const waiter = pending.get(message.id);
      if (waiter) {
        clearTimeout(waiter.timer);
        pending.delete(message.id);
        message.error ? waiter.reject(new Error(JSON.stringify(message.error))) : waiter.resolve(message.result);
      }
    } else if (message.method === "Runtime.exceptionThrown") {
      report.pageErrors.push(message.params.exceptionDetails.text);
    } else if (message.method === "Runtime.consoleAPICalled" && message.params.type === "error") {
      report.pageErrors.push(message.params.args.map(argument => argument.value ?? argument.description).join(" "));
    }
  };
  socket.onclose = () => {
    for (const waiter of pending.values()) { clearTimeout(waiter.timer); waiter.reject(new Error("Browser connection closed")); }
    pending.clear();
  };
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
  call = (method, params = {}) => new Promise((resolve, reject) => {
    const id = ++sequence;
    const timer = setTimeout(() => { pending.delete(id); reject(new Error(`CDP timeout: ${method}`)); }, 10000);
    pending.set(id, { resolve, reject, timer });
    socket.send(JSON.stringify({ id, method, params }));
  });
  const evaluate = async expression => {
    const result = await call("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
    return result.result.value;
  };
  const expect = (expression, message) => until(() => evaluate(expression), message);
  const click = async selector => {
    const point = await evaluate(`(() => { const element = document.querySelector(${JSON.stringify(selector)}); if (!element) throw Error('Missing click target'); element.scrollIntoView({block:'center'}); const box = element.getBoundingClientRect(); return {x:box.x+box.width/2,y:box.y+box.height/2}; })()`);
    await call("Input.dispatchMouseEvent", { type: "mousePressed", ...point, button: "left", clickCount: 1 });
    await call("Input.dispatchMouseEvent", { type: "mouseReleased", ...point, button: "left", clickCount: 1 });
  };
  const fill = async (label, value, commit = true) => {
    await evaluate(`(async () => { const input = document.querySelector('input[aria-label="${label}"]'); if (!input) throw Error('Missing numeric input'); input.focus(); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, ${JSON.stringify(String(value))}); input.dispatchEvent(new Event('input', {bubbles:true})); await new Promise(resolve => requestAnimationFrame(resolve)); return true; })()`);
    if (commit) {
      await call("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 });
      await call("Input.dispatchKeyEvent", { type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 });
    }
  };
  const fieldCenter = (fieldLabel) => evaluate(`(() => { const field = [...document.querySelectorAll('.settings-dialog .setting-field')].find(f => f.querySelector('strong')?.textContent === ${JSON.stringify(fieldLabel)}); const trigger = field?.querySelector('.dropdown-trigger'); if (!trigger) throw Error('No dropdown for ' + ${JSON.stringify(fieldLabel)}); trigger.scrollIntoView({block:'center'}); const r = trigger.getBoundingClientRect(); return {x:r.left+r.width/2,y:r.top+r.height/2}; })()`);
  const clickPoint = async ({x, y}) => { for (const type of ['mousePressed','mouseReleased']) await call('Input.dispatchMouseEvent', {type, x, y, button:'left', clickCount:1}); await pause(80); };
  const dropdownOpen = async (fieldLabel) => { await clickPoint(await fieldCenter(fieldLabel)); await expect("document.querySelector('.settings-dialog .dropdown-menu') !== null", "Dropdown did not open for " + fieldLabel); };
  const dropdownPick = async (text) => { await evaluate(`(() => { const li = [...document.querySelectorAll('.settings-dialog .dropdown-menu li')].find(li => li.textContent.includes(${JSON.stringify(text)})); if (!li) throw Error('Option not found: ' + ${JSON.stringify(text)}); return true; })()`); const point = await evaluate(`(() => { const li = [...document.querySelectorAll('.settings-dialog .dropdown-menu li')].find(li => li.textContent.includes(${JSON.stringify(text)})); const r = li.getBoundingClientRect(); return {x:r.left+r.width/2,y:r.top+r.height/2}; })()`); await clickPoint(point); };
  const select = async (label, value) => { await dropdownOpen(label); await dropdownPick(value); };
  const summary = text => `document.querySelector('.format-summary').textContent.includes(${JSON.stringify(text)})`;
  const passed = name => { report.checks.push(name); console.log(`PASS ${name}`); };
  const openSettings = async () => { await click('#format-title .section-button:nth-of-type(2)'); await expect("document.querySelector('dialog').open", "Settings dialog did not open"); };
  const complete = ".dialog-footer .primary-button";

  await call("Runtime.enable");
  await call("Page.enable");
  await call("Emulation.setDeviceMetricsOverride", { width: 1000, height: 800, deviceScaleFactor: 1, mobile: false });
  await call("Page.navigate", { url });
  await expect("Boolean(document.querySelector('.save-state')?.textContent.includes('浏览器预览'))", "React preview did not become ready");
  await openSettings();
  await expect("document.querySelector('input[aria-label=帧率]').value === '30' && (([...document.querySelectorAll('.settings-dialog .setting-field')].find(f => f.querySelector('strong')?.textContent === '编码策略')?.querySelector('.dropdown-value')?.textContent ?? null)) === '品质优先' && !document.querySelector('input[aria-label=目标比特率]')", "Defaults or strategy visibility are incorrect");
  passed("Defaults remain 30 FPS and quality priority; bitrate field is hidden");

  await fill("帧率", 59);
  await expect(summary("59 FPS"), "Custom integer frame rate was not committed");
  passed("A custom 59 FPS value is committed with Enter and appears in the summary");
  for (const invalid of [0, 241, 29.97, ""]) {
    await fill("帧率", invalid);
    await expect("document.querySelector('input[aria-label=帧率]').getAttribute('aria-invalid') === 'true'", `Invalid FPS accepted: ${invalid}`);
    assert(await evaluate(summary("59 FPS")), "Invalid FPS overwrote the last valid value");
  }
  await click(complete);
  assert(await evaluate("document.querySelector('dialog').open"), "Complete accepted an invalid field");
  passed("Zero, out-of-range, fractional and empty FPS are rejected; Complete keeps invalid fields open");
  await fill("帧率", 240);
  await expect(summary("240 FPS"), "Upper FPS boundary rejected");
  await fill("帧率", 59);
  await select("编码策略", "码率优先");
  await expect("document.querySelector('input[aria-label=目标比特率]')?.value === '12000' && (([...document.querySelectorAll('.settings-dialog .setting-field')].find(f => f.querySelector('strong')?.textContent === '画质偏好')?.querySelector('.dropdown-value')?.textContent ?? null)) === null", "Bitrate strategy did not reveal its kbps control");
  await fill("目标比特率", 18750);
  await expect(summary("18750 kbps"), "Target bitrate was not committed in kbps");
  passed("Bitrate priority accepts 18750 kbps and shows kbps in the summary");
  for (const invalid of [99.99, 500000.01, ""]) {
    await fill("目标比特率", invalid);
    await expect("document.querySelector('input[aria-label=目标比特率]').getAttribute('aria-invalid') === 'true'", `Invalid bitrate accepted: ${invalid}`);
    assert(await evaluate(summary("18750 kbps")), "Invalid bitrate overwrote the last valid value");
  }
  await fill("目标比特率", 12345.678);
  await expect(summary("12345.678 kbps"), "Bitrate precision was lost");
  passed("Invalid or empty bitrates are rejected; three decimal kbps digits preserve bits-per-second precision");

  await select("编码策略", "品质优先");
  await expect("(([...document.querySelectorAll('.settings-dialog .setting-field')].find(f => f.querySelector('strong')?.textContent === '画质偏好')?.querySelector('.dropdown-value')?.textContent ?? null)) !== null", "Quality selector missing");
  await select("画质偏好", "高画质");
  await expect(summary("品质优先 · 高画质"), "Quality preference not reflected in summary");
  await select("编码策略", "码率优先");
  await expect("document.querySelector('input[aria-label=目标比特率]')?.value === '12345.678'", "Strategy switch discarded custom bitrate");
  passed("Switching strategies preserves custom bitrate and the independent quality preference");

  await fill("帧率", 144, false);
  await click(complete);
  await expect("!document.querySelector('dialog').open", "Valid settings did not close");
  await expect(summary("144 FPS"), "Blur did not commit the custom frame rate");
  await openSettings();
  await fill("帧率", 0);
  await click(".dialog-footer .secondary-button");
  await expect("document.querySelector('input[aria-label=帧率]').value === '30' && document.querySelector('input[aria-label=帧率]').getAttribute('aria-invalid') === 'false' && (([...document.querySelectorAll('.settings-dialog .setting-field')].find(f => f.querySelector('strong')?.textContent === '编码策略')?.querySelector('.dropdown-value')?.textContent ?? null)) === '品质优先'", "Restore defaults left an invalid draft or strategy behind");
  passed("Blur commits valid input; Restore defaults also clears invalid drafts and strategy state");

  await select("编码策略", "码率优先");
  await expect("document.querySelector('input[aria-label=目标比特率]')?.value === '12000'", "Restore defaults did not reset stored bitrate");
  await fill("帧率", 144);
  await fill("目标比特率", 24500);
  await call("Emulation.setDeviceMetricsOverride", { width: 740, height: 600, deviceScaleFactor: 1, mobile: false });
  const layout = await evaluate("(() => { const dialog = document.querySelector('dialog'); return {width:dialog.clientWidth,scrollWidth:dialog.scrollWidth,pageOverflow:document.documentElement.scrollWidth>innerWidth}; })()");
  assert(layout.scrollWidth <= layout.width + 1 && !layout.pageOverflow, "Settings overflow horizontally at the native minimum size");
  await call("Emulation.setDeviceMetricsOverride", { width: 880, height: 650, deviceScaleFactor: 1, mobile: false });
  await evaluate("document.querySelector('dialog').scrollTop=0");
  const screenshot = await call("Page.captureScreenshot", { format: "png", captureBeyondViewport: false });
  await writeFile(path.join(output, "parameters-settings.png"), Buffer.from(screenshot.data, "base64"));
  passed("Settings fit the native minimum width; screenshot saved at 880 x 650");
  assert.equal(report.pageErrors.length, 0, `Browser errors: ${report.pageErrors.join("; ")}`);
  report.passed = true;
} catch (error) {
  report.passed = false;
  report.error = error.stack ?? String(error);
  if (browserOutput) report.browserOutput = browserOutput;
  console.error(report.error);
  process.exitCode = 1;
} finally {
  if (call && socket?.readyState === WebSocket.OPEN) await call("Browser.close").catch(() => {});
  if (socket?.readyState === WebSocket.OPEN) socket.close();
  await Promise.race([closed, pause(2000)]);
  if (browser.exitCode === null && browser.signalCode === null) { browser.kill(); await closed; }
  await rm(profile, { recursive: true, force: true, maxRetries: 15, retryDelay: 100 });
  report.completedAt = new Date().toISOString();
  report.isolatedBrowserClosed = true;
  await writeFile(path.join(output, "parameters-ui-result.json"), JSON.stringify(report, null, 2));
}
