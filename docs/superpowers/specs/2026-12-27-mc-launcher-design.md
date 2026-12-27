# Minecraft 启动器设计文档（Tauri v2）

日期：2026-12-27  
状态：已确认

## 1. 背景与目标

打造一款面向 Windows 平台、**个人日常自用**的高颜值轻量级 Minecraft 启动器。启动器需要打开即用、常驻内存低、海量资源文件下载快，同时完整支持主流三种登录方式、主流 Mod 加载器一键安装、版本隔离、本机 Java 自动识别、自定义内存与高度可定制的个性主题。

### 核心目标（Goals）
1. **三种账号登录体系**：
   - **正版登录**：微软 OAuth 2.0 登录链路（Microsoft -> Xbox Live -> XSTS -> Minecraft Services），支持 **Device Code Flow（设备码）** 与 **Authorization Code Flow + PKCE（本地回环回调）** 两种标准 OAuth 流程，支持自定义 Client ID 与可选 Redirect URI，支持令牌自动静默刷新。
   - **离线登录**：自定义用户名，按标准算法生成确定性离线 UUID（`OfflinePlayer:<name>` 的 UUID v3）。
   - **第三方外置登录**：完整兼容 `authlib-injector` / Yggdrasil 协议（如 LittleSkin、Blessing Skin 等皮肤站），支持 ALI 响应头自动发现 API 地址、账号密码登录、多角色选择，启动时自动下载缓存 `authlib-injector.jar` 并注入 `-javaagent` 与预取 Base64 元数据。
2. **完整游戏版本下载与加载器安装**：
   - 支持 **原版（正式版 / 快照 / 远古版）**、**Fabric**、**Forge**、**NeoForge** 的下载与安装。
   - 支持 **官方源** 与 **BMCLAPI 国内镜像源** 切换，镜像异常或 404 时自动回退到官方源。
   - 支持扫描并启动目标 `.minecraft` 目录下已有的本地版本（含已有 Mod 版本）。
3. **版本隔离（Version Isolation）**：
   - 支持全局默认策略与单版本独立覆盖（跟随全局 / 开启隔离 / 关闭隔离）。
   - 开启隔离时，游戏目录 `gameDir` 指向 `<mc_root>/versions/<version_id>/`（存档、Mod、配置、截图、资源包均按版本隔离）；关闭时指向 `<mc_root>/`。
4. **自动扫描本机 Java**：
   - 自动检索 Windows 注册表、环境变量（`PATH`、`JAVA_HOME`）、常见安装目录（Oracle、Adoptium/Temurin、Zulu、BellSoft、Microsoft OpenJDK、`~/.jdks`、Scoop 以及官方 Minecraft 内置 runtime）。
   - 解析每个 Java 的完整版本号、主版本号、厂商与位数（64 位优先），并按目标 MC 版本的 `javaVersion.majorVersion` 自动推荐并匹配最合适的 Java，同时允许全局/单版本手动指定路径。
5. **自定义内存与 JVM 参数**：
   - 读取并展示本机总内存与可用内存，支持自动内存分配或手动设置最小/最大堆内存（`-Xms` / `-Xmx`），支持全局默认与单版本独立覆盖，以及额外自定义 JVM 参数。
6. **个性主题系统**：
   - 支持深色 / 浅色 / 跟随系统模式、内置精选主题预设与自定义主题色（取色器/Hex）。
   - 支持导入本地图片作为自定义背景图，可实时调节背景模糊度、暗化遮罩透明度与卡片毛玻璃透明度，配置即时生效并持久化。
7. **顺手的游戏启动与日志体验**：
   - 完整解析新版 `arguments` 与旧版 `minecraftArguments` 规则、自动解压 natives、拼接 classpath 并启动游戏进程。
   - 提供实时游戏日志控制台（按级别着色、搜索/过滤、一键复制、强制结束进程）与崩溃提示。

