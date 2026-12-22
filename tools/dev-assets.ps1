<#
  Puts the pinned programs and models into .local (see crates/assets/assets.json).

    pwsh tools/dev-assets.ps1          show what is missing; downloads nothing
    pwsh tools/dev-assets.ps1 -Get     download, check the hash and unpack what is missing

  With -Installer, for tools/release.ps1: puts the files of the installer into a new folder,
  from files whose hash is right, instead of trusting what is in .local.

  Downloaded archives stay in .local/download. POTOA_DEV_ASSETS names another .local.
#>
param([switch]$Get, [string]$Installer)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$local = $env:POTOA_DEV_ASSETS ? $env:POTOA_DEV_ASSETS : (Join-Path $root '.local')
$assets = Get-Content (Join-Path $root 'crates/assets/assets.json') -Raw | ConvertFrom-Json

function Test-Hash($file, $asset) {
    (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -eq $asset.sha256
}

# The file with the hash in the list: the asset itself, or the archive it is unpacked from.
function Get-Verified($asset) {
    $file = Join-Path $local ($asset.unpack ? "download/$($asset.id)-$($asset.version).zip" : $asset.path)
    if (-not (Test-Path -LiteralPath $file)) {
        if (-not $asset.url) { throw "missing: $($asset.path). Make it: python -I tools/build-places.py" }
        if (-not $Get) { throw "missing: $($asset.id). Run again with -Get" }
        New-Item -ItemType Directory -Force (Split-Path $file) | Out-Null
        $part = "$file.part"
        curl.exe --fail --location --silent --show-error --output $part $asset.url
        if ($LASTEXITCODE -ne 0) { throw "download failed: $($asset.id)" }
        if (-not (Test-Hash $part $asset)) { throw "wrong hash: $part" }
        Move-Item -LiteralPath $part -Destination $file
    }
    if (-not (Test-Hash $file $asset)) { throw "wrong hash: $file" }
    $file
}

function Expand-Asset($asset, $file, $into) {
    $unpacked = Join-Path $local "download/$($asset.id)-unpacked"
    if (Test-Path -LiteralPath $unpacked) { Remove-Item -LiteralPath $unpacked -Recurse -Force }
    Expand-Archive -LiteralPath $file -DestinationPath $unpacked
    foreach ($step in $asset.unpack) {
        $to = Join-Path $into $step.to
        if ($step.from -eq '.') {
            New-Item -ItemType Directory -Force $to | Out-Null
            Get-ChildItem -LiteralPath $unpacked | Copy-Item -Destination $to -Recurse -Force
        } else {
            New-Item -ItemType Directory -Force (Split-Path $to) | Out-Null
            Copy-Item -LiteralPath (Join-Path $unpacked $step.from) -Destination $to -Force
        }
    }
    Remove-Item -LiteralPath $unpacked -Recurse -Force
}

if ($Installer) {
    if (Test-Path -LiteralPath $Installer) { throw "$Installer exists already" }
    foreach ($asset in $assets | Where-Object { -not $_.downloaded }) {
        $file = Get-Verified $asset
        if ($asset.unpack) { Expand-Asset $asset $file $Installer }
        else {
            $to = Join-Path $Installer $asset.path
            New-Item -ItemType Directory -Force (Split-Path $to) | Out-Null
            Copy-Item -LiteralPath $file -Destination $to
        }
        "verified $($asset.path)"
    }
    return
}

foreach ($asset in $assets) {
    if (Test-Path -LiteralPath (Join-Path $local $asset.path)) { "ok       $($asset.path)" }
    elseif (-not $asset.url) { "missing  $($asset.path) (make it: python -I tools/build-places.py)" }
    elseif (-not $Get) { "missing  $($asset.path) ($([math]::Round($asset.bytes / 1MB, 1)) MB)" }
    else {
        $file = Get-Verified $asset
        if ($asset.unpack) { Expand-Asset $asset $file $local }
        "got      $($asset.path)"
    }
}
