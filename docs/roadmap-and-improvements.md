# MC Launcher 优化清单与后续可选扩展路线

本文档整理了项目完成初期代码审查中暂缓处理的**次要优化项**，以及后续按需迭代的**可选扩展功能建议**。

---

## 一、暂缓处理的次要优化项（Minor Improvements）

以下条目均不影响当前核心功能正常使用，适合在后续闲暇或遇到具体场景时逐项打磨：

### 1. 下载与安装引擎
- **批量取消响应速度与重试字节统计**（`src-tauri/src/download/pool.rs`）
  - 现状：`download_batch` 按顺序 `await` 任务句柄，若前面某任务仍在下载而后面任务报错，触发 `cancel.cancel()` 略有延迟；且失败重试时累加的 `downloaded_bytes` 会略微偏高。
  - 优化：改用 `tokio::task::JoinSet` 实时感知首个错误立即取消，并在单文件重试前重置该次尝试的增量计数。
- **Forge/NeoForge 安装前扫描 Java 期间的取消窗口**（`src-tauri/src/commands/versions.rs`）
  - 现状：`task_id` 在 `scan_local_javas` 之后才注册进 `state.downloads`。
  - 优化：在 `install_game_version` 入口即注册 `CancellationToken`，确保整个安装生命周期随时可取消。
- **极早期 Forge 构建 URL 与 HTTP 镜像改写**（`src-tauri/src/minecraft/installer/forge.rs`、`src-tauri/src/download/mirror.rs`）
  - 现状：部分 1.7.10 / 1.8.9 冷门 Forge 构建带额外 `-<branch>` 后缀；镜像表目前仅匹配 `https://files.minecraftforge.net/maven/`。
  - 优化：补充 `http://files.minecraftforge.net/maven/` 改写规则，并为 BMCLAPI `/forge/minecraft/{mc}` 返回的 `branch` 字段拼接分支后缀。
- **将大批量同步磁盘 I/O 移出 Tokio 工作线程**（`src-tauri/src/download/pool.rs`、`src-tauri/src/minecraft/launch.rs`、`src-tauri/src/minecraft/installer/forge.rs`）
  - 现状：`verify_file_sha1`、ZIP 解压与 natives 解压直接在异步函数里执行同步文件读写。
  - 优化：包裹到 `tokio::task::spawn_blocking` 中，在高并发校验数千个素材文件时保持 Tokio 调度更顺滑。

### 2. 认证与安全加固
- **收紧 Tauri WebView2 CSP 策略**（`src-tauri/tauri.conf.json`）
  - 现状：当前配置 `"csp": null`。
  - 优化：改为显式白名单策略（如 `default-src 'self'; img-src 'self' asset: http://asset.localhost data: blob: https://crafatar.com; style-src 'self' 'unsafe-inline'`）。
- **微软刷新后同步回写角色档案**（`src-tauri/src/commands/launch.rs`）
  - 现状：启动前刷新微软令牌拿到的最新 `username` / `avatar_url` 仅用于当次启动，未持久化写回 `config.json`。
  - 优化：若玩家改名，刷新后同步更新 `ConfigManager` 中的账号元数据。
- **账号删除时严格处理凭据移除结果**（`src-tauri/src/commands/auth.rs`）
  - 现状：`let _ = secrets.remove(&account_id);` 忽略了写盘失败错误。
  - 优化：传播错误或在日志中显式提示，避免遗留孤立加密凭据。
- **补充 `authlib-injector` 缓存降级与细化 XSTS 错误码**（`src-tauri/src/auth/yggdrasil.rs`、`src-tauri/src/auth/microsoft.rs`）
  - 优化：当 `latest.json` 成功但新 JAR 下载失败且本地已有旧缓存 JAR 时回退使用旧缓存；补充 `XErr` `2148916235`（地区不支持 Xbox Live）及 `2148916236/2148916237`（成人验证）中文提示。

### 3. Java、启动与进程管理
- **扫描自定义 `.minecraft\runtime` 目录**（`src-tauri/src/java/mod.rs`）
  - 现状：自动扫描覆盖了 `%APPDATA%\.minecraft\runtime`，尚未包含用户在设置中自定义的 `minecraft_dir\runtime`。
  - 优化：将当前 `config.minecraft_dir` 下的 `runtime` 目录传入扫描候选列表。
- **支持带引号空格的额外 JVM 参数**（`src-tauri/src/commands/launch.rs`）
  - 现状：`extra_jvm_args` 按空白字符拆分，若参数值含空格（如 `-Dfoo="bar baz"`）会被拆断。
  - 优化：改用简单的 shell 引号分词解析。
