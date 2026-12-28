# ArcMC（MC Launcher）项目记忆手册

本文档记录 **ArcMC**（原名 MC Launcher；内部 crate `mc-launcher`、仓库路径 `d:\Desktop\ArcMC` 与运行期 `%APPDATA%\mc-launcher\` 保持不变以兼容现有数据与 Mojang 白名单）的全局架构、模块索引、运行时目录结构、关键设计决策（ADR）与后续发布/扩展待办，配合根目录的 `AGENTS.md` 防止长对话 `/compact` 或跨会话切换时产生上下文失真。

---

## 1. 项目概览与当前已实现能力

- **技术栈**：Tauri v2（Rust 后端）+ React 19 + TypeScript + Tailwind CSS v4 + Vitest
- **已实现核心模块总表**：
  1. **基础启动器**：微软正版 OAuth（Device Code + PKCE，可配置 Client ID）、离线登录（UUID v3）、第三方 `authlib-injector` / Yggdrasil 外置登录（DPAPI 加密 `secrets.bin`）；Vanilla / Fabric / Forge / NeoForge 安装（BMCLAPI 镜像优先 + 官方回退）；全局与单版本隔离；本机 Java 扫描与兼容匹配；GBK 安全实时游戏日志控制台；可定制主题引擎。
  2. **里程碑 1 核心玩法扩展**：
     - 单版本内容管理工作台（`mods/`、`shaderpacks/`、`resourcepacks/`）：本地扫描、启用/禁用（`.jar` <-> `.jar.disabled`）、导入、删除；Modrinth v2（免 Key）+ CurseForge v1（可选 DPAPI Key）在线搜索、5 种榜单排序、自动加载排行榜、分页、1 级前置依赖自动安装、防重复替换、SHA-512 更新检测与原子升级。
     - 整合包 `.mrpack` 与 CurseForge `.zip` 预览、导入（独立隔离版本）与 `.mrpack` 导出。
     - 全局与单版本三态启动参数覆盖（`--width`/`--height`/`--fullscreen`、自动直连服务器、Win32 `SetWindowTextW` 自定义窗口标题、独显 hints、自定义环境变量）。
     - 智能崩溃日志分析器（300 行环形缓冲 + `crash-reports/` 与 `hs_err_pid*.log` 头尾解析 + 9 类高频规则 + 一键修复跳转）。
  3. **中文搜 Mod 与社区词库**：内置百余条高频 Mod/光影/材质与 80+ 中文玩法词条 + 后台/手动同步 HMCL 社区 `mod.csv` + Modrinth 精确 slug 批量置顶与双语 `zhTitle` 标注。
  4. **Terracotta（陶瓦）P2P 多人联机**：基于 Terracotta v0.4.2（EasyTier + Scaffolding 协议，与 HMCL / PCL CE / FCL 房间码互通，无需管理员权限或 TUN 驱动），支持按需下载（Gitee / CNB / GitHub Release + SHA-512 校验）与离线 `.tar.gz` 导入、房主扫码与房间码展示、访客一键直连启动（不污染已保存配置）、自定义节点、实时日志、联机退出二次确认与 `GET /panic?peaceful=true` 优雅停机。
  5. **WebView2 原生安全锁定**：禁用 DevTools（`MC_LAUNCHER_DEVTOOLS=1` 可临时开启）、禁用浏览器快捷键/缩放/状态栏/内置错误页、前端拦截非输入框右键菜单、浏览器热键及拖放导航。
  6. **自动下载 Java 与安全扫描**：本机 Java 扫描自动跳过 `Oracle\Java\javapath`、`Windows\System32`/`SysWOW64` 等占位代理目录，校验 `java.dll` 存在且绝不直接执行 `javaw.exe -version` 探测；缺少对应主版本 Java 时，经 Mojang `java-runtime/all.json`（BMCLAPI 镜像优先）并发下载并 SHA-1 校验至 `%APPDATA%\mc-launcher\runtimes\java-{major}`，支持启动前自动补齐、Forge/NeoForge 安装前补齐以及首页/设置页一键下载。
  7. **UI 布局重构与细节打磨**：`Sidebar` 窄边分组导航（`游戏与联机` / `外观与设置` + 实时状态徽章）、`HomePage` 仪表盘与快捷操作、`InstanceContentPanel` 全宽分段视图（`已安装` / `在线市场`）、`SettingsPage` 四标签页（`常规与目录` / `Java 与内存` / `窗口与启动` / `网络与密钥`）与深链跳转、双滑块内存范围条（`MemoryRangeSlider`）、Tailwind v4 `@layer components` 悬停高亮修复。
  8. **桌面端动效与微交互系统**：基于合成器友好的 `opacity` / `transform` / `translate` 与 `@starting-style` + `transition-behavior: allow-discrete` 实现页面切换入场、子标签切换、首页交错入场、侧边栏激活指示条、启动按钮光泽扫光、弹窗与右滑抽屉（支持 Esc/点击遮罩关闭）进出场、Toast 弹出以及下载进度条动态扫光，并完整支持 `prefers-reduced-motion`。
  9. **资源管理器风格「查看」详细度切换**：在「版本下载」、本地「已安装内容」与「在线市场」接入 `ViewModeMenu`（紧凑列表 / 平铺 / 详细信息 / 大图标 / 内容详览等），按视图独立持久化至 `localStorage`。
  10. **Mod 一键批量更新、实例游玩时长统计与 CI/Release 流水线**：内容管理检测更新后支持「一键更新全部」顺序批量升级；后端自动记录各实例的 `totalPlaySeconds`、`lastPlayedAt`、`launchCount` 至 `config.json` 并在首页与版本管理卡片展示；`.github/workflows/{ci,release}.yml` 提供 Windows 自动测试与 tag 触发的 Tauri 安装包构建发布。
  11. **在线整合包市场**：下载中心新增「整合包市场」标签，支持 Modrinth / CurseForge 整合包检索、MC 版本/加载器筛选、版本选择与 `install_remote_modpack` 一键下载创建隔离实例。
  12. **常用服务器卡片与实时 Ping**：纯 Rust 实现 Minecraft Server List Ping（TCP + VarInt + MOTD 清洗 + 延迟测量），首页展示常用服务器在线人数/延迟/图标并支持「一键进服」直连。
  13. **3D 皮肤与披风预览**：集成 `skinview3d` 与后端 Mojang/Yggdrasil 皮肤纹理缓存（`%APPDATA%\mc-launcher\cache\skins`），在首页英雄卡与账号管理页实时渲染可拖拽旋转的 3D 角色与披风。
  14. **Windows 系统托盘与桌面快捷方式**：启用 Tauri `tray-icon` 托盘菜单（显示主窗口、打开实时日志、退出）及关闭最小化到托盘选项；支持为单版本创建桌面 `.lnk` 快捷方式并通过 `--launch` 参数直启。
  15. **UI 桌面端布局精修**：首页采用紧凑环境胶囊条与底部粘性启动坞；版本管理卡片接入 Portal 溢出菜单 `ActionMenu`；账号页采用「左 3D 角色舞台 + 右账号切换/添加」双栏布局；常用服务器卡片优化为两行结构；侧边栏统一为「下载中心」。
  16. **应用内 GitHub Release 检查更新与系统代理**：启动时静默检测 `Rainbow2418/ArcMC` 最新 Release，标题栏与设置页「关于与软件更新」支持查看更新日志并一键下载 `.exe`/`.msi` 安装包覆盖安装；支持开启国内加速镜像代理（失败自动回退 GitHub 官方直连）与 BMCLAPI/Mojang/GitHub 实时测速；全局 HTTP 客户端通过 [download/proxy.rs](file:///d:/Desktop/ArcMC/src-tauri/src/download/proxy.rs) 动态读取 Windows 系统代理（`ProxyEnable` / `ProxyServer` / `ProxyOverride`，2 秒缓存并自动绕过本机回环），无需开启 TUN 模式即可直接走 Clash / v2rayN 等系统代理，并支持「跟随系统 / 手动指定 / 直连」三态切换。
  17. **世界存档备份还原、截图画廊、版本克隆重命名与缓存清理**：单版本「内容管理」新增「存档备份」（一键 `.zip` 备份、历史快照防 Zip-Slip 还原、导出、删除）与「游戏截图」（缩略图画廊、大图弹窗、一键复制剪贴板、删除）；版本管理支持查看硬盘占用、一键克隆版本与重命名；设置页支持查看空间占用并一键清理更新安装包缓存、日志/崩溃报告与在线皮肤缓存。
  18. **高清 ArcMC 多分辨率图标与离线自定义皮肤**：重新生成 `32x32`、`128x128`、`256x256` PNG 与 6 层 `icon.ico` 专属桌面图标；账号管理支持离线账号上传本地 `.png` 皮肤、按正版 ID 拉取皮肤及切换 `Steve 经典 / Alex 纤细` 模型。

---

## 2. 代码目录与核心模块索引

### 前端 (`src/`)
- **入口与基础设施**：
  - `src/main.tsx`：React 挂载与 WebView2 防浏览器化事件拦截（右键、热键、Ctrl+滚轮、拖放）。
  - `src/App.tsx`：主框架布局、关闭确认对话框、路由视图切换。
  - `src/api/tauri.ts`：所有 Tauri IPC 命令与事件监听封装。
  - `src/store/appStore.tsx`：全局状态、事件订阅、设置页深链（`settingsTab`）、强退确认（`confirmForceCloseApp`）。
  - `src/types/launcher.ts`：前后端共享 TypeScript 类型定义。
  - `src/styles/theme.css`、`src/styles/themeEngine.ts`：CSS 变量主题引擎、Tailwind v4 `@layer` 玻璃拟态组件样式，以及基于 `linear()` 弹性曲线、`@starting-style` 与 `prefers-reduced-motion` 的桌面端动效系统。
- **页面 (`src/pages/`)**：
  - `HomePage.tsx`：版本英雄卡、4 快捷操作、3 clickable 环境摘要卡、Java 缺失告警与一键下载、底部启动坞。
  - `InstancesPage.tsx`：版本隔离列表、单版本启动/窗口覆盖设置、内容管理入口、整合包导入/导出。
  - `DownloadPage.tsx`：Vanilla / Fabric / Forge / NeoForge 版本检索与安装。
  - `MultiplayerPage.tsx`：Terracotta 下载/导入、房主开房与房间码复制、访客加入与一键直连启动、自定义节点、日志。
  - `AccountsPage.tsx`：微软正版（Device Code / PKCE）、离线账号、外置登录账号管理（不展示明文 Client ID）。
  - `ThemePage.tsx`：内置预设与自定义配色、背景图/模糊度调节。
  - `SettingsPage.tsx`：四标签页设置（常规与目录、Java 与内存、窗口与启动、网络与密钥），含双滑块内存条与脱敏凭据输入。
- **组件 (`src/components/`)**：
  - `TitleBar.tsx`：无边框自定义标题栏（已移除开发期 `Tauri v2` 徽章）。
  - `Sidebar.tsx`：分组导航栏与运行中/联机中徽章。
  - `InstanceContentPanel.tsx`：全宽 `已安装` / `在线市场` 分段工作台（Mod / 光影 / 资源包），支持多详细度视图切换。
  - `ViewModeMenu.tsx`：仿 Windows 资源管理器「查看 ∨」多详细度切换下拉菜单与 `localStorage` 持久化 Hook。
  - `MemoryRangeSlider.tsx`：单轨双滑块最小/最大堆内存选择器。
  - `ConsoleDrawer.tsx`、`DownloadDrawer.tsx`：实时游戏日志与崩溃分析抽屉、下载与 Java 自动安装进度队列抽屉。

### 后端 (`src-tauri/src/`)
- `lib.rs`、`main.rs`、`error.rs`：Tauri 应用装配、WebView2 原生安全锁定、统一错误类型 `LauncherError`。
- `auth/`（`mod.rs`、`microsoft.rs`、`offline.rs`、`yggdrasil.rs`）：三类认证体系实现。
- `config/`（`mod.rs`、`models.rs`、`secrets.rs`）：`config.json` 读写与 Windows DPAPI `secrets.bin` 加密存储。
- `commands/`（`auth.rs`、`config.rs`、`content.rs`、`java.rs`、`launch.rs`、`mod.rs`、`modpack.rs`、`multiplayer.rs`、`theme.rs`、`versions.rs`）：全部 Tauri `#[tauri::command]` 接口。
- `minecraft/`（`mod.rs`、`manifest.rs`、`rules.rs`、`launch.rs`、`installer/{mod,vanilla,fabric,forge}.rs`）：版本清单解析、规则评估、版本安装与进程启动。
- `java/`（`mod.rs`、`download.rs`）：本机 Java 扫描匹配、Mojang/BMCLAPI 运行时自动下载与 SHA-1 校验。
- `download/`（`mod.rs`、`mirror.rs`、`pool.rs`）：镜像改写与并发下载池。
- `content/`（`mod.rs`、`local.rs`、`modrinth.rs`、`curseforge.rs`、`zh_dict.rs`）：本地内容管理、在线市场 API、中文搜 Mod 词典与缓存同步。
- `modpack/mod.rs`：`.mrpack` 与 CurseForge `.zip` 导入导出。
- `crash/mod.rs`：崩溃日志与堆栈智能诊断。
- `multiplayer/mod.rs`：Terracotta 下载/校验/进程守护与状态机。

