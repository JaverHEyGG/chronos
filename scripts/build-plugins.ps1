$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
$PluginSrc = Join-Path $RepoRoot "plugins\interaction-audit"
$DistDir = Join-Path $RepoRoot "plugins\dist\interaction-audit"

Push-Location $PluginSrc
try {
    cargo build --release --target wasm32-unknown-unknown
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}

$WasmBuilt = Join-Path $PluginSrc "target\wasm32-unknown-unknown\release\interaction_audit.wasm"
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
$WasmDist = Join-Path $DistDir "plugin.wasm"
Copy-Item -Force $WasmBuilt $WasmDist

$Hash = (Get-FileHash -Algorithm SHA256 $WasmDist).Hash.ToLowerInvariant()
$Manifest = Get-Content -Raw (Join-Path $PluginSrc "plugin.json") | ConvertFrom-Json
$Manifest.sha256 = $Hash
$JsonText = $Manifest | ConvertTo-Json -Depth 5
[System.IO.File]::WriteAllText((Join-Path $DistDir "plugin.json"), $JsonText, [System.Text.UTF8Encoding]::new($false))

Write-Host "Built interaction-audit plugin -> $DistDir (sha256: $Hash)"
