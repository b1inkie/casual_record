# 轻录 · Casual Record

一个以小体积、精致界面和随手录制为目标的 Windows 便携工具。

## 已确定的技术选型

- Tauri 2 + React + TypeScript，Rust 承担桌面集成和后续录制内核。
- 复用系统 WebView2，不随包附带浏览器或 WebView2 离线安装器。
- 首版交付便携 EXE 和 ZIP，无安装器、无管理员权限要求、不设置自启动。
- 使用系统中文字体与内联 SVG，不打包中文字体、图标库、视频素材或云服务 SDK。
- 后续采集优先 Windows Graphics Capture，编码优先 Media Foundation 硬件编码；尚未接入。

## 当前状态

**当前为界面和便携架构预览，尚不能实际录屏。** 录制入口明确禁用，不模拟录制状态。

已实现：录制模式选择、音频与鼠标选项、自定义帧率、品质优先/码率优先、可自定义目标比特率、原生输出目录选择、配置自动保存、便携目录内 WebView 用户数据，以及曜石黑/雾白/暮蓝/暖砂/APOLLO · 太阳神五套主题。浏览器预览不写入便携配置文件，仅将主题偏好保存在当前浏览器。

录制引擎、实际显示器/窗口选择、框选遮罩、暂停与停止、托盘和全局快捷键尚待实现。

### 录制参数

- 帧率：自定义 1–240 FPS 整数，回车或移开焦点提交。
- 品质优先：选择小体积、均衡画质或高画质，以选定画质为目标。
- 码率优先：输入 100–500000 kbps，支持小数；配置内部使用整数 bit/s 保存。
- 两种策略各自保留参数。空值、越界值和小数帧率会显示错误，并保留上次有效配置。
- 旧配置缺少的新字段自动使用品质优先、12000 kbps 默认值，保留已有帧率和画质选择。录制引擎尚未接入，这些参数目前用于界面和配置验收。

### 更换主题

侧栏底部“更换主题”位于“关于轻录”上方。点选主题即生效，覆盖主界面、弹窗、下拉与提示；桌面端通过原有保存队列写入 `data/config.json` 的 `theme` 字段，重启后恢复。旧配置默认使用曜石黑，自定义输出的“恢复默认”保留主题偏好。浏览器预览只保存主题到 localStorage，不冒充桌面配置。

APOLLO · 太阳神以黑色分层与银灰文字为主，卡片、内容底和控件保持不同明度；金色勾选框与分区短线点缀其中。太阳射线标志、静态录制刻度盘、选中短线、菱形标记与局部角标组成统一细节，避免反复套整圈金框；不铺金色背景、不染正文、不加大面积渐层或光晕。主题专属细节只在 APOLLO 下生效，不影响其他配色。

配色集中在 `src/themes.css`，主题清单和类型在 `src/core/themes.ts`。`npm run test:themes` 使用已有预览地址运行隔离浏览器回归（通过 `CASUAL_RECORD_TEST_URL` 指定实际 URL）。
## 开发

需要 Node.js 22.12+、Rust MSVC 工具链、Visual C++ Build Tools、Windows SDK 和 WebView2。

```powershell
npm ci
npm run service:desktop # 通过 Portkeeper 启动/复用桌面 preview
npm run build           # TypeScript 检查与前端构建，不打包桌面程序
npm test                # Rust 参数、配置兼容和持久化测试
npm run test:ui         # 已有预览服务下运行隔离浏览器交互测试
```

先通过检查和测试；需要发布时再运行 `npm run portable` 生成便携 EXE/ZIP，日常功能修改不自动打包。代码分层和数据契约见 [架构说明](docs/architecture.md)。

发布结果：`release/CasualRecord-portable-x64/` 和 `release/CasualRecord-portable-x64.zip`。
开发依赖与 `src-tauri/target` 均不属于发布包。

## Portkeeper 启动与关闭

日常预览已接入 Portkeeper，项目 ID 为 `casual-record`，登记文件为根目录的 `dev-services.json`。在管理器中选择本项目后，可启动：

- `web`：网页开发预览，支持热更新；浏览器中没有原生 IPC。
- `desktop`：标准 Tauri 开发预览，由 `tauri dev` 通过 `beforeDevCommand` 启动 Vite。React/CSS 热更新，Rust 修改自动重新编译；无需预先构建便携 EXE。

两者使用命名端口 `http`（web 首选 3000、desktop 首选 3001，由 Portkeeper `ports request` 分配后登记，冲突策略 `allocate`）。入口只用管理器传入的端口，被占时报错退出、不换号、不杀进程。网页与桌面服务可同时运行，不自动换端口或关闭占用者。

统一入口为 `.dev-services/start.mjs`，由本机 `C:\Program Files\nodejs\node.exe` 在项目根目录调用。两个服务均前台托管；关闭时在 Portkeeper 点击停止，由管理器清理完整进程树，无需额外停止脚本。

双击 `start.bat` 或运行 `npm run service:desktop` 均通过 `.dev-services/preview.mjs` 请求管理器启动/复用 `preview`。Debug 原生构建缓存使用标准 `src-tauri/target/debug`，Vite 缓存使用 `node_modules/.vite`，开发数据使用项目根目录的 `data`。用户预览与 AI 临时服务使用不同实例名；端口被用户预览占用时，界面回归可复用页面地址并使用独立浏览器会话。CLI 路径、完整调用参数、登记命令和关闭方式见 [Portkeeper 接入说明](.dev-services/README.md)。

## 便携数据

Rust 在创建任何 WebView 前确定数据目录。便携发行版使用 EXE 旁的 `data/config.json`、`data/webview` 和 `Recordings`；Debug 开发版使用项目根目录的 `data/config.json`、`data/webview` 和 `data/Recordings`，与便携发行目录分开。

```text
CasualRecord-portable-x64/
  CasualRecord.exe
  README.txt
  data/
    config.json     # 首次保存配置时生成
    webview/        # WebView2 创建的用户数据
  Recordings/       # 默认录像目标，录制接入后再创建
```

配置由 Rust 端读取、校验并通过临时文件替换写入，不通过 localStorage 伪装便携配置。前端按操作顺序串行保存，避免并发写入旧配置覆盖新配置。首次启动会创建 WebView 用户数据，移动或删除目录前需要退出程序。

自定义输出路径按绝对路径存储，默认路径则随 EXE 所在目录解析。外部路径换机器后可能需要重新选择。
程序目录必须可写。共享 WebView2 的安装、更新和 Windows 自身的使用记录不受应用目录布局控制，不承诺系统零痕迹。

## 体积策略

Release 启用 LTO、单代码生成单元、体积优化和符号剥离；Windows 使用静态 CRT，降低额外 VC 运行库依赖。发布脚本报告 EXE 和 ZIP 的实际大小，体积以实际发布构建为准。

后续接入录制内核后重新测量体积、待机与录制资源占用，不以当前界面骨架大小代表最终成品。
