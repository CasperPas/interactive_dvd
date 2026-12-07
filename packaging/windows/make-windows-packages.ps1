# Makes the Windows packages of InterDVD: a portable .zip and a per-user .msi.
#
# Both hold the three programs (dvd-player, dvd-packer-gui, dvd-packer-cli), the LGPL
# libmpv-2.dll next to them as a separate, replaceable library, and the notices:
# LICENSE, NOTICE, THIRD-PARTY-NOTICES.html (generated from cargo metadata) and
# licenses/libmpv/ (LGPL texts and where the DLL's source is). ffmpeg is never bundled.
#
# Needs: Rust (MSVC), libmpv from tools/fetch-libmpv.ps1, cargo-about
# (`cargo install cargo-about --locked --features cli`) and, for the .msi, the WiX
# Toolset 5 .NET tool (`dotnet tool install --global wix --version 5.0.2`).
#
# Usage (from the repository root):
#   pwsh packaging/windows/make-windows-packages.ps1 [-OutDir dist] [-SkipMsi] [-SkipCompile]
#
# Output: <OutDir>/InterDVD-<version>-windows-x86_64.zip and .msi, and the unpacked
# staging folder <OutDir>/InterDVD-<version>-windows-x86_64/.

[CmdletBinding()]
param(
    [string]$OutDir = 'dist',
    [switch]$SkipMsi,
    [switch]$SkipCompile
)

$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Set-Location $Root

# Version from the workspace manifest ([workspace.package] version).
$Version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value
$Name = "InterDVD-$Version-windows-x86_64"
$Out = Join-Path $Root $OutDir
$Stage = Join-Path $Out $Name
$Libmpv = Join-Path $Root 'third_party/libmpv/libmpv-2.dll'
$Bins = @('dvd-player', 'dvd-packer-gui', 'dvd-packer-cli')

if (-not (Test-Path $Libmpv)) {
    throw "libmpv-2.dll missing: run pwsh tools/fetch-libmpv.ps1 first"
}

if (-not $SkipCompile) {
    Write-Host "Compiling release binaries"
    $cargoArgs = @('build', '--release', '--locked') + ($Bins | ForEach-Object { '-p', $_ })
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo failed ($LASTEXITCODE)" }
}

Write-Host "Staging $Stage"
if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
New-Item -ItemType Directory -Force (Join-Path $Stage 'licenses/libmpv') | Out-Null
$Release = Join-Path $Root 'target/release'
foreach ($b in $Bins) { Copy-Item (Join-Path $Release "$b.exe") $Stage }
Copy-Item $Libmpv $Stage
Copy-Item LICENSE, NOTICE $Stage
Copy-Item packaging/windows/README.txt $Stage
Copy-Item packaging/windows/LIBMPV-SOURCE.txt (Join-Path $Stage 'licenses/libmpv/SOURCE.txt')
Copy-Item packaging/licenses/LGPL-2.1.txt, packaging/licenses/LGPL-3.0.txt, packaging/licenses/GPL-3.0.txt (Join-Path $Stage 'licenses/libmpv')

Write-Host "Generating third-party notices"
& cargo about generate --config packaging/third-party-notices/about.toml --workspace `
    packaging/third-party-notices/about.hbs -o (Join-Path $Stage 'THIRD-PARTY-NOTICES.html')
if ($LASTEXITCODE -ne 0) { throw "cargo about failed ($LASTEXITCODE)" }

# No ffmpeg may ever be bundled.
$ff = Get-ChildItem -Recurse $Stage -Include 'ffmpeg*', 'ffprobe*', 'av*.dll', 'sw*.dll'
if ($ff) { throw "ffmpeg files found in the package: $($ff.Name -join ', ')" }

$Zip = Join-Path $Out "$Name.zip"
if (Test-Path $Zip) { Remove-Item -Force $Zip }
Write-Host "Writing $Zip"
Compress-Archive -Path $Stage -DestinationPath $Zip -CompressionLevel Optimal

if (-not $SkipMsi) {
    $Msi = Join-Path $Out "$Name.msi"
    Write-Host "Writing $Msi"
    # WiX product versions are numeric: 0.1.0 -> 0.1.0.0
    $MsiVersion = ($Version -replace '[^0-9.].*$', '')
    & wix build packaging/windows/interdvd.wxs -arch x64 `
        -d "Version=$MsiVersion" -d "StageDir=$Stage" -d "IconDir=$(Join-Path $Root 'packaging/icons')" -o $Msi
    if ($LASTEXITCODE -ne 0) { throw "wix failed ($LASTEXITCODE)" }
    $wixpdb = [IO.Path]::ChangeExtension($Msi, '.wixpdb')
    if (Test-Path $wixpdb) { Remove-Item $wixpdb }
}

Get-ChildItem $Out -File | Where-Object Name -like "$Name.*" |
    ForEach-Object { '{0}  {1:N1} MB' -f $_.Name, ($_.Length / 1MB) }
