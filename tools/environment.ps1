# Dot-source to use the optional workspace-local toolchain in this shell.
# A fresh checkout can use the normal Rust and Windows SDK installations.
$rainyWork = Join-Path (Split-Path -Parent $PSScriptRoot) '.work'
$rainyToolchain = 'stable-x86_64-pc-windows-gnu'
if (Test-Path -LiteralPath (Join-Path $rainyWork "rustup\toolchains\$rainyToolchain\bin\rustc.exe")) {
    $env:RUSTUP_HOME = Join-Path $rainyWork 'rustup'
    $env:RUSTUP_TOOLCHAIN = $rainyToolchain
    $env:CARGO_HOME = Join-Path $rainyWork 'cargo'
    $env:CARGO_BUILD_JOBS = '4'
    $rainyBins = @(
        (Join-Path $rainyWork 'ucrt64\bin'),
        (Join-Path $rainyWork 'wasm-bindgen-0.2.114-x86_64-pc-windows-msvc')
    )
    foreach ($rainyBin in $rainyBins) {
        if ((Test-Path -LiteralPath $rainyBin) -and ($env:PATH -split ';') -notcontains $rainyBin) {
            $env:PATH = "$rainyBin;$env:PATH"
        }
    }
    # This tiny RC file needs no macro expansion. Git for Windows provides a
    # pass-through filter when the standalone binutils package has no gcc.
    $rainyGit = Get-Command 'git.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($rainyGit) {
        $rainyCat = Join-Path (Split-Path -Parent (Split-Path -Parent $rainyGit.Source)) 'usr\bin\cat.exe'
        if (Test-Path -LiteralPath $rainyCat) {
            $env:RAINY_NIGHT_CPP = $rainyCat.Replace('\','/')
        }
    }
}
