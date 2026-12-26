<#
  Every check of the repository in one go. Run it before merging.

    pwsh tools/check.ps1             everything
    pwsh tools/check.ps1 -NoModels   without the AI models, which need the GPU for minutes
    pwsh tools/check.ps1 -Jobs 2     easier on the PC (default 4)

  Rust and the UI are checked side by side, one step at a time each. The output of a step is
  in target/check. Tests with real programs, models and photos need the .local folder, or
  the one that POTOA_DEV_ASSETS names; what is missing is listed as SKIPPED.
  No step has a time limit: stopping tests that write files halfway proves nothing.
#>
param([switch]$NoModels, [ValidateRange(1, 64)][int]$Jobs = 4)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$assets = $env:POTOA_DEV_ASSETS ? $env:POTOA_DEV_ASSETS : (Join-Path $root '.local')
$logs = Join-Path $root 'target/check'
New-Item -ItemType Directory -Force $logs | Out-Null
if (-not (Test-Path (Join-Path $root 'node_modules'))) { throw 'run "pnpm install" first' }

# What the ignored tests need, relative to .local. `external` holds samples of others next to it.
$list = Get-Content (Join-Path $root 'crates/assets/assets.json') -Raw | ConvertFrom-Json
$path = @{}
foreach ($asset in $list) { $path[$asset.id] = $asset.path }
$faces = $path.onnxRuntime, $path.faceDetector, $path.faceRecognizer, 'faces/lfw/lfw_funneled'
$models = $path.llamaServer, $path.decisionModel, $path.decisionProjector, 'photos/coco'

# These only measure or take very long without optimization. Their comments tell how to run them.
$measurements = 'time_tiles', 'how_long_copies_take', 'how_long_an_import_takes', 'time_for_a_big_library', 'a_big_library_stays_usable', 'how_fast_it_is'

$rust = @(
    @{ Name = 'rust format'; Run = 'cargo fmt --all --check' }
    @{ Name = 'rust lint'; Run = 'cargo clippy --workspace --all-targets -- -D warnings' }
    @{ Name = 'rust tests'; Run = 'cargo test --workspace' }
    @{ Name = 'real files'; Ignored = '-p potoa-engine --lib --test real_files'
        Needs = $path.exifTool, $path.placeData, 'photos/coco' }
    @{ Name = 'real ExifTool'; Ignored = '-p potoa-exiftool'; Needs = $path.exifTool, '../external/exiftool_rs' }
    @{ Name = 'real HEIC'; Ignored = '-p potoa-media'; Needs = , '../external/heif-oxide/testdata' }
    @{ Name = 'real places'; Ignored = '-p potoa-geo'; Needs = , $path.placeData }
    @{ Name = 'real faces'; Ignored = '-p potoa-faces'; Needs = $faces + 'photos/coco-kids' }
    @{ Name = 'real groups'; Ignored = '-p potoa-engine --test real_faces'; Needs = $faces + 'photos/coco' }
    @{ Name = 'real model'; Ignored = '-p potoa-llama'; Needs = $models + $path.draftModel; Models = $true }
    @{ Name = 'real AI jobs'; Ignored = '-p potoa-engine --test real_ai'
        Needs = $models + $path.draftModel + $path.exifTool; Models = $true }
)
$ui = @(
    @{ Name = 'ui types'; Run = 'pnpm check' }
    @{ Name = 'ui lint'; Run = 'pnpm lint' }
    @{ Name = 'ui tests'; Run = "pnpm test --maxWorkers $Jobs" }
    @{ Name = 'ui build'; Run = 'pnpm build' }
)

foreach ($step in $rust | Where-Object Ignored) {
    # One model at a time fits on the GPU.
    $threads = $step.Models ? 1 : $Jobs
    $skip = ($measurements | ForEach-Object { "--skip $_" }) -join ' '
    $step.Run = "cargo test $($step.Ignored) -- --ignored --test-threads $threads $skip"
    $missing = @($step.Needs | Where-Object { -not (Test-Path (Join-Path $assets $_)) })
    if ($step.Models -and $NoModels) { $step.Skipped = '-NoModels' }
    elseif ($missing) { $step.Skipped = "missing in .local: $($missing -join ', ')" }
}

$chain = {
    param($steps, $root, $logs)
    Set-Location $root
    $PSNativeCommandUseErrorActionPreference = $false
    foreach ($step in $steps) {
        if ($step.Skipped) { continue }
        $log = Join-Path $logs "$($step.Name -replace ' ', '-').log"
        $watch = [Diagnostics.Stopwatch]::StartNew()
        cmd /c "$($step.Run) > `"$log`" 2>&1"
        [pscustomobject]@{ Name = $step.Name; Run = $step.Run; Ok = $LASTEXITCODE -eq 0; Log = $log; Seconds = $watch.Elapsed.TotalSeconds }
    }
}

# Children inherit both, so the PC stays usable.
$me = Get-Process -Id $PID
$before = $me.PriorityClass, $env:CARGO_BUILD_JOBS, $env:RUST_TEST_THREADS, $env:POTOA_DEV_ASSETS
$running = @()
try {
    $me.PriorityClass = 'BelowNormal'
    $env:CARGO_BUILD_JOBS = $Jobs
    $env:RUST_TEST_THREADS = $Jobs
    $env:POTOA_DEV_ASSETS = $assets
    $running = foreach ($steps in $rust, $ui) {
        Start-ThreadJob $chain -ArgumentList $steps, $root, $logs
    }
    $failed = @()
    $running | Receive-Job -Wait | ForEach-Object {
        '{0,-8} {1,-14} {2,5:n0} s' -f ($_.Ok ? 'ok' : 'FAILED'), $_.Name, $_.Seconds
        if (-not $_.Ok) {
            $failed += $_.Name
            Get-Content $_.Log -Tail 40 | ForEach-Object { "    $_" }
            "    command: $($_.Run)"
            "    all output: $($_.Log)"
        }
    }
} finally {
    $running | Remove-Job -Force
    $me.PriorityClass = $before[0]
    $env:CARGO_BUILD_JOBS, $env:RUST_TEST_THREADS, $env:POTOA_DEV_ASSETS = $before[1..3]
}

''
$skipped = @($rust | Where-Object Skipped)
foreach ($step in $skipped) { 'SKIPPED  {0,-14} {1}' -f $step.Name, $step.Skipped }
"not run: tests that only measure ($($measurements -join ', '))"

# A new ignored test elsewhere must not go unnoticed.
$known = 'core', 'engine', 'exiftool', 'faces', 'geo', 'llama', 'media'
$unknown = Get-ChildItem (Join-Path $root 'crates'), (Join-Path $root 'src-tauri/src') -Recurse -Filter *.rs |
    Where-Object { $_.FullName -notmatch "[\\/]crates[\\/]($($known -join '|'))[\\/]" } |
    Select-String '^\s*#\[ignore' | Select-Object -ExpandProperty Path -Unique
foreach ($file in $unknown) { "NOT RUN  ignored tests in $file; add them to tools/check.ps1" }

if ($failed) { "FAILED: $($failed -join ', ')"; exit 1 }
if ($skipped) { "Passed, but $($skipped.Count) of $($rust.Count + $ui.Count) steps were skipped." } else { 'All passed.' }
