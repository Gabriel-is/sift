# Downloads libmpv for Windows into vendor\mpv: the mpv project's own LGPL
# build, pinned by version and SHA-256 (same build scrub uses).
# trees finds it there when run from the checkout; release zips ship it next
# to trees.exe. Without it trees still works, just without video previews.
#
# Usage: scripts\fetch-libmpv.ps1 [-Dest <folder>]
param([string]$Dest = "")
$ErrorActionPreference = "Stop"
$Version = "0.42.0"
$Sha256 = "8e5f77430efc53ef175804ba6618527e3af0448a0dcabf04d3cc72659d1a6fce"

$root = Split-Path $PSScriptRoot -Parent
$dest = if ($Dest) { $Dest } else { Join-Path $root "vendor\mpv" }
New-Item -ItemType Directory -Force $dest | Out-Null
$name = "libmpv-v$Version-x86_64-w64-mingw32-lgpl.zip"
$url = "https://github.com/mpv-player/mpv/releases/download/v$Version/$name"
$archive = Join-Path $dest $name
Write-Host "Downloading $name..."
Invoke-WebRequest $url -OutFile $archive
$got = (Get-FileHash $archive -Algorithm SHA256).Hash.ToLower()
if ($got -ne $Sha256) {
    Remove-Item $archive
    throw "checksum mismatch for $name (got $got, want $Sha256)"
}
$tmp = Join-Path $dest "unpack"
if (Test-Path $tmp) { Remove-Item -Recurse -Force $tmp }
Expand-Archive $archive -DestinationPath $tmp
Copy-Item (Join-Path $tmp "libmpv-2.dll"), (Join-Path $tmp "LICENSE.LGPL") $dest -Force
Remove-Item -Recurse -Force $tmp
Remove-Item $archive
Write-Host "libmpv ready: $(Join-Path $dest 'libmpv-2.dll')"
