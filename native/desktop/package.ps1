param(
    [Parameter(Mandatory)][string]$Exe,
    [string]$WixDir,
    [string]$OutputDirectory
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
$version = (Get-Content -Raw -LiteralPath "$PSScriptRoot/tauri.conf.json" | ConvertFrom-Json).version
$launcher = Get-Item -LiteralPath $Exe
if ($launcher.VersionInfo.ProductVersion -ne $version) { throw "Expected RProbeDesk $version" }
$catalog = Get-Item -LiteralPath "$root/app/build/generated/catalogResources/rprobe-catalog.jar"
if (!$WixDir) { $WixDir = (Get-Command candle.exe).Source | Split-Path }
if (!$OutputDirectory) { $OutputDirectory = "$root/dist/$version" }
$output = New-Item -ItemType Directory -Path $OutputDirectory -Force
$msi = Join-Path $output.FullName "RProbeDesk-$version-windows-x64.msi"

# A fresh staging directory prevents stale files from entering the cabinet.
$build = New-Item -ItemType Directory -Path "$root/build/windows-msi" -Force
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

    foreach ($folder in 'scrcpy', 'licenses', 'sources') {
        $files = Get-ChildItem -LiteralPath "$stage/tools/$folder" -File | Sort-Object Name
        $include = @('<Include xmlns="http://schemas.microsoft.com/wix/2006/wi">')
        foreach ($file in $files) {
            $source = [System.Security.SecurityElement]::Escape($file.FullName)
            $include += "<File Source=""$source"" />"
        }
        $include += '</Include>'
        Set-Content -LiteralPath "$stage/$folder.wxi" -Value $include -Encoding UTF8
    }
    $defines = @("-dVersion=$version", "-dStage=$stage")
    if (Test-Path -LiteralPath "$stage/WebView2Loader.dll") { $defines += '-dDynamicLoader=1' }
    & "$WixDir/candle.exe" -nologo -arch x64 @defines "-I$stage" -out "$stage/desktop.wixobj" "$PSScriptRoot/desktop.wxs"
    if ($LASTEXITCODE) { throw "WiX candle failed ($LASTEXITCODE)" }
    # LocalAppData is intentional for this per-user package. Keep the original
    # installer's same-version rebuild policy (inclusive upgrade and emus).
    & "$WixDir/light.exe" -nologo -ext WixUIExtension -cultures:en-us -spdb -sice:ICE91 -sice:ICE61 -sice:ICE40 -out "$stage/desktop.msi" "$stage/desktop.wixobj"
    if ($LASTEXITCODE) { throw "WiX light failed ($LASTEXITCODE)" }
    Copy-Item -LiteralPath "$stage/desktop.msi" -Destination $msi -Force
    $hash = Get-FileHash -Algorithm SHA256 -LiteralPath $msi
    "$($hash.Hash.ToLowerInvariant())  $(Split-Path $msi -Leaf)" | Set-Content -Encoding ascii -LiteralPath "$output/SHA256SUMS.txt"
    $hash
} finally {
    $dir = (Resolve-Path -LiteralPath $stage.FullName).Path
    if ((Split-Path -Parent $dir) -eq $build.FullName) {
        Remove-Item -LiteralPath $dir -Recurse -Force
    }
}
