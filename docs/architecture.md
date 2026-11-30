# 轻录 · 架构约定

对照 `D:/ai/dst_asset_view` 的职责分层和标准 Tauri 开发链路整理。产品仍为 Windows 便携 EXE/ZIP；配置、缓存和默认录像随程序目录携带。

## 分层

- `src/core/settings.ts`：纯 TypeScript 配置模型、默认值、参数范围和摘要。不依赖 React、Tauri 或 DOM。
- `src/core/themes.ts`、`src/themes.css`：五套主题的类型/清单与语义颜色令牌。APOLLO 用中性黑色分层（主画布 #080808、卡片 #161616、控件 #202020），银灰文字与金色（#e0b64d / #c79b38）点缀；录制选项为独立面板，勾选框使用金色，分区线和保存位置保留短金线。太阳射线、静态刻度、选中短线、菱形标记与局部角标代替重复金框；不铺金色背景、不染正文、不加大面积渐层或光晕。录制刻度 SVG 仅在 APOLLO 下挂载，作为静态装饰设置 aria-hidden 和 pointer-events:none；其他细节限定到该主题，其他配色保持原样。
- `src/settings/ThemeDialog.tsx`：主题预览和单选，复用通用 Dialog 的关闭与焦点行为。
- `src/desktop/bridge.ts`：集中封装 Tauri IPC、版本读取与原生目录对话框；不管理界面状态。
- `src/settings/useRecorderSettings.ts`：加载配置、串行保存队列、保存状态和错误处理。只提交完整、有效的配置快照。
- `src/layout/AppLayout.tsx`：应用头部、底部及布局。
- `src/recording/RecordingWorkspace.tsx`：录制范围、音频选项、输出位置和当前参数摘要。
- `src/settings/SettingsDialog.tsx`：帧率、编码策略、画质或目标比特率、鼠标选项与默认恢复。
- `src/ui`：通用开关和数值输入控件。数值输入保留编辑草稿，提交前校验；无效草稿不写入配置。
- `src/App.tsx`：组合布局、录制工作区、设置弹窗与设置 hook。
- `src-tauri/src/settings.rs`：Rust 配置结构、默认值、反序列化与参数校验。
- `src-tauri/src/portable.rs`：开发/发行目录定位、配置读取、损坏配置警告、互斥访问与临时文件替换保存。
- `src-tauri/src/commands.rs`：Tauri command 白名单，仅转换 IPC 调用，不承载界面或存储细节。
- `src-tauri/src/lib.rs`：注册插件、状态与命令，在创建 WebView 前设置数据目录，再创建原生窗口。

录制引擎尚未接入。后续采集、音频、编码与文件写入放在 Rust 侧；React 通过命令和状态事件控制，不经普通 JSON IPC 搬运视频帧。

## 录制参数契约

配置仍使用 camelCase JSON，已有键和品质档位保持兼容：

| 字段 | 含义 | 默认值 | 有效值 |
| --- | --- | --- | --- |
| `frameRate` | 目标帧率 | `30` | 1–240 之间的整数 |
| `rateControl` | 编码优先策略 | `quality` | `quality` / `bitrate` |
| `quality` | 品质优先的画质档位 | `balanced` | `compact` / `balanced` / `high` |
| `bitrate` | 码率优先的目标比特率，单位 bit/s | `12000000` | `100000`–`500000000` |

界面统一以 kbps 编辑和显示码率，范围 100–500000 kbps，默认 12000 kbps；乘以 1,000 并四舍五入到整数 bit/s 保存。两种策略保留各自的参数，切换不会清除另一种策略的选择。旧配置没有 `rateControl`、`bitrate` 时使用默认值，不改变原有帧率或画质。

帧率与码率在回车或失去焦点时提交；空值、越界和小数帧率均保留为无效草稿并提示错误，不覆盖最后的有效设置。“完成”会阻止带无效数值的弹窗提交；恢复默认会清除草稿错误。

当前只能设置与保存参数，尚不能验证编码器是否接受指定参数，不能把界面配置测试当作实际录制验收。

## 主题偏好

`theme` 与录制设置一起保存，可选 `obsidian`（默认）、`paper`、`dusk`、`sand`、`apollo`。Rust 枚举拒绝未知值，旧配置缺少字段时自动补默认。切换仅更新主题，不改变输出参数、预设和保存目录；输出参数恢复默认也保留当前主题。桌面端沿用串行 IPC 保存，浏览器预览单独用 localStorage 保存主题，不写桌面配置。`App.tsx` 将所选主题写到 `html[data-theme]`，让原生 dialog 顶层和独立提示层同样继承配色；根页面背景仍保持透明，不影响窗口圆角。
## 开发启动

日常通过 Portkeeper 启停，项目 ID 为 `casual-record`。双击 `start.bat` 或执行 `npm run service:desktop`，由 `.dev-services/preview.mjs` 请求启动/复用 `preview`；管理器调用 `.dev-services/start.mjs`。

桌面入口准备 MSVC 环境后执行标准 `tauri dev`。Tauri 的 `beforeDevCommand` 负责运行 `npm run dev`，Vite 与 `devUrl` 固定使用 `http://127.0.0.1:1420`。冲突策略为 `fail`，网页与桌面预览互斥，保持一个开发实例。不再生成动态端口覆盖配置，不按端口复制构建缓存。

React/CSS 由 Vite 热更新，Rust 由 Tauri 重新编译。Debug 使用项目根目录 `data/config.json`、`data/webview`、`data/Recordings`；编译缓存位于标准 `src-tauri/target/debug`。

## 便携发行

Release 数据路径独立于开发目录，始终由当前 EXE 所在目录推导：

```text
CasualRecord-portable-x64/
  CasualRecord.exe
  README.txt
  data/
    config.json
    webview/
  Recordings/
```

配置写入经过 Rust 校验、互斥锁、临时文件写入和替换；损坏配置保留原文件并提示。自选输出目录仍保存绝对路径。打包脚本只将 EXE 与 README 放入 ZIP，不附带本机配置或 WebView 缓存。

## 验证与发布顺序

1. `npm run build`：TypeScript 检查与前端构建。
2. `npm test`：Rust 参数范围、旧配置兼容、序列化、持久化、损坏文件保护和目录布局测试。
3. 先通过 Portkeeper 启动预览，再执行 `npm run test:ui`：使用临时 Chrome/Edge 会话检查真实 DOM 交互、非法输入、两种策略切换、默认恢复及最小宽度。
4. 本地桌面检查 IPC、原生路径和开发窗口行为。不要停止用户已有的 `preview` 或用其配置做破坏性回归。
5. 测试通过后，需要发布时再执行 `npm run portable`；功能修改不自动触发便携打包。

界面回归不依赖额外 npm 包，使用本机 Chrome/Edge 和 CDP。可通过 `CASUAL_RECORD_TEST_BROWSER` 指定浏览器，`CASUAL_RECORD_TEST_URL` 指定已有预览 URL。测试浏览器与临时配置目录在结束后清理，结果与截图写入 `release/qa`。
