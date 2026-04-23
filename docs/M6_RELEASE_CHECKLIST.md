# M6 Release Checklist

M6 只处理发布可交付性：Windows 打包验证、默认配置与工作目录初始化、首次启动体验、README/使用手册、demo task、smoke test、安装与运行验证。M0-M5 冻结契约不在本轮回改。

## 发布物类型

本次 V1 发布同时验收两类 Windows 发布物：

- 便携版：`target/release/paperdesk-desktop.exe`
- 安装包：`target/release/bundle/**` 下的 `.msi` 或安装器 `.exe`

如果某台机器只能生成便携版，不能视为 M6 封板通过；只能记录为“便携版通过，安装包阻塞”。

## M6 新增/更新文件

- `README.md`：V1 快速开始和发布入口。
- `docs/USER_MANUAL.md`：面向用户的完整使用手册。
- `docs/M6_RELEASE_CHECKLIST.md`：本检查表。
- `examples/m6-demo-task-offline.json`：离线 demo task。
- `examples/m6-demo-task-online.json`：联网 demo task。
- `scripts/m6-smoke-offline.ps1`：离线 smoke。
- `scripts/m6-smoke-online.ps1`：联网 smoke。
- `scripts/m6-package-check.ps1`：打包产物检查。
- `crates/paperdesk-core/tests/m6_release.rs`：离线首次启动和基础产物验证。
- `crates/provider-http/tests/m6_online_smoke.rs`：真实 provider 联网最小链路验证。

## README 与使用手册分工

- `README.md` 只做入口：项目定位、V1 快速开始、开发运行、打包命令、smoke 命令、文档链接。
- `docs/USER_MANUAL.md` 做细节：安装方式、首次启动目录、已有配置不覆盖、demo task、两档 smoke、常见问题、封板判定。

## 发布验证顺序

1. 确认仓库位于 Windows 环境，且 Node.js、npm、Rust、Cargo 可用。
2. 执行离线 smoke：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/m6-smoke-offline.ps1`。
3. 在可联网环境执行联网 smoke：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/m6-smoke-online.ps1`。
4. 执行 Windows 打包：在 `apps/desktop-ui` 下运行 `npm run tauri:build`。
5. 执行发布物检查：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/m6-package-check.ps1`。
6. 用新工作目录手动启动便携版，记录首次启动检查结果。
7. 安装安装包后启动一次，再启动第二次，记录“已有配置不覆盖”检查结果。

## Windows 打包检查项

- `npm run build` 通过。
- `npm run tauri:build` 通过。
- `target/release/paperdesk-desktop.exe` 存在且非空。
- `target/release/bundle/**` 下存在 `.msi` 或安装器 `.exe`，且文件非空。
- `scripts/m6-package-check.ps1` 通过。

## 首次启动检查项

使用一个全新的 `PAPERDESK_WORKSPACE_ROOT` 工作目录启动：

- 自动创建 `data/paperdesk.sqlite3`。
- 自动创建 `tasks` 目录。
- 默认配置写入 SQLite `app_settings`。
- 创建离线 demo task 后，生成 `task.json`、`summary.json`、`events.log`、`failures.csv`、`items/001/metadata.json`、`items/001/source.json`。
- 未启动真实 provider 时，不产生 PDF 下载副作用。

## 二次启动检查项

在同一工作目录启动第二次：

- 已有 `app_settings` 不被默认配置覆盖。
- 已有 `tasks_root`、`db_path` 等配置值保持不变。
- 若已有配置声明了自定义 `tasks_root`，只补齐目录，不改写配置。
- 已有任务镜像文件不被清空或重建。

## Smoke 分档

离线 smoke：

- 验证 demo JSON 可解析为冻结的 `CreateTaskPayload`。
- 验证首次启动目录初始化。
- 验证默认配置落盘。
- 验证第二次启动不覆盖已有配置。
- 验证离线 demo task 的基础双写产物。
- 验证 desktop UI production build 和 Tauri debug build。

联网 smoke：

- 使用真实 Crossref/OpenAlex/Unpaywall HTTP provider。
- 默认 DOI：`10.1371/journal.pone.0000308`。
- 验证真实 metadata provider 链路返回标题和 audit。
- 验证真实 OA provider 链路完成并返回 audit。
- 不把联网 smoke 放入普通离线 CI；它是发布环境验收项。

## M6 封板验收条件

以下全部满足，才可视为 V1 可交付基线：

- `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/m6-smoke-offline.ps1` 返回 0。
- 在可联网发布环境中，`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/m6-smoke-online.ps1` 返回 0。
- `apps/desktop-ui` 下 `npm run tauri:build` 返回 0。
- `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/m6-package-check.ps1` 返回 0。
- 便携版 `target/release/paperdesk-desktop.exe` 能在新工作目录首次启动。
- 安装包安装后能启动，并完成首次启动目录和配置初始化。
- 第二次启动确认已有配置不覆盖。
- README 能引导新用户完成快速开始。
- `docs/USER_MANUAL.md` 能覆盖安装、启动、demo、smoke 和故障排查。
- 未修改 M0-M5 已冻结 DTO、schema、provider 编排、双写协议或已有样例契约。
