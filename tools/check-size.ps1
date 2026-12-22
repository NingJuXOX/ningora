#Requires -Version 7.3
# Re-read the binaries, then apply only the budgets measured for this build matrix.
param(
    [Parameter(Mandatory)] [string]$OutputDirectory,
    [string]$LimitsFile = (Join-Path $PSScriptRoot 'size-limits.csv')
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $OutputDirectory).Path
& "$PSScriptRoot/compare-size.ps1" -OutputDirectory $root | Out-Null
$samples = Import-Csv -LiteralPath "$root/results.csv"
$limits = Import-Csv -LiteralPath $LimitsFile
$checked = foreach ($project in 'ningora','BatteryTray') {
    if (!(Test-Path -LiteralPath "$root/$project")) { continue }
    $toolchain = Get-Content -LiteralPath "$root/$project/toolchain.txt"
    $rules = @($limits | Where-Object Project -eq $project)
    $actual = @($samples | Where-Object Project -eq $project)
    if (!$rules.Count -or (Compare-Object $rules $actual -Property Program,Case)) {
        throw "Missing or unexpected $project program/configuration. Use a clean release report."
    }
    foreach ($rule in $rules) {
        $case = $rule.Case
        $name = $rule.Program
        $sample = @($actual | Where-Object { $_.Case -eq $case -and $_.Program -eq $name })
        if ($sample.Count -ne 1 -or $sample[0].Machine -ne 'Amd64' -or
            $toolchain -notcontains "host: $($rule.Target)" -or
            $toolchain[0] -ne $rule.Rustc) {
            throw "Incompatible target/toolchain or duplicate sample for $project/$case/$name"
        }
        $log = if ($case -eq 'lean' -and $name -eq 'checklist') { 'checklist' } else { 'build' }
        $lines = Get-Content -LiteralPath "$root/$project/$case/$log.log"
        $crate = $name.Replace('-','_')
        $exe = @($lines -match "rustc\.exe --crate-name $crate .*--crate-type bin ")
        $lib = @($lines -match 'rustc\.exe --crate-name ningora .*--crate-type lib ')
        if ($exe.Count -ne 1 -or $lib.Count -ne 1 -or
            ($exe + $lib) -match 'panic=abort| --target ') {
            throw "Expected fresh native builds with unwinding for $project/$case/$name"
        }
        $features = [regex]::Matches($lib[0].Replace('\',''), '--cfg "feature="([^"]+)""') |
            ForEach-Object { $_.Groups[1].Value } | Sort-Object
        $enabled = if ($features) { $features -join '+' } else { 'none' }
        $kind = if ($exe[0] -match ' -C opt-level=z -C lto -C codegen-units=1 ' -and
                    $exe[0] -match ' -C strip=symbols ' -and $sample[0].CoffSymbols -eq '0') {
            'compact'
        } elseif ($exe[0] -match ' -C opt-level=3 ' -and $exe[0] -match ' -C strip=debuginfo ' -and
                  $exe[0] -notmatch ' -C (lto|codegen-units)') {
            'ordinary'
        } else { 'unknown' }
        if ($enabled -ne $rule.Features -or $kind -ne $rule.Profile) {
            throw "Profile or features differ for $project/$case/$name ($kind, $enabled)"
        }
        $bytes = [long]$sample[0].Bytes
        $limit = [long]$rule.MaxBytes
        [pscustomobject]@{
            Project=$project; Case=$case; Program=$name; Profile=$kind; Features=$enabled
            Bytes=$bytes; MaxBytes=$limit; Pass=($bytes -le $limit)
        }
    }
}
$checked | Export-Csv "$root/check.csv"
$checked | Format-Table -AutoSize
$failed = @($checked | Where-Object { !$_.Pass })
if ($failed.Count) {
    $first = $failed[0]
    throw "EXE budget exceeded: $($first.Project)/$($first.Case)/$($first.Program) $($first.Bytes) > $($first.MaxBytes) bytes ($($failed.Count) failures)"
}
