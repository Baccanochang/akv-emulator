param([string]$BuildDir = 'target/release', [string]$OutputDir = 'target/dist')
$ErrorActionPreference = 'Stop'
$build = (Resolve-Path -LiteralPath $BuildDir).Path
$dist = (New-Item -ItemType Directory -Force -Path $OutputDir).FullName
$compiler = Get-Command makensis.exe -ErrorAction SilentlyContinue
$nsis = if ($compiler) { $compiler.Source } elseif (Test-Path "$env:LOCALAPPDATA/tauri/NSIS/makensis.exe") {
    "$env:LOCALAPPDATA/tauri/NSIS/makensis.exe"
} else { "${env:ProgramFiles(x86)}/NSIS/makensis.exe" }
& $nsis /V2 "/DBUILD=$build" "/DDIST=$dist" "$PSScriptRoot/windows.nsi"
if ($LASTEXITCODE -ne 0) { throw 'Installer build failed' }
tar.exe -a -cf "$dist/AKV-Studio-Windows-x64.zip" -C $build akv-desktop.exe akv-server.exe -C "$PSScriptRoot/../.." LICENSE NOTICE.md -C "$PSScriptRoot/.." README.md
if ($LASTEXITCODE -ne 0) { throw 'Portable build failed' }
Get-FileHash -LiteralPath "$dist/AKV-Studio-Setup.exe","$dist/AKV-Studio-Windows-x64.zip" | ForEach-Object {
    "$($_.Hash)  $([IO.Path]::GetFileName($_.Path))"
} | Set-Content -Encoding ascii "$dist/SHA256SUMS"
Get-Content "$dist/SHA256SUMS"
