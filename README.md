# ArcMC

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](./LICENSE)

现代化的 Windows Minecraft 桌面启动器，基于 **Tauri v2 + Rust + React 19 + TypeScript + Tailwind CSS v4** 构建。

---

## 核心特性

- **多账号认证与本地安全存储**
  - 支持微软正版 OAuth（Device Code 与 PKCE，可自定义 Client ID）、离线账号（标准 UUID v3）以及第三方 Yggdrasil / `authlib-injector` 外置登录。
  - 零硬编码凭据；敏感令牌与 API Key 均通过当前用户作用域的 Windows DPAPI 加密保存至本地 `secrets.bin`。
- **版本安装与隔离**
  - 支持 Vanilla、Fabric、Forge、NeoForge 安装，优先使用 BMCLAPI 镜像并自动回退官方源，支持 SHA-1 校验与并发下载。
  - 支持全局游戏目录与单版本独立隔离，以及单版本三态窗口尺寸/全屏、自动直连服务器、自定义窗口标题与环境变量覆盖。
- **Java 自动管理**
  - 自动扫描本机 Java 运行时并按 Minecraft 版本匹配兼容主版本；缺失时可从 Mojang / BMCLAPI 自动下载并校验 SHA-1 落盘。
- **内容管理与整合包**
  - 单版本 `mods/`、`shaderpacks/`、`resourcepacks/` 本地扫描、启用/禁用、导入与删除。
  - 集成 Modrinth 与 CurseForge（可选 API Key）在线搜索、榜单排序与分页，内置中文搜 Mod 双语词库、1 级前置依赖自动补齐与 SHA-512 更新检测。
  - 支持 `.mrpack` 与 CurseForge `.zip` 整合包预览/导入及 `.mrpack` 导出，并提供资源管理器风格的多详细度视图切换。
- **内置 Terracotta（陶瓦）P2P 多人联机**
  - 基于 Terracotta v0.4.2（EasyTier + Scaffolding 协议），无需管理员权限或安装虚拟网卡驱动，与 HMCL / PCL CE / FCL 房间码互通，支持访客一键直连与退出安全停机。
- **智能崩溃诊断与实时日志**
  - GBK 安全实时游戏日志抽屉，结合崩溃报告与堆栈规则引擎自动定位常见问题。
- **原生桌面端体验**
  - 自定义无边框窗口与主题引擎、桌面动效系统（完整支持 `prefers-reduced-motion`）以及 WebView2 原生安全锁定。

---

## 技术栈

- **桌面壳与后端**：Tauri v2、Rust (`tokio`, `reqwest`, `serde`, Windows DPAPI / Win32 API)
- **前端与测试**：React 19、TypeScript、Tailwind CSS v4、Vite、Vitest

---

## 本地开发与构建

### 环境要求

- Windows 10 / 11
- Node.js 20+
- Rust 工具链（MSVC）与 WebView2 Runtime

### 常用命令

```powershell
# 安装前端依赖
npm install

# 启动开发模式
npm run tauri dev

# 构建生产安装包
npm run tauri build

# 运行前端单元测试
npx vitest run

# 运行后端单元测试
cargo test --manifest-path src-tauri/Cargo.toml
```

### 微软正版登录说明

本项目源码中**不包含任何硬编码的 Azure Client ID**：

- **运行时配置**：可在应用内「设置 → 网络与密钥」中填入自行注册的 Azure 应用 Client ID。
- **构建期注入**：自行编译分发时，可通过环境变量 `MC_LAUNCHER_DEFAULT_CLIENT_ID` 注入默认 Client ID。

---

## 安全与隐私

- 本仓库不含任何个人或第三方 OAuth 凭据、API Key 或私有令牌。
- 运行期配置与缓存保存在 `%APPDATA%\mc-launcher\`，所有敏感凭据使用 Windows DPAPI（当前用户作用域）加密存储。

---

## 免责声明

> **NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**

本项目为第三方开源 Minecraft 启动器，仅供学习与个人合法使用。请遵守 [Minecraft EULA](https://www.minecraft.net/en-us/eula) 并支持正版游戏。

---

## 开源协议

本项目基于 [GNU General Public License v3.0](./LICENSE) 协议开源。
