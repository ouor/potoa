<#
  Puts the pinned programs and models for development into .local (see crates/assets/assets.json).

    pwsh tools/dev-assets.ps1          show what is missing; downloads nothing
    pwsh tools/dev-assets.ps1 -Get     download, check the hash and unpack what is missing
#>
param([switch]$Get)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$local = Join-Path $root '.local'
$assets = Get-Content (Join-Path $root 'crates/assets/assets.json') -Raw | ConvertFrom-Json

foreach ($asset in $assets) {
    $target = Join-Path $local $asset.path
    if (Test-Path -LiteralPath $target) { "ok       $($asset.path)"; continue }
    if (-not $asset.url) { "missing  $($asset.path) (made by a tool in this repository)"; continue }
    if (-not $Get) { "missing  $($asset.path) ($([math]::Round($asset.bytes / 1MB, 1)) MB)"; continue }

    $folder = Join-Path $local "download/$($asset.id)"
    New-Item -ItemType Directory -Force $folder, (Split-Path $target) | Out-Null
    $file = Join-Path $folder 'file.zip'
    curl.exe --fail --location --silent --show-error --output $file $asset.url
    if ($LASTEXITCODE -ne 0) { throw "download failed: $($asset.id)" }
    if ((Get-FileHash $file -Algorithm SHA256).Hash -ne $asset.sha256) { throw "wrong hash: $($asset.id)" }

    if ($asset.unpack) {
        $unpacked = Join-Path $folder 'unpacked'
        Expand-Archive -LiteralPath $file -DestinationPath $unpacked -Force
        foreach ($step in $asset.unpack) {
            $to = Join-Path $local $step.to
            if ($step.from -eq '.') {
                New-Item -ItemType Directory -Force $to | Out-Null
                Get-ChildItem -LiteralPath $unpacked | Copy-Item -Destination $to -Recurse -Force
            } else {
                Copy-Item -LiteralPath (Join-Path $unpacked $step.from) -Destination $to -Force
            }
        }
    } else {
        Copy-Item -LiteralPath $file -Destination $target
    }
    Remove-Item -LiteralPath $folder -Recurse -Force
    "got      $($asset.path)"
}
