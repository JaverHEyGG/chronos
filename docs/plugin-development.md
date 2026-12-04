# Plugin Development Guide

Chronos plugins are sandboxed WebAssembly (`wasm32-unknown-unknown`) modules executed via Wasmtime to analyze recorded events and emit annotations.

## Discovery & Manifest

Chronos searches for plugin directories containing `plugin.json` in:
1. `<app_data_dir>/plugins/`
2. Bundled application resources (`plugins/`)
3. Directories listed in `CHRONOS_PLUGIN_PATH`

Example `plugin.json`:

```json
{
  "id": "interaction-audit",
  "name": "Interaction Audit",
  "version": "0.1.0",
  "api_version": 1,
  "description": "Audits recordings for denied interactions and applied patches.",
  "entry": "plugin.wasm",
  "sha256": "<hex-sha256-of-plugin-wasm>",
  "permissions": []
}
```

## Sandbox Constraints

Before loading, `chronos-plugin` validates:
- `id` matches `^[a-z0-9][a-z0-9-]{1,63}$`
- `api_version == 1`
- `plugin.wasm` is `<= 8 MiB` and matches the manifest `sha256`
- **Import whitelist**: only `chronos.log(ptr: i32, len: i32)` is allowed. Modules importing `wasi_snapshot_preview1` or any other host function are rejected (WASI with zero preopens is planned for a future release).
- **Runtime limits**: `10,000,000` fuel units per call and `32 MiB` linear memory via Wasmtime `StoreLimits`. Each run uses a fresh `Store`.

## ABI Specification

Required exports:
- `memory`: linear WebAssembly memory
- `chronos_alloc(len: i32) -> i32`: allocates `len` bytes in guest memory for the host to write UTF-8 event JSON
- `chronos_on_event(ptr: i32, len: i32) -> i64`: processes one serialized `Event` and returns `(out_ptr << 32) | out_len` (or `0` for no annotations)

Optional export:
- `chronos_finish() -> i64`: called after all events are processed to emit summary annotations

Output JSON payload format:

```json
{
  "annotations": [
    { "seq": 12, "severity": "warning", "message": "Denied chest access" }
  ]
}
```

Valid severities: `info`, `warning`, `error`.

## Building the Example Plugin

See [`plugins/interaction-audit`](../plugins/interaction-audit/src/lib.rs) and run:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-plugins.ps1
```

Or on Linux/macOS:

```bash
./scripts/build-plugins.sh
```
