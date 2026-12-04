$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
$JavaRoot = Join-Path $RepoRoot "sdk\java"
$OutDir = Join-Path $JavaRoot "out"

if (-not (Get-Command javac -ErrorAction SilentlyContinue)) {
    throw "javac not found in PATH"
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$Sources = Get-ChildItem -Recurse -Filter *.java (Join-Path $JavaRoot "src") | ForEach-Object { $_.FullName }
& javac --release 17 -d $OutDir @Sources
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

& javac --release 17 -cp $OutDir -d $OutDir (Join-Path $JavaRoot "examples\ChestProbe.java")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

& java -cp $OutDir dev.chronos.adapter.SdkSelfTest
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
