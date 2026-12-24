param(
    [Parameter(Mandatory)][string]$Exe,
    [string]$OutputDirectory,
    [string]$NsisDir
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
$version = (Get-Content -Raw -LiteralPath "$PSScriptRoot/tauri.conf.json" | ConvertFrom-Json).version
$launcher = Get-Item -LiteralPath $Exe
if ($launcher.VersionInfo.ProductVersion -ne $version) { throw "Expected RProbeDesk $version" }
$catalog = Get-Item -LiteralPath "$root/app/build/generated/catalogResources/rprobe-catalog.jar"
if (!$NsisDir) { $NsisDir = (Get-Command makensis.exe).Source | Split-Path }
if (!$OutputDirectory) { $OutputDirectory = "$root/dist/$version" }
$output = New-Item -ItemType Directory -Path $OutputDirectory -Force
$installer = Join-Path $output.FullName "RProbeDesk-$version-windows-x64.exe"

# A fresh staging directory prevents stale files from entering the installer.
$build = New-Item -ItemType Directory -Path "$root/build/windows-installer" -Force
$stage = New-Item -ItemType Directory -Path (Join-Path $build.FullName ([guid]::NewGuid()))
try {
    & "$root/app/packaging/windows/stage-tools.ps1" -Cache "$root/app/build/windowsToolDownloads" -Destination "$stage/tools"
    Copy-Item -LiteralPath $launcher.FullName -Destination "$stage/RProbeDesk.exe"
    Copy-Item -LiteralPath $catalog.FullName, "$root/LICENSE.txt", "$root/THIRD-PARTY-NOTICES.md" -Destination $stage.FullName
    $licenses = "$root/app/src/commonMain/composeResources/files/licenses"
    Copy-Item -LiteralPath "$licenses/Rust-stdlib-COPYRIGHT.html", "$licenses/Apache-2.0.txt" -Destination "$stage/tools/licenses"
    $target = $env:CARGO_BUILD_TARGET
    if (!$target) { $target = (rustc -vV | Select-String '^host: ') -replace '^host: ', '' }
    $loader = & "$PSScriptRoot/collect-licenses.ps1" -Target $target -Destination "$stage/tools/licenses"
    # GNU builds import the DLL, whereas MSVC normally links the loader statically.
    $binary = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($launcher.FullName))
    if ($binary.IndexOf("WebView2Loader.dll" + [char]0, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        Copy-Item -LiteralPath $loader -Destination $stage.FullName
    }

    $nsis = Join-Path $NsisDir 'makensis.exe'
    if (!(Test-Path -LiteralPath $nsis)) { throw "makensis.exe not found in $NsisDir" }
    & $nsis "/DVERSION=$version" "/DSTAGE=$($stage.FullName)" "/DOUTFILE=$installer" "$PSScriptRoot/desktop.nsi"
    if ($LASTEXITCODE) { throw "NSIS failed ($LASTEXITCODE)" }
    $hash = Get-FileHash -Algorithm SHA256 -LiteralPath $installer
    $manifest = Join-Path $output.FullName 'SHA256SUMS.txt'
    $name = Split-Path $installer -Leaf
    $entries = @(
        if (Test-Path -LiteralPath $manifest) {
            Get-Content -LiteralPath $manifest | Where-Object { ($_ -split '\s+')[-1].TrimStart('*') -ne $name }
        }
        "$($hash.Hash.ToLowerInvariant())  $name"
    )
    Set-Content -Encoding ascii -LiteralPath $manifest -Value $entries
    $hash
} finally {
    $dir = (Resolve-Path -LiteralPath $stage.FullName).Path
    if ((Split-Path -Parent $dir) -eq $build.FullName) { Remove-Item -LiteralPath $dir -Recurse -Force }
}
