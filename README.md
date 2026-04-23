# Paperdesk

Paperdesk V1 is a Windows desktop baseline for DOI task ingestion, provider-based metadata/OA lookup, PDF handling, SQLite persistence, JSON mirrors, and Tauri desktop startup.

M6 focuses on release deliverability only. It does not change frozen M0-M5 contracts.

## V1 Quick Start

Run the offline release smoke from the repository root:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\m6-smoke-offline.ps1
```

Run the online provider smoke in a networked release environment:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\m6-smoke-online.ps1
```

Build the Windows release from `apps/desktop-ui`:

```powershell
npm run tauri:build
```

Check release artifacts from the repository root:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\m6-package-check.ps1
```

## Release Artifacts

M6 expects both Windows artifact types:

- Portable executable: `target/release/paperdesk-desktop.exe`
- Installer bundle: `target/release/bundle/**`

## Demo Tasks

- Offline demo: `examples/m6-demo-task-offline.json`
- Online demo: `examples/m6-demo-task-online.json`

## Documentation

- User manual: `docs/USER_MANUAL.md`
- M6 release checklist: `docs/M6_RELEASE_CHECKLIST.md`
- Frozen contract baseline: `docs/契约基线说明.md`