- **多开实例精细控制**（`src/pages/HomePage.tsx`、`src/components/ConsoleDrawer.tsx`）
  - 现状：首页与日志面板的“结束进程”默认操作 `runningGames[0]`，且手动强杀后会同时弹出手动提示与退出事件提示。
  - 优化：多开时支持在下拉/列表中选择具体 PID 实例查看日志或单独终止，并合并重复 Toast。

### 4. 前端交互与视觉打磨
- **开发模式 StrictMode 事件防重复订阅**（`src/store/appStore.tsx`）
  - 现状：异步 `listen(...)` 返回 `unlisten` 前若组件卸载（React 19 Dev StrictMode 常见），可能残留重复监听器。
  - 优化：增加 `let disposed = false;` 守卫，异步解析后若已卸载立即调用 `unlisten()`。
- **下载中心与主题页交互细节**（`src/pages/DownloadPage.tsx`、`src/pages/ThemePage.tsx`、`src/pages/AccountsPage.tsx`、`src/components/DownloadDrawer.tsx`、`src/components/ConsoleDrawer.tsx`）
  - 下载中心：给加载器切换请求加序号/Abort 防抖，避免快速切 Tab 时旧响应覆盖新 Tab；支持版本列表“加载更多”（目前默认渲染前 120 项，搜索可定位任意版本）；按 UTF-8 字节长度与后端一致校验版本名。
  - 主题页：支持直接输入/粘贴 Hex 色值（目前为颜色选择器 + 只读展示）。
  - 账号页：离线登录输入框下方实时预览即将生成的离线 UUID。
  - 抽屉面板：下载队列与日志抽屉支持按 `Esc` 或点击遮罩关闭。
  - 浅色主题：微调 `晨光浅白` 下 amber / rose 提示条的深色文字对比度（如 `text-amber-700` / `text-rose-700`）。

---

## 二、后续可选扩展功能（Optional Extensions）

如果以后想把这个自用启动器继续升级成“全能主力”，下面这些扩展方向投入产出比最高：

1. **✅ 已完成（里程碑 1）— Modrinth / CurseForge 在线 Mod、光影与资源包管理**
   - 直接在「版本管理 → 内容管理」内搜索并下载与当前 MC 版本、加载器精确匹配的 Mod / 光影 / 材质包到隔离目录的 `mods/`、`shaderpacks/`、`resourcepacks/`；支持一键启用/禁用（`.jar` <-> `.jar.disabled`）、自动安装前置依赖、防重复替换与批量更新检测（Modrinth 免 Key，CurseForge 支持可选 DPAPI 加密 Key）。
2. **✅ 已完成（里程碑 1）— 整合包一键导入与导出（`.mrpack` / CurseForge `.zip`）**
   - 支持导入 `.mrpack` 与 CurseForge `.zip` 预览并自动创建独立隔离版本、安装原版与加载器、并发拉取文件并解压 `overrides/`（取消自动回滚，单文件失败不作废整包），支持将本地版本导出为 `.mrpack`。
3. **✅ 已完成 — 3D 皮肤与披风预览**
   - 已在首页英雄卡与账号管理页接入 `skinview3d` 3D 皮肤与披风渲染，后端自动拉取并缓存正版及 Yggdrasil 外置皮肤站材质。
4. **✅ 已完成（里程碑 1）— 智能崩溃日志分析器**
   - 游戏异常退出时，自动扫描最新 `crash-reports/`、`hs_err_pid*.log` 与末尾 300 行日志，精准识别 9 类高频故障原因并输出中文修复建议与一键跳转操作（亦支持在日志面板手动点击「分析最近崩溃」）。
5. **✅ 已完成（里程碑 1）— 窗口启动参数与游戏快捷选项**
   - 支持全局与单版本三态覆盖：窗口初始宽高（`--width` / `--height`）、全屏启动（`--fullscreen`）、启动后自动直连服务器（1.20+ `--quickPlayMultiplayer` / 旧版 `--server --port`）、自定义 Windows 游戏窗口标题（Win32 `SetWindowTextW`）、独立显卡优先与自定义进程环境变量。
6. **更多加载器支持（Quilt / OptiFine / LiteLoader）**
   - 在现有 Fabric/Forge/NeoForge 安装框架上扩展 Quilt Meta 安装与 OptiFine 附加安装。
7. **便携模式（Portable Mode）与配置导入导出**
   - 支持检测启动器同级目录是否存在 `portable.flag`（或界面开关），将配置、缓存与 `.minecraft` 全部放在启动器目录内，方便拷进 U 盘随身带走。
8. **✅ 已完成 — 系统托盘与单版本桌面快捷方式**
   - 已接入 Windows 系统托盘菜单（显示主窗口、打开实时日志、退出）与“关闭最小化到托盘”开关；版本管理支持一键生成单版本桌面 `.lnk` 快捷方式并直启游戏。
