// Portkeeper-managed entry: node .dev-services/start.mjs --service web|desktop --port <port> --instance <instanceId>
// The port comes from the manager at start time (the value requested via `ports request` and registered as
// `preferred`). This file applies exactly that value; it never picks another port. If the port is taken at start
// time, the allocation cannot be honoured: fail with an explanation, never switch ports and never kill anything.
// Runs in the foreground, never detaches.
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import net from "node:net";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const host = "127.0.0.1";

function fail(message) {
  console.error(`[casual-record] 启动失败：${message}`);
  process.exit(1);
}

function parsePort(value) {
  if (value === undefined) fail("缺少 --port。本入口只使用管理器传入的端口，不自行选择端口。");
  const port = Number(value);
  if (!Number.isInteger(port) || port < 1 || port > 65535) fail(`--port 不是有效端口：${value}`);
  return port;
}

async function assertPortFree(port) {
  await new Promise((resolve, reject) => {
    const probe = net.createServer();
    probe.once("error", error => reject(new Error(`端口 ${port} 已被占用，不会换端口也不会关闭任何进程（登记时已确认可用，请检查是哪个项目越界占用了它）：${error.message}`)));
    probe.listen(port, host, () => probe.close(resolve));
  });
}

function spawnChild(command, args, env, label) {
  const child = spawn(command, args, { cwd: root, stdio: "inherit", windowsHide: true, detached: false, env });
  child.once("error", error => {
    console.error(`[casual-record] ${label} 启动失败：${error.message}`);
    process.exitCode = 1;
  });
  return child;
}

function forwardSignals(children) {
  const stop = signal => {
    for (const child of children) if (child.exitCode === null && !child.killed) child.kill(signal);
  };
  process.on("SIGINT", () => stop("SIGINT"));
  process.on("SIGTERM", () => stop("SIGTERM"));
}

async function start() {
  const { values } = parseArgs({
    options: {
      service: { type: "string", default: "desktop" },
      port: { type: "string" },
      instance: { type: "string" },
      help: { type: "boolean", default: false },
    },
    strict: true,
    allowPositionals: false,
  });
  if (values.help) {
    console.log("node .dev-services/start.mjs --service desktop|web --port <port> [--instance <instanceId>]");
    return;
  }
  if (!["desktop", "web"].includes(values.service)) fail("--service 必须为 desktop 或 web。");
  if (values.service === "desktop" && process.platform !== "win32") fail("desktop 服务当前只支持 Windows。");

  const port = parsePort(values.port);
  const vite = path.join(root, "node_modules", "vite", "bin", "vite.js");
  const tauri = path.join(root, "node_modules", "@tauri-apps", "cli", "tauri.js");
  if (!existsSync(vite) || (values.service === "desktop" && !existsSync(tauri))) {
    fail("项目依赖缺失，请先运行 npm ci。");
  }
  await assertPortFree(port).catch(error => fail(error.message));

  const url = `http://${host}:${port}`;
  const ws = `ws://${host}:${port}`;
  const env = { ...process.env, CASUAL_RECORD_PORT: String(port) };
  console.log(`[casual-record:${values.service}] URL=${url}/ (port ${port} from Portkeeper${values.instance ? `, instance ${values.instance}` : ""})`);

  // Vite is always started by this entry so the port is applied exactly once (vite.config.ts reads CASUAL_RECORD_PORT).
  const viteChild = spawnChild(process.execPath, [vite], env, "Vite");
  forwardSignals([viteChild]);
  viteChild.once("exit", (code, signal) => {
    console.log(`[casual-record:${values.service}] Vite exit=${code}, signal=${signal}`);
    process.exitCode = code ?? 1;
  });
  if (values.service === "web") {
    console.log("React/CSS 由 Vite 热更新；Portkeeper 负责停止完整前台进程树。");
    return;
  }

  // Desktop: Tauri attaches to the Vite we just started instead of launching its own (beforeDevCommand disabled),
  // and the dev CSP must name the allocated port for HMR websocket connections.
  const tauriConfig = JSON.stringify({
    build: {
      beforeDevCommand: "",
      devUrl: url,
    },
    app: {
      security: {
        devCsp: `default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src ipc: http://ipc.localhost ${url} ${ws}`,
      },
    },
  });
  const tauriChild = spawnChild(process.execPath, [tauri, "dev", "--config", tauriConfig], env, "Tauri");
  forwardSignals([tauriChild]);
  tauriChild.once("exit", (code, signal) => {
    console.log(`[casual-record:${values.service}] Tauri exit=${code}, signal=${signal}`);
    if (viteChild.exitCode === null) viteChild.kill();
    process.exitCode = code ?? 1;
  });
}

start().catch(error => fail(error.message));
