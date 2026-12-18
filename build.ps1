param(
    [Parameter(Mandatory=$true)][string]$RomPath,
    [Parameter(Mandatory=$true)][string]$IplPath,
    [string]$SeedsPath = "",
    [switch]$Run
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    if (-not (Test-Path -LiteralPath (Join-Path $Root ".toolchain\cargo\bin\cargo.exe") -PathType Leaf)) {
        throw "Could not find Cargo. Install a stable Rust x64 MSVC toolchain and Windows C++ build tools. See README.md."
    }
    $env:RUSTUP_HOME = Join-Path $Root ".toolchain\rustup"
    $env:CARGO_HOME = Join-Path $Root ".toolchain\cargo"
    $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
}

$IplPath = (Resolve-Path -LiteralPath $IplPath -ErrorAction Stop).Path
if ((Get-Item -LiteralPath $IplPath).Length -ne 64 -or (Get-FileHash -LiteralPath $IplPath -Algorithm SHA256).Hash -ne "c95f88b299030d5afa55b1031e2b5ef2dff650c4b4e6bb6f8b1359436521278f") {
    throw "The supplied SPC700 IPL must be the supported 64-byte firmware. See README.md."
}
$RomPath = (Resolve-Path -LiteralPath $RomPath -ErrorAction Stop).Path
if ($SeedsPath) { $SeedsPath = (Resolve-Path -LiteralPath $SeedsPath -ErrorAction Stop).Path }
Push-Location $Root
$PreviousIpl = $env:BL_SPC700_IPL
try {
    $env:BL_SPC700_IPL = $IplPath
    Write-Host "=== 1. Running bl-recomp AOT static recompiler ==="
    $recompArgs = @("run", "--locked", "--release", "-p", "bl-recomp", "--", "--rom", $RomPath, "--out", "crates/bl-game/src/generated")
    if ($SeedsPath -and (Test-Path $SeedsPath)) {
        $recompArgs += @("--seeds", $SeedsPath)
    }
    & cargo @recompArgs
    if ($LASTEXITCODE -ne 0) { throw "ROM code generation failed (exit $LASTEXITCODE)." }

    Write-Host "=== 2. Building BahamutLagoonRWE (Windows x64 release) ==="
    & cargo build --locked --release -p bl-app
    if ($LASTEXITCODE -ne 0) { throw "Compilation failed (exit $LASTEXITCODE)." }

    if ($Run) {
        Write-Host "=== 3. Launching Bahamut Lagoon RUST Windows Edition ==="
        & target\release\BahamutLagoonRWE.exe --rom $RomPath
    }
} finally {
    $env:BL_SPC700_IPL = $PreviousIpl
    Pop-Location
}
