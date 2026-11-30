# Portkeeper 接入

本项目使用 `D:/ai/service_port_conflict/skills/portkeeper-services/SKILL.md` 定义的前台托管契约。项目负责启动文件与参数转换，Portkeeper 负责分配端口、记录日志及停止进程树。

## 登记信息

- 登记文件：项目根目录 `dev-services.json`。
- 项目 ID：`casual-record`；项目名称：轻录 · Casual Record。
- 工作目录：`D:\ai\casual_record`，两个服务的 `cwd` 都为 `.`。
- 调用程序：本机实际的 `C:\Program Files\nodejs\node.exe`，需要 Node.js 22.12+ 和已安装的项目依赖。
- 真实启动文件：`.dev-services/start.mjs`。入口不会创建 CMD/PowerShell 窗口，不会脱离托管，也不会自动打开浏览器。

| 服务 ID | 作用 | 入口参数 | 命名端口 |
| --- | --- | --- | --- |
| `web` | React 网页预览，无原生 IPC | `--service web --port ${ports.http}` | `http`，登记首选 `3000`（由 `ports request` 分配），冲突策略 `allocate` |
| `desktop` | 标准 Tauri 开发预览，有原生 IPC | `--service desktop --port ${ports.http}` | `http`，登记首选 `3001`（由 `ports request` 分配），冲突策略 `allocate` |

## 启动与端口

对照 `dst_asset_view` 的启动结构，开发预览端口由 Portkeeper 申请分配（web 首选 3000、desktop 首选 3001），两个服务可同时运行、互不干扰。`vite.config.ts`、`npm run dev` 和 Tauri `build.devUrl` 使用相同地址；端口占用时明确失败，不静默换号、不结束占用者。入口验证传入的命名端口必须为 3000/3001（手跑 vite 时默认 1420），并进行绑定预检；Vite 仍启用 `strictPort`。

`desktop` 通过 `scripts/build-windows.cmd --dev` 准备本机 MSVC 环境，再运行标准 `tauri dev`。Tauri 根据已有 `beforeDevCommand: npm run dev` 启动 Vite，不额外创建第二个前端进程，也不注入临时 devUrl/CSP 配置。`web` 直接运行同一 Vite 配置。

React/TSX 与 CSS 由 Vite 热更新；Rust 由 Tauri 监听并重新编译。首次桌面启动需要原生工具链，不需要预先构建 Release EXE。日常修改先检查和测试，需要发布时再运行 `npm run portable`。

Debug 使用项目根目录的 `data/config.json`、`data/webview` 和 `data/Recordings`；原生缓存为标准 `src-tauri/target/debug`，Vite 使用 `node_modules/.vite`。不再维护按端口构建缓存、实例配置覆盖或 `CASUAL_RECORD_DEV_DIRECTORY` 环境变量。便携 Release 仍在 EXE 旁保存 `data` 和 `Recordings`。

双击 `start.bat` 只执行 `.dev-services/preview.mjs`，该客户端检查登记后请求 Portkeeper 启动/复用 `desktop` 的 `preview` 实例。`npm run service:desktop` 和 `npm run service:web` 走同一客户端；它们不直接脱离管理器启动服务。

## 关闭方式

两个服务均没有外部独立资源，不配置 `stop`。在 Portkeeper 中点击停止，或执行 `stop <instanceId>`，由管理器停止该实例的完整进程树。

桌面进程树包括 Node 入口、构建环境脚本、Tauri CLI、Vite、Cargo、原生 EXE 和 WebView2；网页进程树包括 Node 入口、Vite 和 esbuild。日常在 Portkeeper 停止对应实例，统一回收整个进程树。关闭 Portkeeper 窗口本身不等于停止后台服务。

正常停止后保留项目 `data` 和编译缓存，不重置用户配置。不要将 `data`、`node_modules` 或 `src-tauri/target` 打进发行包。

## 本机登记和使用

目前可用 CLI 的绝对路径如下。使用带 `next` 的构建以支持 `ports` 查询，不替换或停止正在承载其他项目的旧 CLI。

```powershell
$pk = 'D:\ai\service_port_conflict\src-tauri\target\debug\portkeeper-cli.exe'
& $pk ports check 3000
& $pk register 'D:\ai\casual_record\dev-services.json'
& $pk start casual-record web preview
& $pk start casual-record desktop preview
& $pk list
& $pk logs '<start 返回的实例 id>'
& $pk stop '<start 返回的实例 id>'
```

先检查每条 JSON 返回的 `ok`，失败时读取 `error`。CLI 输出是 UTF-8。`ports check` 只提供当时的回环 TCP 绑定探测，不预留端口。登记成功和 `processRunning` 分别只表示配置保存和进程存活，不代表页面或桌面界面已经可用。

用户预览使用 `preview` 等稳定实例名，AI 验证使用独立的 `ai-*` 名称。只停止本次新建的 AI 测试实例，不停止复用或用户已有的实例。修改已登记服务的契约前，应先停止对应运行实例，再重新登记。

固定端口被用户 `preview` 占用时，不为 AI 测试停止它。`npm run test:ui` 访问现有页面地址，但启动独立、临时的浏览器配置目录；浏览器预览仅修改会话内设置，不调用桌面配置保存。Rust 测试使用自己的临时目录，测试结束自行删除。

## 已验证与边界

已核对标准链路：入口先启动 Vite（读取入口注入的 `CASUAL_RECORD_PORT`，值为 start 返回的实际端口），再以 `tauri dev --config` 注入同一端口（`beforeDevCommand` 置空、`devUrl`/`devCsp` 指向该端口）；入口只用传入值，被占时报错退出、不换号、不杀进程；Debug 开发窗口与配置 IPC 正常，使用项目的 `data`。新的参数范围、旧配置兼容和持久化由 `npm test` 验证；交互、非法输入、策略切换、默认恢复与最小宽度由 `npm run test:ui` 验证。

界面回归结果与截图位于 `release/qa/parameters-ui-result.json`、`release/qa/parameters-settings.png`，本机原生测试记录位于 `release/qa/parameters-native-result.json`。`release/qa/desktop-hmr-*.json` 是此前动态端口实现的历史验证记录，不代表当前支持多实例。

桌面开发预览需要系统 WebView2、Rust MSVC 工具链、Visual C++ Build Tools 和 Windows SDK；不需要预先构建便携 EXE。当前应用仍是界面骨架，录制引擎未接入。Portkeeper 当前不提供日志轮转、实例权限隔离或自动恢复；本入口不接管项目外的进程或独立资源。
