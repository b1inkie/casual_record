import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const root = fileURLToPath(new URL("../", import.meta.url));
const cli = process.env.PORTKEEPER_CLI
  ?? "D:/ai/service_port_conflict/src-tauri/target/debug/portkeeper-cli.exe";

function request(args) {
  const result = spawnSync(cli, args, { cwd: root, encoding: "utf8", windowsHide: true });
  let response;
  try { response = JSON.parse(result.stdout.trim()); }
  catch { throw new Error(result.error?.message || result.stderr || result.stdout || "Portkeeper 未返回有效 JSON。"); }
  if (result.status !== 0 || !response.ok) {
    throw new Error(response.error || result.stderr || "Portkeeper 请求失败。");
  }
  return response.data;
}

function normalized(project) {
  return {
    schemaVersion: project.schemaVersion,
    id: project.id,
    name: project.name,
    root: project.root.replace(/^\\\\\?\\/, "").replaceAll("\\", "/").toLowerCase(),
    services: project.services.map(service => ({
      id: service.id,
      name: service.name,
      cwd: service.cwd,
      program: service.program,
      args: service.args,
      ports: service.ports.map(port => ({ name: port.name, preferred: port.preferred, onConflict: port.onConflict })),
      env: service.env ?? {},
      stop: service.stop ?? null,
    })),
  };
}

try {
  const { values } = parseArgs({
    options: { service: { type: "string", default: "desktop" } },
    strict: true,
    allowPositionals: false,
  });
  if (!["desktop", "web"].includes(values.service)) throw new Error("--service 必须为 desktop 或 web。");
  if (!existsSync(cli)) throw new Error("找不到 Portkeeper CLI，请通过 PORTKEEPER_CLI 指定其实际路径。");
  const configPath = fileURLToPath(new URL("../dev-services.json", import.meta.url));
  const definition = JSON.parse(readFileSync(configPath, "utf8"));
  const existing = request(["projects"]).find(project => project.id === definition.id);
  if (!existing || JSON.stringify(normalized(existing)) !== JSON.stringify(normalized(definition))) {
    const running = request(["list"]).filter(instance =>
      instance.projectId === definition.id && !["stopped", "failed", "exited"].includes(instance.status));
    if (running.length) throw new Error("登记配置有变化，请先在 Portkeeper 中停止本项目已有实例，再重新启动。");
    request(["register", configPath]);
  }
  console.log(JSON.stringify(request(["start", definition.id, values.service, "preview"]), null, 2));
  console.log("已交由 Portkeeper 启动。首次桌面编译请查看管理器日志；关闭服务请在管理器中停止对应实例。");
} catch (error) {
  console.error(`[casual-record] ${error.message}`);
  process.exitCode = 1;
}
