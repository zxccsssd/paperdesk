# Paperdesk V1 User Manual

本文档面向 V1 用户，覆盖 Windows 安装、首次启动、demo task、smoke test 和常见问题。快速命令入口见根目录 `README.md`。

## 安装方式

V1 同时交付两种 Windows 产物：

- 便携版：直接运行 `paperdesk-desktop.exe`。
- 安装包：运行 M6 打包生成的 `.msi` 或安装器 `.exe`，安装完成后从开始菜单或安装目录启动。

如果只是本地验证，可以先使用便携版；正式分发应同时保留安装包。

## 工作目录

Paperdesk 启动时读取 `PAPERDESK_WORKSPACE_ROOT`。如果没有设置该环境变量，则使用启动进程的当前目录。

首次启动会初始化：

- `data/paperdesk.sqlite3`
- `tasks`
- SQLite 中的默认 `app_settings`

第二次启动不会用默认配置覆盖已有 `app_settings`。如果用户已经保存过自定义 `tasks_root` 或 `db_path`，启动时只会补齐目录。

## Demo Task

离线 demo：

```powershell
Get-Content -Raw examples\m6-demo-task-offline.json
```

该文件只用于验证冻结的 create-task payload、目录初始化和基础双写产物，不访问真实 provider。

联网 demo：

```powershell
Get-Content -Raw examples\m6-demo-task-online.json
```

该文件使用真实 DOI `10.1371/journal.pone.0000308`，用于联网 provider smoke。

## Smoke Test

离线 smoke：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\m6-smoke-offline.ps1
```

离线 smoke 会验证首次启动目录初始化、默认配置落盘、第二次启动不覆盖已有配置、离线 demo 的基础产物、前端 production build 和 Tauri debug build。

联网 smoke：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\m6-smoke-online.ps1
```

联网 smoke 会访问 Crossref、OpenAlex 和 Unpaywall。可通过参数覆盖 DOI 和联系邮箱：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\m6-smoke-online.ps1 -Doi "10.1371/journal.pone.0000308" -ContactEmail "you@example.com"
```

## 打包与检查

在 `apps/desktop-ui` 目录执行：

```powershell
npm run tauri:build
```

打包完成后回到仓库根目录执行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\m6-package-check.ps1
```

检查脚本要求便携版和安装包都存在。只验证便携版时可加 `-AllowPortableOnly`，但这不能作为 M6 封板通过。

## 常见问题

如果 PowerShell 阻止脚本运行，使用文档中的 `-ExecutionPolicy Bypass` 方式启动脚本。

如果联网 smoke 失败，先确认网络能访问 `api.crossref.org`、`api.openalex.org` 和 `api.unpaywall.org`，再重试。

如果 `npm run tauri:build` 没有生成安装包，检查 Tauri Windows 打包依赖是否完整；便携版通过不等于 M6 封板通过。

如果想验证“已有配置不覆盖”，先保存或种子化自定义配置，再第二次启动；M6 离线测试已经覆盖这一行为。
