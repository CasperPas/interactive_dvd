# Copies the Windows FFmpeg bundle built by tools/make-lgpl-ffmpeg.sh win64 into third_party/ffmpeg/,
# where packaging/windows/make-windows-packages.ps1 reads it. Every listed file is checked against the
# SHA-256 list (-Pins) before anything is copied; a file that differs is refused.
#
# Usage (from the repository root):
#   pwsh tools/fetch-ffmpeg.ps1 -From <bundle folder> [-Pins <sha256 list>]
#
# The default list, tools/ffmpeg-windows-bundle.sha256, is for one build: a new build of the same
# sources gives different bytes. After a rebuild, give that build's own list.
#
# The bundle folder is the win64 output: bin/ (ffmpeg.exe, ffprobe.exe, DLLs) and licences/.

[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$From,
    [string]$Dest = 'third_party/ffmpeg',
    [string]$Pins = (Join-Path $PSScriptRoot 'ffmpeg-windows-bundle.sha256')
)

$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Source = (Resolve-Path -LiteralPath $From).Path
$Target = Join-Path $Root $Dest
$Pins = (Resolve-Path -LiteralPath $Pins).Path

# Each line is "<sha256> *<path relative to the bundle folder>" (sha256sum format).
$entries = foreach ($line in Get-Content -LiteralPath $Pins) {
    if ($line.Trim() -eq '') { continue }
    if ($line -notmatch '^([0-9a-f]{64}) \*(.+)$') { throw "bad line in ${Pins}: $line" }
    [pscustomobject]@{ Hash = $Matches[1]; Path = $Matches[2] }
}

# Check everything first, so a bad bundle leaves third_party/ffmpeg untouched.
foreach ($entry in $entries) {
    $file = Join-Path $Source $entry.Path
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "missing from the bundle: $($entry.Path)" }
    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLower()
    if ($actual -ne $entry.Hash) {
        throw "SHA-256 of $($entry.Path) is $actual, pinned $($entry.Hash)"
    }
}

if (Test-Path -LiteralPath $Target) { Remove-Item -Recurse -Force -LiteralPath $Target }
foreach ($entry in $entries) {
    $to = Join-Path $Target $entry.Path
    New-Item -ItemType Directory -Force -Path (Split-Path $to) | Out-Null
    Copy-Item -LiteralPath (Join-Path $Source $entry.Path) -Destination $to
}
Write-Host "Copied $($entries.Count) files to $Target (SHA-256 checked)"
