<#
  Makes the installer: verified programs and data, licenses, build, hash.

    pwsh tools/release.ps1            download nothing
    pwsh tools/release.ps1 -Get       download missing archives of the installer (about 60 MB)
    pwsh tools/release.ps1 -Jobs 2    easier on the PC (default 4)

  The steps before and after are in docs/DEVELOPMENT.md. Installs nothing on this PC.
  src-tauri/tauri.release.conf.json adds the files to the installer. It is a file of its own
  because Tauri wants them to exist even for `cargo check`.
#>
param([switch]$Get, [ValidateRange(1, 64)][int]$Jobs = 4)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path $PSScriptRoot
$files = Join-Path $root 'target/installer-files'
$bundles = Join-Path $root 'target/release/bundle/nsis'
$before = $env:POTOA_DEV_ASSETS, $env:CARGO_BUILD_JOBS, $env:CARGO_ENCODED_RUSTFLAGS
Push-Location $root
try {
    if (git status --porcelain) { throw 'commit your changes first: an installer belongs to one commit' }

    '1. programs and data'
    if (Test-Path $files) { Remove-Item $files -Recurse -Force }
    & (Join-Path $PSScriptRoot 'dev-assets.ps1') -Installer $files -Get:$Get

    '2. licenses'
    $env:POTOA_DEV_ASSETS = $files
    node tools/update-licenses.mjs
    if (git status --porcelain) { throw 'crates/engine/src/licenses.json changed: look at it, commit it and start again' }

    # Of llama.cpp only the server is used.
    $llama = Join-Path $files 'bin/llama-vulkan'
    Get-ChildItem $llama -File |
        Where-Object { $_.Name -match '(\.exe|-impl\.dll)$' -and $_.Name -notmatch '^llama-server' } |
        Remove-Item

    # Windows does not come with the C++ runtime that llama.cpp and ONNX Runtime need. Next to
    # the programs it works without an installer of its own, which would ask for admin rights.
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    $studio = & $vswhere -products * -latest -property installationPath
    $runtime = Get-ChildItem "$studio/VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT" -Directory |
        Sort-Object { [version]$_.Parent.Parent.Name } | Select-Object -Last 1
    if (-not $runtime) { throw 'no C++ runtime in the redistributables of Visual Studio' }
    foreach ($name in 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
        foreach ($folder in $files, $llama) { Copy-Item (Join-Path $runtime $name) $folder }
    }

    '3. build'
    if (Test-Path $bundles) { Remove-Item $bundles -Recurse -Force }
    $env:CARGO_BUILD_JOBS = $Jobs
    # Error messages of Rust name source files. Without this they would tell who built it.
    $cargo = $env:CARGO_HOME ? $env:CARGO_HOME : (Join-Path $HOME '.cargo')
    $env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$HOME=home", "--remap-path-prefix=$cargo=cargo",
        "--remap-path-prefix=$root=potoa", '-Clink-arg=/PDBALTPATH:%_PDB%') -join [char]0x1f
    pnpm tauri build --config src-tauri/tauri.release.conf.json

    # Release builds must not listen to POTOA_DEV_*, nor know this PC.
    $program = [IO.File]::ReadAllBytes((Join-Path $root 'target/release/potoa.exe'))
    foreach ($encoding in [Text.Encoding]::Latin1, [Text.Encoding]::Unicode) {
        $text = $encoding.GetString($program)
        foreach ($word in 'POTOA_DEV', $HOME, $HOME.Replace('\', '/'), $root) {
            if ($text.Contains($word, [StringComparison]::OrdinalIgnoreCase)) { throw "potoa.exe contains $word" }
        }
    }

    '4. result'
    $installer = Get-ChildItem $bundles -Filter *.exe
    $hash = (Get-FileHash $installer -Algorithm SHA256).Hash.ToLower()
    "$hash *$($installer.Name)" | Set-Content "$installer.sha256"
    "file     $installer"
    "size     $([math]::Round($installer.Length / 1MB, 1)) MB"
    "sha256   $hash"
    "commit   $(git rev-parse HEAD)"
    'signed   no'
} finally {
    $env:POTOA_DEV_ASSETS, $env:CARGO_BUILD_JOBS, $env:CARGO_ENCODED_RUSTFLAGS = $before
    Pop-Location
}
