# Build offline distributions with the checked-in assets, without the capture video.
[CmdletBinding()]
param([switch]$Check)

$ErrorActionPreference = 'Stop'
function Invoke-RainyNightTool {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed with exit code $LASTEXITCODE" }
}

$existingFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
try {
    . (Join-Path $PSScriptRoot 'environment.ps1')
    New-Item -ItemType Directory -Path 'dist/v2' -Force | Out-Null
    if ($Check) {
        Invoke-RainyNightTool 'cargo' @('fmt','--all','--','--check')
        Invoke-RainyNightTool 'cargo' @('test','--release','--locked')
        Invoke-RainyNightTool 'cargo' @('clippy','--release','--locked','--all-targets','--all-features','--','-D','warnings')
        Invoke-RainyNightTool 'cargo' @('clippy','--release','--locked','--lib','--target','wasm32-unknown-unknown','--','-D','warnings')
    }
    # Exclude local project and registry paths from distributed panic messages.
    # The encoded form preserves arguments containing spaces in directory names.
    $flags = @()
    if ($existingFlags) {
        $flags += $existingFlags -split [char]31
    } elseif ($env:RUSTFLAGS) {
        $flags += $env:RUSTFLAGS.Trim() -split ' +'
    }
    $cargoRoot = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $flags += "--remap-path-prefix=$((Get-Location).Path)=/rainy-night"
    $flags += "--remap-path-prefix=$cargoRoot=/cargo"
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    Invoke-RainyNightTool 'cargo' @('build','--locked','--release','--bin','RainyNight')
    Copy-Item -LiteralPath 'target/release/RainyNight.exe' -Destination 'dist/v2/RainyNight.exe'
    Invoke-RainyNightTool 'pnpm' @('run','build:web')
    Invoke-RainyNightTool 'pnpm' @('exec','node','tools/notices.mjs')
    if ($Check) {
        Invoke-RainyNightTool 'pnpm' @('exec','node','tools/test-lighting.mjs')
        Invoke-RainyNightTool 'pnpm' @('run','test:web','--full')
    }
    $windows = @('dist/v2/RainyNight.exe', 'tools/使用说明.txt', 'ASSETS.md', 'dist/v2/THIRD_PARTY.txt')
    $site = @('index.html','rain.png','rainy.js','rainy_bg.wasm','main.js','style.css','THIRD_PARTY.txt') |
        ForEach-Object { Join-Path 'dist/v2/web' $_ }
    Compress-Archive -LiteralPath $windows -DestinationPath 'dist/v2/RainyNight-Windows-x64.zip' -Force
    Compress-Archive -LiteralPath $site -DestinationPath 'dist/v2/RainyNight-Web.zip' -Force
    Get-ChildItem -Path 'dist/v2' -File | Format-Table Name, Length
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $existingFlags
    Pop-Location
}