### 非目标（Non-Goals）
- 不内置 CurseForge / Modrinth 在线 Mod、整合包或光影商店搜索下载功能（提供快捷按钮打开对应版本的 `mods/` 与版本目录，由用户自行放入）。
- 不做跨平台 macOS / Linux 适配与打包（专注 Windows 10/11 x64 体验）。
- 不做在线皮肤/披风编辑上传、联机穿透、社区资讯流或自动更新器。

### 反目标（Anti-Goals）
- **禁止明文落盘敏感凭据**：微软 refresh/access token 与外置登录 accessToken 严禁明文写入普通 JSON 文件，必须使用 Windows DPAPI 加密后存储。
- **禁止硬编码他人启动器的微软 Client ID**：正版登录必须使用用户在设置中填入的合规 Client ID，并在界面如实说明 Mojang 白名单审核要求（`aka.ms/mce-reviewappid`）。
- **禁止阻塞界面线程**：下载、校验、Java 探测、Forge/NeoForge 处理器执行等耗时操作全部在 Rust 异步任务中运行，通过事件推送进度。
- **禁止留下残缺损坏文件**：所有文件下载必须写入 `.part` 临时文件并校验 SHA-1 通过后再原子重命名。

---

## 2. 技术方案对比与选型

前期对比了三条真实主流 Minecraft 启动器技术路线：

| 方案 | 特点与取舍 | 结论 |
| :--- | :--- | :--- |
| **路线 A：Tauri v2 (Rust + React/TypeScript)** | 启动秒开、常驻内存 ~40MB、安装包 ~10MB；Rust 异步并发下载海量小文件极快；Web/CSS 做个性主题表现力顶级；代价是 Forge/NeoForge 安装器管道需在 Rust 侧仔细实现，本机需补装 VS C++ Build Tools。 | **用户选定** |
| **路线 B：C# (.NET 8) + WPF** | Windows 原生手感好、内存低，且有 `CmlLib`/`MinecraftLaunch` 等现成 MC 内核；但复杂动态个性主题的开发灵活度略逊于 Web/CSS。 | 未选 |
| **路线 C：Electron + React + `@xmcl/*`** | 开发最快、现成 JS MC 库成熟且主题同样好用；但常驻内存 ~180MB、包体 ~100MB，较重。 | 未选 |

**选定路线 A（Tauri v2 + Rust + React/TypeScript）**，满足自用场景下「极速轻量 + 高颜值个性主题 + 高速并发下载」的最高综合体验。

---

## 3. 约束与环境前提

- **操作系统**：Windows 10 / 11 (x64)，本机已安装 WebView2 运行时与 Rust 工具链（`stable-x86_64-pc-windows-msvc`）及 Node.js v26。
- **操作系统与编译环境**：Windows 10 / 11 (x64)，本机已安装 WebView2 运行时、Rust 工具链（`stable-x86_64-pc-windows-msvc`）、Node.js v26 与 Visual Studio Build Tools 2022/2026（确认已勾选「使用 C++ 的桌面开发」负载即可编译）。
- **微软正版 OAuth 与 Mojang 白名单约束**：Mojang 对 `POST https://api.minecraftservices.com/authentication/login_with_xbox` 强制校验应用白名单（需通过 `aka.ms/mce-reviewappid` 审核的 Azure Entra Client ID）。因此本启动器不内置第三方 Client ID，而是在设置中支持用户配置合规 Client ID、选择 OAuth 模式（Device Code 或 Authorization Code + PKCE 本地回调）及可选 Redirect URI。开发与验收阶段通过完整 HTTP Mock 集成测试验证正版登录与刷新全链路；填入已过审 Client ID 后可直接用于真机登录。
- **Forge 历史版本边界**：完整支持现代 Forge（1.12.2+ 的 `install_profile.json` v2 处理器管道）与全部 NeoForge 版本，并兼容更早期 Forge（1.12.2 之前无 processors 的经典 `install_profile.json` v1 提取模式）。

---

## 4. 系统架构与模块设计

整体采用经典的 **Tauri v2 前后端分层架构**：前端专注 UI 渲染、状态展示与主题引擎；Rust 后端负责全部 I/O、网络、安全加密、协议解析与子进程管理，通过 Tauri Commands（请求/响应）和 Events（进度/日志流）通信。

