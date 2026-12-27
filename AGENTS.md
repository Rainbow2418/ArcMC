# ArcMC（MC Launcher）项目规则与常驻记忆

本文件由 Antigravity 在每次对话与 `/compact` 后自动加载，用于保证项目架构、用户偏好、安全红线与关键技术不变量不失真。按需阅读详细索引请查看 `docs/project-memory.md` 与 `docs/roadmap-and-improvements.md`。

---

## 1. 项目定位与技术栈

- **项目定位**：**ArcMC**（原名 MC Launcher），个人自用 / 好友分享的 Windows Minecraft 启动器（仓库目录 `d:\Desktop\ArcMC`，crate 名 `mc-launcher` 与运行期 `%APPDATA%\mc-launcher\` 保持兼容不变）。
- **技术栈**：Tauri v2（Rust 后端）+ React 19 + TypeScript + Tailwind CSS v4 + Vitest。

## 2. 用户偏好与交互规范

- **回复语言与链接**：使用简洁中文回复；提及项目文件时必须使用可点击的 `file://` Markdown 链接，Windows 路径统一使用正斜杠（如 `file:///d:/Desktop/ArcMC/...`）。
- **桌面软件质感**：界面保持原生桌面客户端观感，不要出现开发期标签（如 `Tauri v2` 徽章）。
- **交互反馈**：所有可点击按钮与卡片必须有明确的指针手势（`cursor: pointer`）和清晰的 hover 高亮反馈。
- **敏感信息界面脱敏**：Client ID、API Key 等凭据在 UI 中默认隐藏或使用密码掩码展示，不直接明文暴露。

## 3. 安全红线与仓库分工（绝不可违反）

- **零硬编码凭据**：绝不在代码库、配置文件或文档中硬编码任何个人/第三方 Microsoft Client ID、OAuth 令牌或 CurseForge API Key。运行时配置保存在 `%APPDATA%\mc-launcher\config.json`，所有敏感凭据必须通过 Windows DPAPI 加密写入 `secrets.bin`。
- **双仓库严格隔离**：
  - `https://github.com/Rainbow2418/ArcMC`（`origin`，**公开开源仓库**，GPL-3.0）：存放完整启动器源码。
  - `https://github.com/Rainbow2418/MyMCLauncher`（**公开仓库**）：仅用于 Mojang AppID 白名单审核的纯净 EULA README，**严禁将包含离线登录或外置登录的启动器源码推送到此仓库**。
- **推送控制**：仅在用户明确要求时执行 `git push`，日常提交仅保留在本地 `main` 分支。

## 4. 开发、构建与测试环境要点

- **Shell 环境**：Windows PowerShell 5.1，禁止使用 `&&` 或 `||` 链接命令（改用 `;` 并检查 `$LASTEXITCODE` 或 `$?`）。
- **前端验证**：`npx vitest run`、`npm run build`（`tsc && vite build`）。
- **后端验证**：`cargo test --offline --manifest-path src-tauri/Cargo.toml`（Windows 下因 MSVC `link.exe` 需使用 `BypassSandbox: true`）。
- **Git 提交**：本地写操作需带 `-c safe.directory=D:/Desktop/ArcMC` 与作者信息，且在 `BypassSandbox: true` 下执行。
- **离线依赖优先**：优先复用 `src-tauri/Cargo.lock` 中已有离线 crate，避免无必要引入新依赖。
- **发布流程（本机直出优先）**：发布新版 GitHub Release 时，默认在本地执行 `npm run tauri build -- --bundles nsis` 打出 NSIS 安装包，并通过 `gh release create` 直接上传发布（`.github/workflows/release.yml` 仅保留 `workflow_dispatch` 手动云端备选，不再由 `v*` tag 自动触发）。

## 5. 关键技术不变量（踩坑防回归清单）

1. **Terracotta v0.4.2 联机守护（Windows）**
   - `--hmcl <file>` 是 bootstrapper，派生后台 worker 后会以 exit 0 退出；**绝不能**用子进程退出判定联机断开。
   - 必须通过 HTTP `GET /state` 判断 worker 存活，支持复用 `%TEMP%\terracotta\terracotta.lock`（2 字节大端端口）。
   - 进入 host/guest 前若状态非 `waiting`，先调用 `GET /state/ide` 重置状态；从 `host-starting` 阶段即展示房间码；退出应用时调用 `GET /panic?peaceful=true` 优雅停机。
   - 更新组件时须与上游 HMCL `terracotta.json` 校验全部 SHA-512（主压缩包、`terracotta.exe`、`VCRUNTIME140.DLL`）。
2. **Tauri v2 窗口关闭权限**
   - 前端监听 `onCloseRequested` 后关闭窗口走 `getCurrentWindow().destroy()`，`src-tauri/capabilities/default.json` 必须保留 `"core:window:allow-destroy"`。
3. **WebView2 防浏览器化与安全锁定**
   - `src-tauri/src/lib.rs` 原生禁用 `AreDevToolsEnabled`（可用环境变量 `MC_LAUNCHER_DEVTOOLS=1` 临时开启）、`AreBrowserAcceleratorKeysEnabled`、缩放控制、状态栏与内置错误页。
   - `src-tauri/tauri.conf.json` 保持 `zoomHotkeysEnabled: false`。
   - `src/main.tsx` 保留右键菜单（仅文本输入框内允许）、浏览器快捷键（F3/F5/F7/F12、Ctrl+F/G/P/S/R/U/O/+/-/0 等）与拖放导航拦截。
4. **Tailwind CSS v4 级联层约束**
   - `src/styles/theme.css` 中的 `.glass-panel`、`.glass-card`、`.glass-elevated`、`.glass-interactive`、`.btn-accent` 必须留在 `@layer components` 内，`button:not(:disabled) { cursor: pointer; }` 必须留在 `@layer base` 内；否则未分层的样式会覆盖 Tailwind v4 `@layer utilities`，导致 `hover:*` 与状态色失效。
5. **自动下载 Java 运行时**
   - 通过 Mojang `java-runtime/all.json`（BMCLAPI 镜像优先、官方回退）并发下载并做 SHA-1 校验，落盘至 `%APPDATA%\mc-launcher\runtimes\java-{major}`，由 `scan_local_javas` 自动发现，在 `launch_game` 与 Forge/NeoForge 安装阶段按 `java.auto_download` 自动触发。
6. **中文搜 Mod 与双语词库**
   - 结合内置词典 + HMCL 社区 `mod.csv` 缓存（`%APPDATA%\mc-launcher\cache\mod_dict_zh.csv`，7 天 TTL）+ Modrinth `/v2/projects?ids=[...]` 精确 slug 置顶与双语 `zhTitle` 标注。

## 6. 文档同步规则

- 每完成一个重要功能、架构重构或关键修复后，提交前同步更新 `docs/project-memory.md`；若新增全局不变量或偏好规范，同步精简更新本文件 `AGENTS.md`。
