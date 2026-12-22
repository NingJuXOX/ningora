#Requires -Version 7.3
# Build only. Use fresh, disjoint directories to avoid reusing a different checkout's EXE.
param(
    [ValidateSet('ningora','BatteryTray')] [string]$Project = 'ningora',
    [Parameter(Mandatory)] [string]$OutputDirectory,
    [Parameter(Mandatory)] [string]$CacheDirectory,
    [string[]]$Cases
)
$ErrorActionPreference = 'Stop'
$library = Split-Path $PSScriptRoot
$app = if ($Project -eq 'ningora') { $library } else { Join-Path (Split-Path $library) 'BatteryTray' }
$report = Join-Path ([IO.Path]::GetFullPath($OutputDirectory)) $Project
$target = Join-Path ([IO.Path]::GetFullPath($CacheDirectory)) $Project
$compact = Join-Path $PSScriptRoot 'compact.toml'
$examples = @('empty','counter','settings','checklist')
$variants = [ordered]@{ baseline = @(); compact = @('--config',$compact) }
if ($Project -eq 'ningora') {
    $variants.lean = $variants.compact + '--no-default-features'
    # Historical profile comparisons are opt-in, outside the release budgets.
    $variants.strip = @('--config','profile.release.strip="symbols"')
    $variants.z = $variants.strip + @('--config','profile.release.opt-level="z"')
    $variants.fat = $variants.z + @('--config','profile.release.lto=true')
    $variants.symbols = $variants.compact + @('--config','profile.release.strip="none"')
} else {
    $variants.nostrip = @('--config','profile.release.strip="none"')
}
$variants.s = $variants.compact + @('--config','profile.release.opt-level="s"')
$variants.thin = $variants.compact + @('--config','profile.release.lto="thin"')
$variants.units16 = $variants.compact + @('--config','profile.release.codegen-units=16')
if (!$Cases) {
    $Cases = @('baseline','compact')
    if ($Project -eq 'ningora') { $Cases += 'lean' }
}

function Build-Sample([string[]]$Names, [string[]]$Options, [string]$Log) {
    $cmd = @('build','--locked','--offline','--release','-v','--target-dir',$cache) + $Options
    $sub = 'release'
    if ($Project -eq 'ningora') {
        $sub += '/examples'
        foreach ($name in $Names) { $cmd += @('--example',$name) }
    } else {
        $cmd += @('--bin','battery-tray')
    }
    $quoted = $cmd | ForEach-Object { "'" + $_.Replace("'","''") + "'" }
    "cargo $($quoted -join ' ')" | Add-Content "$dir/command.txt"
    & cargo @cmd *> "$dir/$Log.log"
    if ($LASTEXITCODE) { Get-Content "$dir/$Log.log" -Tail 8; throw "Build failed: $case/$Log" }
    foreach ($name in $Names) {
        Copy-Item -LiteralPath "$cache/$sub/$name.exe" -Destination $dir
        "$case $name $((Get-Item -LiteralPath "$dir/$name.exe").Length)"
    }
}

Push-Location $app
try {
    $envOverrides = Get-ChildItem Env: | Where-Object Name -Match '^(RUSTFLAGS$|CARGO_(BUILD_TARGET$|BUILD_RUSTFLAGS$|ENCODED_RUSTFLAGS$|TARGET_.*_RUSTFLAGS$|PROFILE_RELEASE_))'
    if ($envOverrides) { throw "Unset build overrides: $($envOverrides.Name -join ', ')" }
    $toolchain = rustc -Vv
    if (!$IsWindows -or $toolchain -notcontains 'host: x86_64-pc-windows-gnu') {
        throw 'This measurement uses native x86_64-pc-windows-gnu.'
    }
    [void][IO.Directory]::CreateDirectory($report)
    $files = @('Cargo.lock','Cargo.toml',$compact)
    if ($Project -eq 'BatteryTray') { $files += @('build.rs','assets/app.ico',"$library/Cargo.toml") }
    $inputs = Get-FileHash -LiteralPath $files
    if ($Cases -contains 'baseline') {
        git rev-parse HEAD > "$report/revision.txt"
        git status --short > "$report/status.txt"
        cargo tree --locked --offline -e features > "$report/features.txt"
        if ($LASTEXITCODE) { throw 'Cannot resolve locked dependencies' }
        $inputs | Export-Csv "$report/inputs.csv"
        Get-Content -Encoding utf8 Cargo.toml > "$report/manifest.txt"
        $toolchain > "$report/toolchain.txt"
        cargo -Vv >> "$report/toolchain.txt"
    }
    foreach ($case in $Cases) {
        if (!$variants.Contains($case)) { throw "Unknown comparison: $case" }
        $dir = Join-Path $report $case
        $cache = Join-Path $target $case
        if ((Test-Path -LiteralPath $dir) -or (Test-Path -LiteralPath $cache)) {
            throw "Use fresh output and cache directories for $Project/$case"
        }
        [void][IO.Directory]::CreateDirectory($dir)
        if ($Project -eq 'BatteryTray') {
            Build-Sample @('battery-tray') $variants[$case] build
        } elseif ($case -eq 'lean') {
            Build-Sample @('empty','counter','settings') $variants[$case] build
            Build-Sample @('checklist') ($variants[$case] + @('--features','dialog')) checklist
        } else {
            Build-Sample $examples $variants[$case] build
        }
        if (Compare-Object $inputs (Get-FileHash -LiteralPath $files) -Property Hash,Path) {
            throw "Input changed during $case"
        }
    }
} finally {
    Pop-Location
}
