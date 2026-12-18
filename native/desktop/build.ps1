param([string]$WixDir, [string]$Zig)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
$originalPath = $env:Path
$originalZig = $env:RPROBE_ZIG
Push-Location $root
try {
    # Minimal GNU toolchains sometimes use Zig and LLD without MinGW windres.
    if ($Zig) {
        $env:RPROBE_ZIG = (Resolve-Path -LiteralPath $Zig).Path
        $bin = New-Item -ItemType Directory -Force "$root/build/zig-rc"
        $flags = @($env:RUSTFLAGS -split '\s+' | Where-Object { $_ })
        & rustc @flags "$PSScriptRoot/zig-rc.rs" -o "$bin/windres.exe"
        if ($LASTEXITCODE) { throw 'Could not build the Zig resource adapter' }
        $env:Path = "$bin;$env:Path"
    }
    $manifest = "$PSScriptRoot/Cargo.toml"
    & cargo build --manifest-path $manifest --locked --release
    if ($LASTEXITCODE) { throw 'Windows build failed' }
    $target = (cargo metadata --manifest-path $manifest --no-deps --format-version 1 | ConvertFrom-Json).target_directory
    if ($env:CARGO_BUILD_TARGET) { $target = Join-Path $target $env:CARGO_BUILD_TARGET }
    & "$PSScriptRoot/package.ps1" -Exe "$target/release/RProbeDesk.exe" -WixDir $WixDir
} finally {
    $env:Path = $originalPath
    $env:RPROBE_ZIG = $originalZig
    Pop-Location
}
