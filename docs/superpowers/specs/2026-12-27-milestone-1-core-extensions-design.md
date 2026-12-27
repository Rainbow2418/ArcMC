# MC Launcher 里程碑 1（核心游玩扩展）设计文档

> 日期：2026-12-27  
> 状态：待审阅  
> 关联路线图：[roadmap-and-improvements.md](file:///d:/Desktop/MC-Launcher/docs/roadmap-and-improvements.md)

## 1. 意图与目标

在现有 Tauri v2（Rust + React 19 + Tailwind CSS v4）启动器基础上，落地第一批最直接提升日常游玩与分享体验的 4 项扩展功能：

1. **Mod / 光影 / 资源包管理**：以本地版本实例为中心，支持本地文件扫描、启用/禁用、删除、导入，以及在线搜索下载（Modrinth 开箱即用 + CurseForge 可选 API Key）与批量更新检测。
2. **整合包导入与导出**：支持 `.mrpack`（Modrinth）与 CurseForge `.zip` 一键导入为独立隔离版本，支持将现有本地版本导出为 `.mrpack`。
3. **窗口启动参数与游戏快捷选项**：支持自定义窗口宽高、全屏、启动后自动直连服务器、自定义启动器品牌/标题与独立显卡偏好/自定义环境变量（全局默认 + 单版本覆盖）。
4. **智能崩溃日志分析器**：游戏异常退出时自动解析最新 `crash-reports/`、`hs_err_pid*.log` 及进程末尾日志，识别高频故障原因并输出中文修复建议与快捷操作。

### 非目标（Non-goals）
- 不在本里程碑实现 3D 皮肤渲染、Quilt/OptiFine/LiteLoader 安装、便携模式或系统托盘（属于后续里程碑 2 与 3）。
- 不内置或硬编码任何个人/第三方 CurseForge API Key，也不绕过 CurseForge 禁止第三方下载的 Mod 限制。
- 不破坏现有 `%APPDATA%\mc-launcher\config.json` 与 `secrets.bin` 的向后兼容性（旧配置文件无需迁移即可直接加载）。

### 反目标（Anti-goals）
- 绝不允许恶意整合包或 Mod 压缩包通过路径穿越（Zip Slip，如 `../` 或绝对路径）写入游戏目录之外。
- 绝不以明文将 CurseForge API Key 存入 `config.json`（必须复用 Windows DPAPI 加密的 `secrets.bin`）。
- 绝不因单个 CurseForge 禁下 Mod 导致整个整合包导入前功尽弃。

---

## 2. 方案对比与选定方案

### 备选方案
- **方案 1（已选定）：以「版本实例」为中心的内容工作台**
  - 在「版本管理」每张版本卡片提供「内容管理」与「导出 `.mrpack`」，页面顶部提供「导入整合包」。进入某版本的「内容管理」后自动锁定该版本的 MC 版本与加载器（Vanilla / Fabric / Forge / NeoForge），切换 Mod / 光影 / 资源包三个分类，左侧管本地、右侧直接在线搜索安装。
  - **优点**：侧边栏保持清爽 6 项；天然锁定目标版本和加载器，避免下错版本/加载器；与版本隔离模型高度契合。
  - **权衡**：在线浏览资源需先选定一个目标本地版本。
- **方案 2（未选定）：侧边栏新增独立「资源市场」一级页**
  - 在线搜索与本地管理拆分为两处，下载时弹窗选择安装目标版本。
  - **不选原因**：侧边栏冗余，用户易下载到与目标版本不匹配的加载器资源，且每次下载多一步选目标版本。

---

## 3. 约束与向后兼容规则

1. **配置向后兼容**：所有新增的 `AppConfig` 和 `InstanceOverride` 字段必须标注 `#[serde(default)]`，保证现有 `config.json` 无缝加载。
2. **零重型新增依赖**：复用现有 Cargo 依赖（`reqwest`, `zip`, `sha1`, `sha2`, `hex`, `regex`, `tokio`, `tokio-util`, `chrono`, `uuid`）与现有前端依赖（React 19, Lucide Icons, Tailwind v4）。
3. **IPC 命名规范**：所有暴露给前端的 Rust struct 与 enum 统一使用 `#[serde(rename_all = "camelCase")]`（tagged enum 使用 `rename_all_fields = "camelCase"`）。
4. **凭据加密**：CurseForge API Key 通过现有 `SecretStore`（Windows DPAPI）持久化，新增 `AccountSecret::CurseforgeApiKey(String)` 变体（保存在固定键 `"__curseforge_api_key__"`），前端仅读取布尔状态 `hasCurseforgeApiKey`（设置时写入，可清除，不回传明文给前端）。
5. **路径安全**：所有版本 ID 经 `validate_version_id` 校验；所有解压/下载目标路径必须规范化并严格限制在目标 `game_dir` 内部（拒绝 `..`、根路径、盘符前缀）。

---

## 4. 模块详细设计

### 4.1 内容管理模块（`src-tauri/src/content/` + `commands/content.rs`）

#### 目标目录映射
给定 `version_id`，通过现有 `resolve_game_dir(mc_root, version_id, cfg.version_isolation, override.isolation)` 计算有效 `game_dir`，三类内容对应子目录：
- `ContentKind::Mod` -> `<game_dir>/mods`（合法后缀：`.jar`、`.jar.disabled`）
- `ContentKind::Shader` -> `<game_dir>/shaderpacks`（合法后缀：`.zip`、`.zip.disabled`）
- `ContentKind::ResourcePack` -> `<game_dir>/resourcepacks`（合法后缀：`.zip`、`.zip.disabled`）

#### 本地扫描与管理（`content/local.rs`）
- `list_local_content(game_dir, kind) -> Vec<LocalContentItem>`：
  - 返回 `fileName`, `displayName`, `version`, `modId`, `description`, `enabled: bool`, `sizeBytes`, `sha1`, `sha512`, `modifiedAt`。
  - 元数据尽力解析（解析失败不报错，回退文件名）：
    - Mod `.jar`：优先读取 ZIP 内 `fabric.mod.json`（JSON）、`META-INF/neoforge.mods.toml` / `META-INF/mods.toml`（轻量正则/行解析 `modId`/`displayName`/`version`/`description`）、`mcmod.info`（JSON）。
    - 光影/资源包 `.zip`：读取 `pack.mcmeta` 的 `pack.description`。
  - 使用 `tokio::task::spawn_blocking` 执行批量文件扫描与 SHA-1/SHA-512 计算。
- `toggle_local_content(game_dir, kind, file_name, enabled)`：
  - 严格校验 `file_name` 为单段文件名（无 `/`、`\`、`..`），在 `<name>` 与 `<name>.disabled` 之间原子重命名；若目标已存在则返回清晰错误。
- `delete_local_content(game_dir, kind, file_name)`：校验文件名后删除。
- `import_local_content_files(game_dir, kind, source_paths: Vec<String>)`：复制到对应子目录（自动创建目录，校验扩展名 `.jar`/`.zip`，重名时返回或自动覆盖选项——默认覆盖并报告导入数量）。

#### 在线搜索、安装与更新检测（`content/modrinth.rs` + `content/curseforge.rs`）
- **Modrinth API v2**（基址 `https://api.modrinth.com/v2`，User-Agent `MCLauncher/0.1.0 (Tauri)`，复用 `AppState.client`）：
  - `search_modrinth(query, kind, mc_version, loader, offset, limit)`：
    - `project_type` 映射：`mod` / `shader` / `resourcepack`
    - `facets` 构造：
      - Mod：带 `["project_type:mod"]`、`["versions:<mc_version>"]`；若 `loader` 为 `fabric`/`forge`/`neoforge`，附加 `["categories:<loader>"]`。
      - Shader：带 `["project_type:shader"]`、`["versions:<mc_version>"]`。
      - ResourcePack：带 `["project_type:resourcepack"]`、`["versions:<mc_version>"]`。
    - 返回统一 `RemoteContentHit`（`source`, `projectId`, `slug`, `title`, `description`, `iconUrl`, `author`, `downloads`, `categories`）。
  - `list_modrinth_versions(project_id, kind, mc_version, loader)`：
    - 调用 `GET /v2/project/{project_id}/version`，按 `game_versions` 和（针对 Mod）`loaders` 过滤，返回 `RemoteContentVersion`（`versionId`, `versionNumber`, `name`, `fileName`, `downloadUrl`, `sha512`, `sha1`, `fileSize`, `dependencies`）。
  - `install_remote_content`：
    - **防重复与升级策略（设计决定）**：下载前扫描目标目录本地文件并计算 SHA-512，通过 Modrinth `POST /v2/version_files` 反查已安装文件对应的 `project_id`（离线/未命中时回退本地解析的 `modId`）：
      - 若用户主动安装的**目标项目**在本地已存在同 `project_id` 的旧版本文件，新文件下载并校验通过后再删除旧文件（避免重复 JAR 导致游戏启动报错）。
      - **自动前置依赖处理（仅 Modrinth Mod）**：若所选版本存在 `dependency_type == "required"` 的依赖，递归解析一层（防止循环依赖）；若本地已存在相同 `project_id` 或相同 `modId` 的文件则视为已满足并跳过（不重复下载、不覆盖用户已装版本），否则一并下载并在结果中返回 `installedDependencies: Vec<String>`。
    - 下载主文件到目标子目录（带 SHA-512 或 SHA-1 校验，复用 `DownloadPool` 与 `download://progress` 事件）。
  - `check_content_updates(game_dir, kind, mc_version, loader)`：
    - 收集本地所有启用/禁用文件的 `sha512` 列表，调用 `POST /v2/version_files/update`（`algorithm: "sha512"`, `loaders`, `game_versions`）。
    - 对比返回的最新 `version` 文件哈希与本地哈希，若不同则返回 `ContentUpdateCandidate`（`localFileName`, `projectId`, `latestVersionId`, `latestVersionNumber`, `latestFileName`, `downloadUrl`, `sha512`, `fileSize`）。
  - `apply_content_update`：下载新版本文件并校验成功后，删除旧文件（若旧文件原为禁用状态，则新文件保持禁用后缀或恢复启用——默认保持原启用/禁用状态）。
- **CurseForge API v1**（基址 `https://api.curseforge.com/v1`，需 `x-api-key` 请求头，从 `SecretStore` 读取）：
  - `classId` 映射：Mod = `6`，ResourcePack = `12`，Shader = `6552`。
  - `modLoaderType` 映射：Forge = `1`，Fabric = `4`，NeoForge = `6`。
  - 未配置 API Key 时，前端搜索页的 CurseForge 标签提示“前往全局设置填入 CurseForge API Key 后可用”；已配置时支持搜索、拉取匹配文件列表与一键下载（若作者关闭第三方分发导致 `downloadUrl` 为空，返回官网直达链接提示手动下载）。

---

### 4.2 整合包导入与导出模块（`src-tauri/src/modpack/` + `commands/modpack.rs`）

#### 预览命令：`inspect_modpack(archive_path) -> ModpackPreview`
自动识别压缩包类型：
- 若根目录包含 `modrinth.index.json` -> `ModpackFormat::Mrpack`
- 若根目录包含 `manifest.json`（且含 `manifestType == "minecraftModpack"`）-> `ModpackFormat::CurseforgeZip`
- 否则返回清晰中文错误：“不支持的整合包格式（需为 .mrpack 或 CurseForge .zip）”。

`ModpackPreview` 返回：
- `format`: `"mrpack" | "curseforgeZip"`
- `name`: 整合包名（用于建议默认实例名，经过清理合法化）
- `version`: 整合包版本号
- `summary`: 简介
- `mcVersion`: 目标 MC 版本
- `loader`: `LoaderSelection`（Vanilla / Fabric / Forge / NeoForge）
- `fileCount`: 待下载文件总数
- `requiresCurseforgeKey`: bool（仅 CurseForge 且未配 Key 时为 true）

#### 导入命令：`import_modpack(task_id, archive_path, custom_version_id) -> ModpackImportResult`
执行流程（全流程共享同一个 `CancellationToken`，接入现有 `download://progress` 进度抽屉）：
1. 校验 `custom_version_id` 合法且不与现有本地版本目录重名（若重名返回明确错误，避免覆盖玩家已有存档）。
2. 解析清单得到 `mcVersion` 与 `LoaderSelection`。
3. 写入 `instance_overrides[custom_version_id].isolation = IsolationMode::Isolated`（保证整合包强制独立隔离，不污染全局 `.minecraft`）。
4. 调用现有 `install_version` 安装对应原版 + Mod 加载器（复用现有 Java 自动匹配与 BMCLAPI 镜像）。
5. **拉取整合包文件（容错与回滚策略 — 设计决定）**：
   - **取消与致命错误回滚**：在版本名校验通过后，若加载器安装失败、或用户在任意阶段点击取消下载，自动回滚清理新建的 `versions/<custom_version_id>` 目录并移除 `instance_overrides` 条目，确保用户修正后可用同名重新导入。
   - **单文件尽力下载（不因个别外链失效作废全包）**：在 `DownloadPool` 新增 `download_batch_best_effort`，响应 `CancellationToken` 立即中断，但单个文件在重试耗尽后仅记录到 `failedFiles`（含路径、URL 与原因），继续完成其余文件，避免几百个 Mod 因 1 个 404 链接全部白下。
   - `.mrpack`：遍历 `files[]`，跳过 `env.client == "unsupported"` 的纯服务端文件；校验每个 `path` 为 `game_dir` 内部安全相对路径；按 `downloads[]` 候选 URL 列表下载（失败时轮换下一个候选 URL），校验 `hashes.sha512` 或 `hashes.sha1`；之后安全解压 `overrides/` 与 `client-overrides/` 到 `game_dir`（后者覆盖前者）。
   - CurseForge `.zip`：先安全解压 `overrides` 目录（按 `manifest.json` 的 `overrides` 字段，默认 `"overrides"`）到 `game_dir`；再读取 `SecretStore` 是否有 CurseForge API Key：
     - 有 Key：按批（每批最多 100 个 `fileID`）调用 `POST /v1/mods/files` 获取真实 `downloadUrl` 与 `fileName`/`hashes`，并发尽力下载到 `mods/`；对 `downloadUrl == null` 的禁下文件，记入 `manualFiles` 返回网页链接。
     - 无 Key：跳过在线拉取，将所有 `files[]` 组装为 `manualFiles` 返回提示（导入仍视为部分完成，加载器与 `overrides/` 已就绪）。
6. 返回 `ModpackImportResult { versionId, installedFiles, failedFiles, manualFiles }`，导入结束后若 `failedFiles` 或 `manualFiles` 非空，在弹窗中清晰列出清单与手动链接。

#### 导出命令：`export_modpack(version_id, output_path, name, pack_version, summary, include_dirs) -> ModpackExportResult`
1. 读取本地版本 JSON 推导 `mcVersion` 与加载器类型/版本（`dependencies` 映射：`minecraft`、`fabric-loader`、`forge`、`neoforge`）。
2. 默认包含项：`mods`、`config`、`shaderpacks`、`resourcepacks`、`options.txt`（可通过 `include_dirs` 勾选调整；默认排除 `saves`、`logs`、`crash-reports`、`natives`、`screenshots`）。
3. 对 `mods/`、`shaderpacks/`、`resourcepacks/` 下的文件计算 SHA-512，批量调用 Modrinth `POST /v2/version_files`（按 100 个分批；若网络失败则优雅降级为全部打包进 `overrides/`）：
   - 命中的文件写入 `modrinth.index.json` 的 `files[]`（记录 `path`、`hashes.sha1`、`hashes.sha512`、`downloads`、`fileSize`、`env`），避免 `.mrpack` 体积臃肿。
   - 未命中的本地文件及其他勾选目录（如 `config/`、`options.txt`）打包进 `overrides/`。
4. 写入合法 `.mrpack`（Deflate ZIP）到 `output_path`，返回 `{ outputPath, indexedCount, overrideCount }`。

---

### 4.3 窗口启动参数与游戏快捷选项（`config/models.rs` + `minecraft/launch.rs` + `commands/launch.rs`）

#### 数据结构（设计决定：全局与单版本三态分离）
全局使用 `LaunchOptions`（`#[serde(default, rename_all = "camelCase")]`）：
```rust
pub struct LaunchOptions {
    pub window_width: Option<u32>,           // 如 1280，未填使用 MC 默认
    pub window_height: Option<u32>,          // 如 720
    pub fullscreen: bool,                    // true 时注入 --fullscreen（忽略宽高）
    pub server_address: Option<String>,      // 如 "mc.example.com" 或 "mc.example.com:25565"
    pub custom_window_title: Option<String>, // 自定义游戏窗口标题（同时替换 launcher_name）
    pub prefer_dedicated_gpu: bool,          // Windows 笔记本优先独显环境变量提示
    pub custom_env: HashMap<String, String>, // 自定义进程环境变量
}
```
单版本覆盖使用独立的 `LaunchOptionsOverride`（`#[serde(default, rename_all = "camelCase")]`），避免布尔值无法表达“跟随全局”：
```rust
pub struct LaunchOptionsOverride {
    pub window_width: Option<u32>,
    pub window_height: Option<u32>,
    pub fullscreen: Option<bool>,            // None=跟随全局, Some(true)=强制全屏, Some(false)=强制窗口
    pub server_address: Option<String>,      // None=跟随全局, Some("")=明确禁用全局直连, Some(addr)=覆盖地址
    pub custom_window_title: Option<String>, // None=跟随全局, Some("")=使用默认标题, Some(title)=覆盖标题
    pub prefer_dedicated_gpu: Option<bool>,  // None=跟随全局, Some(true/false)=强制覆盖
    pub custom_env: HashMap<String, String>, // 与全局 custom_env 合并，同名键以单版本为准
}
```
- `AppConfig` 新增 `#[serde(default)] pub launch: LaunchOptions`（全局默认）。
- `InstanceOverride` 新增 `#[serde(default)] pub launch: Option<LaunchOptionsOverride>`（单版本三态覆盖），启动前由纯函数 `merge_launch_options(&global, override_opt) -> LaunchOptions` 解析生效值。

#### 参数生成规则与窗口标题改名（`build_launch_spec` + `ProcessManager`）
- **窗口尺寸 / 全屏**：
  - `fullscreen == true` -> 若 `game_args` 尚无 `--fullscreen`，追加 `--fullscreen`。
  - 否则若 `window_width` 和 `window_height` 均有效（`>= 320`），去除或覆盖原有 `--width`/`--height`（避免重复）后追加 `--width <W> --height <H>`。
- **自动直连服务器**（`server_address` 非空）：
  - 解析 `host` 与可选 `port`（支持 IPv4/域名/带端口，忽略首尾空格）。
  - 判断 `version.mc_version` 是否 `>= 1.20`（复用版本号解析函数 `is_mc_at_least(mc_version, 1, 20)`）：
    - `>= 1.20`：追加 `--quickPlayMultiplayer <host[:port]>`。
    - `< 1.20`：追加 `--server <host>`，若有端口再追加 `--port <port>`。
- **自定义窗口标题（设计决定：真实修改 Windows 游戏窗口标题栏）**：
  - 若 `custom_window_title` 非空，替换 `launcher_name` 占位符并注入 `-DmcLauncher.windowTitle=<title>`；同时在 `windows-sys` 启用 `Win32_UI_WindowsAndMessaging` feature，在 `ProcessManager::spawn_game` 启动后针对子进程 PID 启动一个轻量后台任务（每 1.5 秒 `EnumWindows` 检查属于该 PID 的顶层可见窗口并通过 `SetWindowTextW` 设为自定义标题，随游戏退出自动终止），确保原版 MC 窗口标题栏真正显示用户设置的标题（即便进入世界后 GLFW 重置标题也能自动保持）。
- **环境变量与独立显卡偏好**：
  - `LaunchSpec` 新增 `pub env: HashMap<String, String>`。
  - 当 `prefer_dedicated_gpu == true` 时，写入 `SHIM_MCCOMPAT=0x800000001`、`__NV_PRIME_RENDER_OFFLOAD=1`、`DRI_PRIME=1`（再合并 `custom_env`，允许用户手动覆盖）。
  - `ProcessManager::spawn_game` 将 `spec.env` 传给 `cmd.envs(&spec.env)`。
- **附带改进**：`extra_jvm_args` 改用支持引号的简易分词函数（如 `-Dfoo="bar baz"` 不再被错误切碎）。

---

### 4.4 智能崩溃日志分析器（`src-tauri/src/crash/mod.rs` + `minecraft/launch.rs` + `commands/launch.rs`）

#### 运行态日志缓冲
在 `ProcessManager` 中为每个运行中的实例维护一个轻量 `InstanceRuntimeMeta`：
- `version_id: String`
- `game_dir: PathBuf`
- `required_java_major: u32`
- `max_memory_mb: u64`
- `started_at: SystemTime`
- `tail_lines: Arc<Mutex<VecDeque<String>>>`（环形缓冲最近 300 行 stdout/stderr）

当进程退出且 `crashed == true`（`exit_code` 为 `Some(c)` 且 `c != 0`，排除手动强杀）时：
- 在后台异步调用 `analyze_crash(...)`：
  1. 扫描 `<game_dir>/crash-reports/*.txt`，选取修改时间在 `started_at - 2s` 之后最新的崩溃报告；若不存在，扫描 `<game_dir>/hs_err_pid*.log`（同样过滤修改时间）。
  2. 合并崩溃报告文本 + 内存环形缓冲最后 300 行日志（若缓冲为空则读取 `<game_dir>/logs/latest.log` 末尾 200 行）。
  3. 按优先级执行规则匹配引擎：
     - **Java 版本不匹配**：匹配 `UnsupportedClassVersionError` / `compiled by a more recent version of the Java Runtime (class file version (\d+))`，将 class file major（52=Java 8, 61=Java 17, 65=Java 21 等）换算成具体所需 Java 主版本号。
     - **内存溢出（OOM）**：匹配 `java.lang.OutOfMemoryError`（区分 Heap / Metaspace / Direct buffer），结合当前 `max_memory_mb` 建议调高 `-Xmx`。
     - **缺少前置 Mod / Mod 依赖冲突**：匹配 `ModResolutionException` / `Missing or unsupported mandatory dependencies` / `Incompatible mods found` / `Requires .* mod` / `MissingModException`，提取相关 Mod 提示行。
     - **重复 Mod**：匹配 `DuplicateModsFoundException` / `Duplicate mod` / `Found duplicate mods`。
     - **Mixin 注入冲突**：匹配 `MixinApplyError` / `MixinTransformerError` / `Critical injection failure`，提取引发冲突的 Mixin 目标或 Mod 名。
     - **显卡驱动 / OpenGL 异常**：匹配 `GLFW error` / `Pixel format not accelerated` / `WGL` / `nvoglv64.dll` / `atio6axx.dll` / `ig9icd64.dll` / `igxeicd64.dll`。
     - **JVM 原生崩溃**：检测到 `hs_err_pid*.log` 或 `EXCEPTION_ACCESS_VIOLATION` / `A fatal error has been detected by the Java Runtime Environment`。
     - **类/方法缺失（加载器或库不兼容）**：匹配 `NoSuchMethodError` / `NoClassDefFoundError` / `ClassNotFoundException`。
     - **配置文件损坏**：匹配 `JsonSyntaxException` / `MalformedJsonException` / `ParsingException`（TOML）。
     - **兜底未知崩溃**：提取最核心的 `Caused by:` 或首条 `Exception` / `ERROR` 栈摘要。
- 将 `CrashAnalysis` 附在 `GameExitEvent.crash_report` 一同推送给前端；同时提供 IPC 命令 `analyze_latest_crash(version_id)` 供用户在日志面板手动触发分析最新崩溃报告。

```rust
pub struct CrashAnalysis {
    pub category: String,            // 如 "java_version" | "oom" | "missing_dependency" | "mixin" | "gpu_driver" | "duplicate_mod" | "jvm_native" | "config_corrupt" | "unknown"
    pub title: String,               // 简明中文结论
    pub summary: String,             // 原因说明
    pub suggestions: Vec<String>,    // 可执行中文修复建议
    pub evidence: Vec<String>,       // 命中的 1~5 行关键报错上下文
    pub report_path: Option<String>, // 若发现 crash-reports 或 hs_err 文件则附路径
    pub quick_action: Option<String>,// 前端快捷跳转："open_settings_java" | "open_settings_memory" | "open_mods" | None
}
```

---

## 5. 前端 UI 与交互设计

1. **`InstancesPage.tsx`（版本管理页）**：
   - 顶部工具栏新增 **「导入整合包」** 按钮 -> 弹出文件选择框（过滤 `.mrpack`、`.zip`）-> 调用 `inspect_modpack` 后打开 `<dialog>` 预览弹窗（展示整合包名、MC 版本、加载器、文件数、自定义实例名输入框、CurseForge Key 提醒）-> 确认后发起导入并自动打开下载队列抽屉。
   - 每张版本卡片操作栏新增：
     - **「内容管理」**按钮 -> 切换到该版本的内嵌工作台视图（或全屏抽屉组件 `InstanceContentPanel.tsx`），顶部显示返回按钮 + 版本徽标（`MC 1.21.4 · Fabric`），含 3 个分类 Tab（**Mod / 光影 / 资源包**）：
       - **已安装面板**：搜索过滤、全部勾选/单独切换启用禁用开关、删除、本地导入 `.jar/.zip`、**「检查更新」**按钮（命中更新时在条目旁展示“更新到 vX.Y”一键按钮）。
       - **在线下载面板**：来源切换（Modrinth 默认选中；CurseForge 若未配 Key 显示引导提示）、关键词搜索框、排序（热门/下载量/最新）、结果卡片（图标、标题、简介、下载量、**「安装」**按钮展开匹配版本列表或一键装最新兼容版）。
     - **「导出整合包」**按钮 -> 打开 `<dialog>` 配置包名、版本号、勾选包含目录（默认 Mod/Config/光影/资源包/options.txt），选择保存路径后导出 `.mrpack`。
   - **单版本独立设置 `<dialog>`**：新增「窗口与启动快捷选项」分区（自定义宽高、全屏与独显优先均采用「跟随全局 / 开启 / 关闭」三态下拉、自动直连服务器覆盖、自定义游戏窗口标题与可选单版本环境变量 `KEY=VALUE`）。
2. **`SettingsPage.tsx`（全局设置页）**：
   - 新增 **「窗口与启动快捷选项（全局默认）」** 卡片（宽高、全屏、自动直连服务器、独显优先、自定义环境变量 `KEY=VALUE`）。
   - 在 **「下载源与第三方 API」** 区域新增可选的 **CurseForge API Key** 密码输入框（带“已配置/未配置”状态标签、保存与清除按钮，不显示已保存明文）。
3. **`ConsoleDrawer.tsx`（实时日志控制台）**：
   - 崩溃退出时，在顶部错误横幅下方自动展示 **智能崩溃诊断卡片**：显示中文诊断标题、原因说明、修复建议列表、命中的关键报错行（等宽字体），以及一键按钮（如「去调内存」「去换 Java」「管理该版本 Mod」「打开崩溃报告」）。
   - 顶栏增加「分析最近崩溃」按钮（当选中版本有历史崩溃报告时也能手动诊断）。

---

## 6. 测试与验证策略

1. **Rust 单元测试（`cargo test`）**：
   - `content/local`：测试 Mod/光影/资源包扫描、`fabric.mod.json` 与 `mods.toml` 元数据解析、启用/禁用切换、路径穿越文件名拒绝。
   - `content/modrinth` & `content/curseforge`：使用 `wiremock` 模拟搜索、版本过滤、SHA-512 批量更新检查、必选依赖自动解析与 CurseForge `downloadUrl == null` 处理。
   - `modpack`：用 `tempfile` 构造真实 `.mrpack` 与 CurseForge `.zip` 测试预览、路径穿越拒绝（Zip Slip）、`env.client == "unsupported"` 过滤、`client-overrides` 覆盖优先级、`export_modpack` 生成有效 ZIP 与 `modrinth.index.json` 往返校验。
   - `minecraft/launch`：测试 `--width`/`--height`、`--fullscreen`、`1.20+` `--quickPlayMultiplayer` vs `1.19.4` `--server`/`--port`、独显环境变量注入、带引号的 `extra_jvm_args` 分词。
   - `crash`：为全部 9 类崩溃规则 + 兜底规则编写独立样本测试，验证分类、提取的 Java 版本号/报错证据与 `quick_action`。
2. **前端测试（`vitest`）**：
   - 测试 `InstanceContentPanel`（本地 Mod 启用/禁用、Modrinth 搜索安装、更新按钮交互）。
   - 测试 `ConsoleDrawer` 收到带 `crashReport` 的 `GameExitEvent` 后正确渲染诊断卡片与快捷操作。
   - 测试 `InstancesPage` 导入整合包预览弹窗与独立启动选项保存。

---

## 7. 留给实现阶段决定的细节（Left to Builder）

- Modrinth/CurseForge API 分页每页条数默认值（建议 20 条）与加载更多交互细节。
- 在线搜索图标占位图样式与缓存策略。
- 崩溃诊断卡片的视觉配色与折叠展开细节。
- `InstanceContentPanel` 是作为「版本管理页」内的二级视图切换还是宽抽屉弹窗（推荐页内二级视图带面包屑返回，空间更充裕，适合双栏管理本地+在线）。