### 4.1 目录结构规划

```text
MC-Launcher/
├── src/                        # React + TypeScript + Vite 前端
│   ├── styles/                 # 全局样式与 CSS 变量主题引擎
│   ├── store/                  # 前端全局状态（账号、版本、下载队列、设置、主题）
│   ├── api/                    # Tauri invoke 与 event listener 封装层
│   ├── pages/
│   │   ├── HomePage.tsx        # 主页：当前账号、版本选择、一键启动、快捷状态
│   │   ├── InstancesPage.tsx   # 本地版本列表、单版本设置（隔离/Java/内存/打开目录）
│   │   ├── DownloadPage.tsx    # 版本下载中心（原版 + 可选挂载 Fabric/Forge/NeoForge）
│   │   ├── AccountsPage.tsx    # 正版 / 离线 / 第三方外置账号管理与切换
│   │   ├── ThemePage.tsx       # 个性主题工作台（明暗、配色、壁纸、模糊/透明度）
│   │   └── SettingsPage.tsx    # 全局设置（.minecraft 路径、Java 扫描、内存、镜像、微软 Client ID）
│   └── components/
│       ├── TitleBar.tsx        # 无边框自定义标题栏
│       ├── Sidebar.tsx         # 左侧导航栏 + 活动下载角标
│       ├── DownloadDrawer.tsx  # 实时下载任务队列与速度面板
│       └── ConsoleDrawer.tsx   # 实时游戏日志与进程控制面板
└── src-tauri/                  # Rust 后端
    └── src/
        ├── main.rs / lib.rs    # Tauri 应用初始化、状态注册、窗口设置
        ├── config/             # 配置持久化（config.json）与 DPAPI 加密凭据存储（secrets.bin）
        ├── auth/
        │   ├── offline.rs      # 离线 UUID v3 生成与账号构建
        │   ├── microsoft.rs    # Device Code / Auth Code (PKCE) -> Xbox Live -> XSTS -> MC Services 链路与刷新
        │   └── yggdrasil.rs    # ALI 发现、外置认证/刷新、authlib-injector 下载与元数据预取
        ├── java/               # Windows 注册表/目录/PATH 扫描、版本探测与 MC 版本自动匹配
        ├── download/           # Tokio 限流并发下载池、SHA-1 校验、原子写入、BMCLAPI 镜像改写与回退
        ├── minecraft/
        │   ├── manifest.rs     # 版本清单拉取、本地版本扫描、inheritsFrom 继承合并
        │   ├── rules.rs        # Mojang OS/Arch/Feature 规则引擎
        │   ├── installer/
        │   │   ├── vanilla.rs  # 原版 client/libraries/assets/logging 安装
        │   │   ├── fabric.rs   # Fabric Meta 查询与 profile JSON 安装
        │   │   └── forge.rs    # Forge & NeoForge installer JAR 解包、Maven 补全与 Java 处理器执行
        │   └── launch.rs       # Natives 解压、classpath 拼接、参数模板替换、进程启动与日志流转发
        └── commands/           # 暴露给前端的 Tauri IPC 命令层
```

### 4.2 核心流程设计

#### A. 账号认证与安全存储
- **账号元数据**存放在 `%APPDATA%\mc-launcher\config.json`（仅含 ID、账号类型、用户名、UUID、皮肤头像 URL、外置服务器地址、当前激活账号 ID，不含任何敏感 token）。
- **敏感凭据**（微软 `access_token`、`refresh_token`、外置 `accessToken`、`clientToken`）统一序列化为 JSON 后调用 Windows `CryptProtectData`（DPAPI，当前用户作用域）加密写入 `%APPDATA%\mc-launcher\secrets.bin`。
- **微软正版两种 OAuth 流程**：
  - **Device Code Flow**：调用 `login.microsoftonline.com/consumers/oauth2/v2.0/devicecode`，向前端展示用户码与验证链接并异步轮询换取令牌。
  - **Authorization Code + PKCE**：在 Rust 侧临时监听本地回环地址（默认 `http://127.0.0.1:<port>/callback`，支持自定义 Redirect URI），打开系统浏览器完成授权并捕获授权码换票。
  - 两种流程拿到微软令牌后，复用同一套 `Xbox Live -> XSTS -> Minecraft Services -> Entitlement & Profile` 认证与静默刷新管道。
