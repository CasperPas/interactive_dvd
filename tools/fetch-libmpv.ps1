# Downloads the LGPL libmpv build for Windows x86_64 into third_party/libmpv/ (git-ignored).
#
# Source: zhongfly/mpv-winbuild, asset `mpv-dev-lgpl-x86_64-*` (built with -Dgpl=false).
# The archive is pinned by URL and SHA-256; the DLL is never committed. dvd-player loads
# `libmpv-2.dll` at run time from (in order) the IDVD_LIBMPV path, the folder of the executable,
# then third_party/libmpv/ of this repository.
#
# Usage (from the repository root):  pwsh tools/fetch-libmpv.ps1
# Needs 7-Zip (`7z`) on PATH to unpack the .7z archive.

$ErrorActionPreference = 'Stop'

$Url = 'https://github.com/zhongfly/mpv-winbuild/releases/download/2026-12-06-2a106158fb/mpv-dev-lgpl-x86_64-20261206-git-2a106158fb.7z'
$Sha256 = 'd547484c5f86b6e5382f15f6e4721464ad8c353b909d9ec262066acbfc36440d'

$Root = Split-Path -Parent $PSScriptRoot
$Dest = Join-Path $Root 'third_party/libmpv'
$Archive = Join-Path $Dest 'mpv-dev-lgpl-x86_64.7z'

New-Item -ItemType Directory -Force $Dest | Out-Null
if (-not (Test-Path $Archive)) {
    Write-Host "Downloading $Url"
    Invoke-WebRequest -Uri $Url -OutFile $Archive -Headers @{ 'User-Agent' = 'interdvd-fetch-libmpv' }
}

$Actual = (Get-FileHash -Algorithm SHA256 $Archive).Hash.ToLowerInvariant()
if ($Actual -ne $Sha256) {
    Remove-Item $Archive
    throw "Checksum mismatch: expected $Sha256, got $Actual (archive deleted)"
}

& 7z x -y "-o$Dest" $Archive | Out-Null
if ($LASTEXITCODE -ne 0) { throw "7z failed with exit code $LASTEXITCODE" }

$Dll = Join-Path $Dest 'libmpv-2.dll'
if (-not (Test-Path $Dll)) { throw "libmpv-2.dll not found in the archive" }
Write-Host "libmpv ready: $Dll"
