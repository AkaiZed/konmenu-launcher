# Builds KonMenu and makes release/KonMenu-Setup-<version>.exe, the one file end users download.
# It holds the launcher only: the K-ON! data folder is copyrighted, so users get it themselves.
#   npm run package                    build, then pack
#   npm run package -- -SkipBuild      pack the exe that is already built
param([switch]$SkipBuild)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root 'src-tauri\target\release\konmenu-launcher.exe'
$out = Join-Path $root 'release'

Push-Location $root
try {
    if ($SkipBuild) {
        if (-not (Test-Path $exe)) { throw 'No exe yet. Run without -SkipBuild.' }
        $built = (Get-Item $exe).LastWriteTime
        $newer = @(Get-ChildItem src, src-tauri\src, src-tauri\Cargo.toml, src-tauri\tauri.conf.json -Recurse -File |
            Where-Object { $_.LastWriteTime -gt $built })
        if ($newer.Count) { throw "The exe is older than: $($newer.Name -join ', '). Run without -SkipBuild." }
    } else {
        if (Get-Process konmenu-launcher -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) {
            throw 'KonMenu is running. Quit it from the tray icon, then try again.'
        }
        npm run tauri -- build --no-bundle
        if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
    }

    $version = (Get-Content 'src-tauri\tauri.conf.json' -Raw -Encoding UTF8 | ConvertFrom-Json).version
    $setup = Join-Path $out "KonMenu-Setup-$version.exe"
    $payload = Join-Path $out 'payload.zip'
    New-Item -ItemType Directory -Force $out | Out-Null
    foreach ($old in $payload, $setup) { if (Test-Path $old) { Remove-Item $old -Force } }

    & "$env:SystemRoot\System32\tar.exe" -a -c -f $payload -C (Split-Path $exe -Parent) (Split-Path $exe -Leaf) `
        -C $PSScriptRoot 'HUONG_DAN.txt'
    if ($LASTEXITCODE -ne 0) { throw 'Packing the installer files failed.' }
    & "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /platform:x64 /optimize /codepage:65001 `
        "/out:$setup" "/win32icon:src-tauri\icons\icon.ico" "/win32manifest:scripts\Setup.manifest" "/resource:$payload,payload.zip" `
        /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:System.IO.Compression.dll /r:System.IO.Compression.FileSystem.dll `
        scripts\Setup.cs
    if ($LASTEXITCODE -ne 0) { throw 'Compiling the installer failed.' }
    Remove-Item $payload -Force
    '{0}  ({1:N1} MB)' -f $setup, ((Get-Item $setup).Length / 1MB)
} finally {
    Pop-Location
}