- **启动前自动校验刷新**：启动游戏前若为正版账号且 MC token 临近/已过期，自动用 `refresh_token` 静默换票；若为外置账号，调用 `/authserver/validate`，失效则自动尝试 `/authserver/refresh`，失败再提示用户重新输入密码。
- **外置登录注入**：自动缓存最新版 `authlib-injector.jar` 到 `%APPDATA%\mc-launcher\cache\authlib-injector.jar`（支持 BMCLAPI 镜像），启动时自动注入 `-javaagent:<jar>=<api_url>` 与 `-Dauthlibinjector.yggdrasil.prefetched=<base64_meta>`。

#### B. 下载引擎与镜像策略
- 使用 `tokio` + `reqwest` + `Semaphore` 构建有界并发下载池（默认并发数 32，可在设置中调整 8–64），支持任务取消与失败指数退避重试（默认 3 次）。
- **镜像替换器**：
  - 官方源与 BMCLAPI（`https://bmclapi2.bangbang93.com`）一键切换。
  - 自动映射 Mojang version manifest、libraries、assets、Fabric Meta/Maven、Forge/NeoForge Maven 以及 `authlib-injector` 下载地址。
  - 启用 BMCLAPI 时，单文件若返回 404/5xx 或网络超时，自动回退至官方原始 URL 重试，确保新版本或冷门库不会卡死。
- 通过 Tauri Event（`download://progress`）节流推送当前阶段（解析清单 / 下载核心 / 下载依赖 / 下载资源 / 运行加载器处理器）、已完成文件数、总文件数、字节进度与实时下载速度。

#### C. 版本安装（Vanilla + Fabric + Forge + NeoForge）
- 在下载中心选择任意 MC 版本后，可在安装弹窗中：
  - 选择「纯原版」或附加「Fabric / Forge / NeoForge」及具体加载器版本；
  - 自定义安装后的版本名称（默认如 `1.21.4` 或 `1.21.4-Fabric-0.16.10`）。
- **安装管道**：
  1. **Vanilla**：下载版本 JSON -> 下载 client.jar -> 按 Windows 规则筛选并并发下载 libraries & natives -> 下载 assetIndex 及所有缺失/哈希不符的 asset objects -> 下载 logging 配置。
  2. **Fabric**：先确保基础原版已就绪 -> 从 Fabric Meta 获取对应 MC+Loader 的 profile JSON -> 写入目标版本 JSON（`inheritsFrom` 指向基础版本或合并生成独立版本目录）-> 补全 Fabric 依赖库。
  3. **Forge / NeoForge**：先确保基础原版已就绪 -> 下载官方/镜像 `installer.jar` -> 解析压缩包内 `install_profile.json` 与 `version.json`：
     - 现代版（含 `processors`）：提取 `data/client.lzma` 等内嵌数据 -> 并发下载 `install_profile.json` 与 `version.json` 所需的全部 Maven 库 -> 过滤出客户端阶段（`sides` 为空或包含 `client`）的处理器 -> 使用已匹配好的本机 Java 顺序执行各处理器主类（替换 `{MINECRAFT_JAR}`、`{SIDE}`、`{BINPATCH}` 等占位符并校验输出 SHA-1）-> 生成最终版本 JSON 并补全所有运行依赖。
     - 经典版（早期 Forge v1，含 `versionInfo`）：直接提取并生成版本 JSON，下载对应 universal jar 与依赖库。

#### D. Java 自动扫描与匹配
- 启动时与点击“重新扫描”时在后台异步扫描 Windows 注册表与常见路径，按规范化绝对路径去重。
- 优先解析 JDK 目录下的 `release` 文件，缺失时执行 `java -version` 提取完整版本字符串、主版本号（如 `8`、`17`、`21`、`27`）、厂商与 64-bit 标识。
- 匹配策略（当版本配置为“自动选择 Java”时）：
  1. 读取版本 JSON 中的 `javaVersion.majorVersion`（旧版缺省按 8 推导）。
  2. 优先匹配**完全一致主版本**的 64 位 Java；
  3. 若无完全一致，对 Java 17+ 版本向下/向上兼容策略：在界面给出清晰提示（例如目标需要 Java 21，本机有 Java 27 时提示兼容风险或允许强制使用），并始终允许用户手动指定任意 `javaw.exe`。

