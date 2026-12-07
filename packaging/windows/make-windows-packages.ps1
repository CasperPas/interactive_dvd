# Makes the Windows packages of InterDVD: a portable .zip and a per-user .msi.
#
# Both hold the three programs (dvd-player, dvd-packer-gui, dvd-packer-cli), the LGPL
# libmpv-2.dll next to them as a separate, replaceable library, the FFmpeg bundle (LGPL 2.1,
# in ffmpeg/, replaceable as well) and the notices: LICENSE, NOTICE, THIRD-PARTY-NOTICES.html,
# licenses/libmpv/ (LGPL texts and where the DLL's source is) and licenses/ffmpeg/ (the FFmpeg
# licence texts, the source notes and the configuration of the bundled programs).
#
# Needs: Rust (MSVC), libmpv from tools/fetch-libmpv.ps1, the FFmpeg bundle from
# tools/fetch-ffmpeg.ps1, Git for Windows (its bash runs tools/check-lgpl-ffmpeg.sh), cargo-about
# (`cargo install cargo-about --locked --features cli`) and, for the .msi, the WiX Toolset 5 .NET
# tool (`dotnet tool install --global wix --version 5.0.2`).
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
$Out = [IO.Path]::GetFullPath((Join-Path $Root $OutDir))
$Stage = Join-Path $Out $Name
$Libmpv = Join-Path $Root 'third_party/libmpv/libmpv-2.dll'
$FfBundle = Join-Path $Root 'third_party/ffmpeg'
$Bins = @('dvd-player', 'dvd-packer-gui', 'dvd-packer-cli')

if (-not (Test-Path $Libmpv)) {
    throw "libmpv-2.dll missing: run pwsh tools/fetch-libmpv.ps1 first"
}
if (-not (Test-Path (Join-Path $FfBundle 'bin/ffmpeg.exe'))) {
    throw "FFmpeg bundle missing: run pwsh tools/fetch-ffmpeg.ps1 -From <win64 bundle> first"
}

# bash from Git for Windows (not the WSL bash that System32 may hold).
$GitBash = @(
    (Join-Path $env:ProgramFiles 'Git/bin/bash.exe')
) + @(Get-Command bash -All -ErrorAction SilentlyContinue |
    Where-Object { $_.Source -notlike '*\System32\*' } | ForEach-Object { $_.Source }) |
    Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $GitBash) { throw 'Git for Windows bash not found (needed for tools/check-lgpl-ffmpeg.sh)' }

# The FFmpeg bundle must pass the licence and configuration check before it is packaged.
Write-Host 'Checking the FFmpeg bundle'
& $GitBash tools/check-lgpl-ffmpeg.sh --platform win64 third_party/ffmpeg/bin
if ($LASTEXITCODE -ne 0) { throw "FFmpeg bundle check failed ($LASTEXITCODE)" }

if (-not $SkipCompile) {
    Write-Host "Compiling release binaries"
    $cargoArgs = @('build', '--release', '--locked') + ($Bins | ForEach-Object { '-p', $_ })
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo failed ($LASTEXITCODE)" }
}

Write-Host "Staging $Stage"
if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
New-Item -ItemType Directory -Force (Join-Path $Stage 'licenses/libmpv') | Out-Null
New-Item -ItemType Directory -Force (Join-Path $Stage 'licenses/ffmpeg/gcc-runtime') | Out-Null
# Where cargo really puts its output (CARGO_TARGET_DIR or a cargo config may move it); a fixed
# path could package old programs.
$Release = Join-Path (& cargo metadata --no-deps --format-version 1 --locked | ConvertFrom-Json).target_directory 'release'
if (-not (Test-Path $Release)) { throw "no release programs in $Release" }
foreach ($b in $Bins) { Copy-Item (Join-Path $Release "$b.exe") $Stage }
Copy-Item $Libmpv $Stage
Copy-Item LICENSE, NOTICE $Stage
Copy-Item packaging/windows/README.txt $Stage
Copy-Item packaging/windows/LIBMPV-SOURCE.txt (Join-Path $Stage 'licenses/libmpv/SOURCE.txt')
Copy-Item packaging/licenses/LGPL-2.1.txt, packaging/licenses/LGPL-3.0.txt, packaging/licenses/GPL-3.0.txt (Join-Path $Stage 'licenses/libmpv')

# FFmpeg: the programs and DLLs beside the packer (the bundled lookup reads ffmpeg/ next to the
# program), and its notices under licenses/ffmpeg/.
$FfStage = Join-Path $Stage 'ffmpeg'
New-Item -ItemType Directory -Force $FfStage | Out-Null
Copy-Item (Join-Path $FfBundle 'bin/*') $FfStage
$FfLicences = Join-Path $Stage 'licenses/ffmpeg'
Copy-Item (Join-Path $FfBundle 'licences/*') $FfLicences -Recurse
Copy-Item packaging/licenses/windows-runtime/GCC-RUNTIME-EXCEPTION.txt, packaging/licenses/windows-runtime/winpthreads-COPYING.txt `
    (Join-Path $FfLicences 'gcc-runtime')
Copy-Item packaging/licenses/GPL-3.0.txt (Join-Path $FfLicences 'gcc-runtime')
# The source notes, with the configuration of the programs as this package holds them.
$BuildConf = & (Join-Path $FfStage 'ffmpeg.exe') -hide_banner -buildconf 2>&1
if ($LASTEXITCODE -ne 0) { throw "ffmpeg -buildconf failed ($LASTEXITCODE)" }
$SourceNotes = @(Get-Content packaging/FFMPEG-SOURCE.txt) + @($BuildConf | ForEach-Object { "$_" })
Set-Content -Path (Join-Path $FfLicences 'SOURCE.txt') -Value $SourceNotes -Encoding utf8

# ffmpeg programs and DLLs may only sit in the bundle folder ffmpeg/. Anything else fails the build.
$FfPrograms = '(?i)^(ffmpeg|ffprobe)[\w.-]*\.exe$|^(av|sw)[a-z]+-\d+\.dll$'
$stray = Get-ChildItem -Recurse -File $Stage | Where-Object {
    $_.Name -match $FfPrograms -and -not $_.FullName.StartsWith("$FfStage\")
}
if ($stray) { throw "ffmpeg files outside the bundle folder: $($stray.FullName -join ', ')" }

Write-Host "Generating third-party notices"
& cargo about generate --config packaging/third-party-notices/about.toml --workspace `
    packaging/third-party-notices/about.hbs -o (Join-Path $Stage 'THIRD-PARTY-NOTICES.html')
if ($LASTEXITCODE -ne 0) { throw "cargo about failed ($LASTEXITCODE)" }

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
