$ErrorActionPreference = "Stop"

# link.exe PATH içinde değilse Visual Studio 2022 MSVC ve Windows SDK yollarını otomatik ekle
if (-not (Get-Command "link.exe" -ErrorAction SilentlyContinue)) {
    $msvcRoot = "C:\Program Files\Microsoft Visual Studio\2022"
    if (Test-Path $msvcRoot) {
        $linkExe = Get-ChildItem -Path $msvcRoot -Recurse -Filter "link.exe" -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match "Hostx64\\x64\\link\.exe$" } |
            Select-Object -First 1
        if ($linkExe) {
            $binDir = $linkExe.DirectoryName
            $vcToolsDir = Split-Path (Split-Path (Split-Path $binDir -Parent) -Parent) -Parent
            $vcLibDir = Join-Path $vcToolsDir "lib\x64"
            $env:PATH = "$binDir;$env:PATH"

            $kitsRoot = "C:\Program Files (x86)\Windows Kits\10\Lib"
            if (Test-Path $kitsRoot) {
                $latestSdk = Get-ChildItem -Path $kitsRoot -Directory | Sort-Object Name -Descending | Select-Object -First 1
                if ($latestSdk) {
                    $umLib = Join-Path $latestSdk.FullName "um\x64"
                    $ucrtLib = Join-Path $latestSdk.FullName "ucrt\x64"
                    $env:LIB = "$vcLibDir;$umLib;$ucrtLib;$env:LIB"
                }
            }
        }
    }
}

Write-Host "[1/2] UmbraBar ana uygulamasi derleniyor..." -ForegroundColor Cyan
cargo build --release --bin umbrabar --manifest-path "$PSScriptRoot\Cargo.toml"

Write-Host "[2/2] UmbraBar tek dosya Setup kurulum sihirbazi derleniyor..." -ForegroundColor Cyan
cargo build --release --bin umbrabar-setup --features embed-payload --manifest-path "$PSScriptRoot\Cargo.toml"

Write-Host ""
Write-Host "Derleme basariyla tamamlandi:" -ForegroundColor Green
Write-Host "  -> Uygulama : $PSScriptRoot\target\release\umbrabar.exe"
Write-Host "  -> Kurulum  : $PSScriptRoot\target\release\umbrabar-setup.exe"