#### E. 版本隔离、内存与启动
- **隔离解析**：有效隔离开关 = 单版本配置（若非 `inherit`）?? 全局默认开关。
  - 开启时：`gameDir = <mc_root>/versions/<version_id>`，同时自动确保目录存在。
  - 关闭时：`gameDir = <mc_root>`。
- **内存配置**：支持“自动分配”（根据系统可用内存智能推荐，如总内存 16GB 时推荐最大 4096MB，下限 1024MB、上限不超过系统可用内存安全阈值）与“手动指定”最小/最大内存（MB），支持单版本覆盖。
- **进程启动**：使用 `javaw.exe`（Windows 下不弹黑框），通过管道捕获 stdout/stderr 并实时推送至前端日志面板；记录运行中实例，支持一键强杀与崩溃退出码检测。

#### F. 个性主题引擎
- 所有界面色彩、圆角、阴影、卡片毛玻璃均由顶层 CSS 变量驱动（`--accent`、`--accent-hover`、`--surface-bg`、`--surface-alpha`、`--bg-blur`、`--bg-dim` 等）。
- 内置 **4 套开箱即用的精选主题预设**：深邃暗夜（默认）、晨光浅白、极光翠绿、落日余晖。
- 自定义背景图：通过 Tauri 原生文件选择框选取本地图片（png/jpg/webp），复制到 `%APPDATA%\mc-launcher\themes\` 下持久化并通过 Tauri asset 协议加载；提供模糊度（0–24px）、背景遮罩不透明度（0%–85%）与卡片半透明度（30%–98%）实时滑块调节。

---

## 5. 我为你代做的默认决策（欢迎检查和修改）

以下细节你在对话中未特别限定，我按个人自用最顺手的原则做了默认设计，如有不同想法可直接提出：
1. **默认 `.minecraft` 目录**：默认指向 `%APPDATA%\.minecraft`（方便直接复用你电脑里可能已有的存档和版本），在设置页可随时切换为任意目录（如启动器同级目录或独立磁盘路径）。
2. **启动器自身数据目录**：配置、加密凭据、缓存的 `authlib-injector.jar` 与自定义壁纸存放在 `%APPDATA%\mc-launcher\`，避免污染 `.minecraft`。
3. **默认下载源**：默认优先使用 **BMCLAPI**，单文件失败自动回退官方源；可在设置页切换为纯官方源。
4. **默认版本隔离**：全局默认**开启版本隔离**（可一键关闭，也可对单个版本单独覆盖），避免多版本/多 Mod 冲突。
5. **启动游戏后启动器行为**：默认保持打开并可查看实时日志，可在设置页切换为「启动后最小化」或「隐藏直到游戏退出」。
6. **下载并发数与重试策略**：默认 32 并发（设置页可调 8–64）、单文件最多重试 3 次，镜像失败自动回退官方源。

*注：微软正版登录方式（自定义 Client ID + 同时支持 Device Code 与 Authorization Code PKCE 两种流程，并如实标注 Mojang 白名单说明）已由你在评审阶段确认。*

---

## 6. 留给实现阶段的细节（Builder Scope）

以下实现级决策留到编码计划阶段按最佳实践落实：
- `Cargo.toml` 与 `package.json` 的具体依赖版本号及 Tauri v2 capability/permission 配置细节。
- 前端组件拆分粒度、Tailwind 配置、图标库选型与动效细节。
- Rust 单元测试与集成测试夹具（如规则引擎、UUID v3、版本号解析、镜像 URL 改写、inheritsFrom 合并、Forge 处理器占位符替换的自动化测试）。
- 具体错误提示文案、Toast 反馈与空状态展示。
