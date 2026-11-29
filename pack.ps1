# Builds the Common Vibeslop Rust Mod code mod and packs it: out\skate3-ride.kh2mod.
#   .\pack.ps1                      build and pack
#   .\pack.ps1 -Install <mods dir>  also copy it there as a folder mod
# Needs Rust (rust-toolchain.toml installs 1.99.0 + wasm32-unknown-unknown)
# and a clang that targets WebAssembly for two C dependencies (zstd, BLAKE3):
# LLVM's, or the Android NDK's; set $env:WASM_CLANG to its clang.exe.
param([string]$Install)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
if ($env:WASM_CLANG) {
    $env:CC_wasm32_unknown_unknown = $env:WASM_CLANG
    $env:AR_wasm32_unknown_unknown = Join-Path (Split-Path $env:WASM_CLANG) 'llvm-ar.exe'
}
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $here 'target' }
Push-Location $here
try {
    $ErrorActionPreference = 'Continue'
    cargo build --release -p skate3-ride 2>&1 | ForEach-Object { "$_" }
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    $ErrorActionPreference = 'Stop'
} finally { Pop-Location }
$out = Join-Path $here 'out\skate3-ride'
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item (Join-Path $here 'ride\mod.json') $out
Copy-Item (Join-Path $target 'wasm32-unknown-unknown\release\skate3_ride.wasm') (Join-Path $out 'mod.wasm')
Copy-Item (Join-Path $here 'LICENSE') (Join-Path $out 'LICENSE.txt')
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$package = Join-Path $here 'out\skate3-ride.kh2mod'
if (Test-Path $package) { Remove-Item -Force $package }
$zip = [System.IO.Compression.ZipFile]::Open($package, 'Create')
try {
    Get-ChildItem -File $out | ForEach-Object {
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $_.FullName, $_.Name, 'Optimal') | Out-Null
    }
} finally { $zip.Dispose() }
Write-Host "Packed $package"
if ($Install) {
    $dest = Join-Path $Install 'skate3-ride'
    if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
    Copy-Item -Recurse $out $dest
    Write-Host "Installed as a folder mod: $dest"
}
