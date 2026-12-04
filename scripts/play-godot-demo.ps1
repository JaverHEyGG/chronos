$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
$ChronosExe = Join-Path $RepoRoot "target\release\chronos-desktop.exe"
$GodotExe = "C:\Users\EGOR\Desktop\krodot\bin\godot.windows.editor.x86_64.exe"
$GodotProj = Join-Path $RepoRoot "examples\godot-chest-test"

if (-not (Test-Path $ChronosExe)) {
    throw "Chronos desktop binary not found at $ChronosExe. Run 'cd apps/desktop && npx tauri build' first."
}
if (-not (Test-Path $GodotExe)) {
    throw "Godot binary not found at $GodotExe."
}

if (-not (Get-Process chronos-desktop -ErrorAction SilentlyContinue)) {
    Start-Process -FilePath $ChronosExe
    Start-Sleep -Seconds 3
}

Start-Process -FilePath $GodotExe -ArgumentList "--path", $GodotProj
