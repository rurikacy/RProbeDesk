param(
    [Parameter(Mandatory)][string]$Target,
    [Parameter(Mandatory)][string]$Destination
)
$ErrorActionPreference = 'Stop'
$encoding = [Console]::OutputEncoding
try {
    [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
    $json = & cargo metadata --locked --format-version 1 --filter-platform $Target --manifest-path "$PSScriptRoot/Cargo.toml"
    if ($LASTEXITCODE) { throw 'Unable to resolve the locked Rust dependency graph' }
} finally {
    [Console]::OutputEncoding = $encoding
}
$packages = ($json | ConvertFrom-Json).packages | Where-Object source | Sort-Object name, version
$directories = @{}
foreach ($package in $packages) {
    $directories[$package.name] = Split-Path -Parent $package.manifest_path
}

# A few crates omit the workspace license from their published subdirectory.
$shared = @{ 'alloc-stdlib' = 'alloc-no-stdlib'; 'jni-sys-macros' = 'jni-sys'; 'selectors' = 'cssparser' }
$output = [IO.StreamWriter]::new("$Destination/Rust-Windows-dependencies.txt", $false, [Text.UTF8Encoding]::new($false))
try {
    foreach ($package in $packages) {
        $dir = Split-Path -Parent $package.manifest_path
        if ($shared.ContainsKey($package.name)) { $dir = $directories[$shared[$package.name]] }
        $files = Get-ChildItem -LiteralPath $dir -File | Where-Object Name -Match '^(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE|UNLICENSE)' | Sort-Object Name
        if (!$files -and $package.repository -eq 'https://github.com/wravery/webview2-rs') {
            $files = Get-Item -LiteralPath "$PSScriptRoot/licenses/webview2-rs-LICENSE.txt"
        }
        if (!$files) { throw "Missing license for $($package.name) $($package.version)" }
        $output.WriteLine("$($package.name) $($package.version) - $($package.license)")
        $output.WriteLine("https://crates.io/crates/$($package.name)/$($package.version)")
        $output.WriteLine($package.repository)
        foreach ($file in $files) {
            $output.WriteLine($file.Name)
            $output.WriteLine([IO.File]::ReadAllText($file.FullName))
        }
        $output.WriteLine()
    }
} finally {
    $output.Dispose()
}
Copy-Item -Path "$PSScriptRoot/licenses/WebView2-SDK-*.txt" -Destination $Destination
# The loader is part of the same locked crate for both toolchains.
Join-Path $directories['webview2-com-sys'] 'x64/WebView2Loader.dll'