---

## 3. 运行时本地目录布局

- **`%APPDATA%\mc-launcher\`**（用户本机数据，不进入 Git）：
  - `config.json`：全局设置、账号元数据、主题、Java/内存/启动覆盖与可选自定义 Microsoft Client ID。
  - `secrets.bin`：Windows DPAPI 加密的微软令牌、外置登录令牌与 CurseForge API Key。
  - `cache\mod_dict_zh.csv`：社区中文 Mod 词库缓存（7 天 TTL）。
  - `runtimes\java-{major}`：自动下载的 Java 8 / 17 / 21 运行时目录。
  - Terracotta 运行组件与下载缓存目录。
- **`%TEMP%\terracotta\terracotta.lock`**：Windows 下 Terracotta 守护进程锁文件（2 字节大端监听端口）。

---

## 4. 关键产品与架构决策记录（ADR 摘要）

1. **为什么选择 Tauri v2 + React**：相比纯 Electron 体积更小、内存占用更低，Rust 后端直接承接并发下载、SHA 校验、DPAPI 加密、Win32 API 与子进程守护。
2. **为什么选择 Terracotta v0.4.2 联机**：基于 EasyTier + Scaffolding 协议，零自建服务器成本，无需安装虚拟网卡驱动或管理员权限，且能与 HMCL / PCL CE / FCL 房间码互通。
3. **为什么拆分两个 GitHub 仓库**：公开仓库 `MyMCLauncher` 仅保留纯净 EULA 说明用于 Mojang AppID 白名单审核；完整源码（含离线/外置登录等）保存在开源仓库 `ArcMC`（GPL-3.0），与 `MyMCLauncher` 严格隔离，防止混淆审核规范。
4. **为什么 UI 脱敏 Client ID 且不硬编码**：保护个人 Azure 应用凭据不在界面截图或公开源码中泄露；若后续分发给好友，可在打包构建时通过编译期环境变量 `MC_LAUNCHER_DEFAULT_CLIENT_ID` 注入默认审核通过的 Client ID。
5. **为什么采用全宽内容视图与 Tab 化设置页**：减少深层嵌套滚动条与长页面迷失感，让各高频功能通过首页快捷入口和 `settingsTab` 深链一跳直达。

---

## 5. 后续待办与发布提醒

- **可选扩展与打磨**：详见 [roadmap-and-improvements.md](file:///d:/Desktop/ArcMC/docs/roadmap-and-improvements.md)（如 3D 皮肤预览 `skinview3d`、便携模式 `portable.flag`、系统托盘与定制图标、Quilt / OptiFine 加载器等）。
- **Mojang AppID 白名单**：微软正版登录需等待 Mojang 审核通过后方可使用；白名单通过前可先用离线或外置登录联机游玩。
- **发布打包与仓库同步**：
  - 默认发布流程（本机直出）：先运行前后端测试，随后在 `BypassSandbox: true` 下执行 `npm run tauri build -- --bundles nsis` 生成 `src-tauri/target/release/bundle/nsis/ArcMC_<ver>_x64-setup.exe`，再用 `gh release create` 上传并发布到 `Rainbow2418/ArcMC`；`.github/workflows/release.yml` 仅保留 `workflow_dispatch` 手动触发备选。
  - 开源仓库同步：当需要把最新本地提交同步到 `Rainbow2418/ArcMC` 时再执行 `git push origin main`。
