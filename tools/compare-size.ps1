#Requires -Version 7.2
# Inspect PE metadata only. Never load or launch the measured applications.
param([Parameter(Mandatory)] [string]$OutputDirectory)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $OutputDirectory).Path

# Resource data entries contain image-relative addresses. Compare the payload
# of each type/name/language, so linker section moves do not affect equality.
function Read-ResourceDirectory($pe, $image, $offset, $path, $depth) {
    if ($depth -gt 2) { throw 'Invalid PE resource directory depth' }
    $n = [BitConverter]::ToUInt16($image, $offset+12) + [int][BitConverter]::ToUInt16($image, $offset+14)
    for ($i=0; $i -lt $n; $i++) {
        $entry = $offset + 16 + 8*$i
        $id = [BitConverter]::ToInt32($image, $entry)
        if ($id -lt 0) {
            $pos = $id -band 0x7fffffff
            $len = [BitConverter]::ToUInt16($image, $pos)
            $id = [Text.Encoding]::Unicode.GetString($image, $pos+2, $len*2)
        }
        $next = [BitConverter]::ToInt32($image, $entry+4)
        if ($next -lt 0) {
            Read-ResourceDirectory $pe $image ($next -band 0x7fffffff) "$path$id/" ($depth+1)
        } else {
            $rva = [BitConverter]::ToInt32($image, $next)
            $size = [BitConverter]::ToInt32($image, $next+4)
            $bytes = $pe.GetSectionData($rva).GetContent(0,$size)
            $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([byte[]]$bytes))
            "$path$id $size $hash"
        }
    }
}

function Measure-Binary($file) {
    $pe = [Reflection.PortableExecutable.PEReader]::new($file.OpenRead())
    try {
        $headers = $pe.PEHeaders
        $resource = $headers.PEHeader.ResourceTableDirectory
        $leaves = @()
        if ($resource.Size) {
            $data = $pe.GetSectionData($resource.RelativeVirtualAddress).GetContent(0,$resource.Size)
            $leaves = @(Read-ResourceDirectory $pe ([byte[]]$data) 0 '' 0 | Sort-Object)
        }
        $sections = @{}
        foreach ($section in $headers.SectionHeaders) { $sections[$section.Name] = $section.SizeOfRawData }
        $version = $file.VersionInfo.FileVersion
        if ($headers.PEHeader.AddressOfEntryPoint -eq 0 -or !($leaves -match '^24/')) {
            throw "Missing entry point or application manifest in $file"
        }
        if ($file.BaseName -eq 'battery-tray') {
            foreach ($type in '3','14','16') {
                if (!($leaves -match "^$type/")) { throw "Missing resource type $type in $file" }
            }
            if (!$version) { throw "Version information missing from $file" }
        }
        $leaves -join [Environment]::NewLine | Set-Content ($file.FullName + '.resources.txt')
        [pscustomobject]@{
            Project = $file.Directory.Parent.Name
            Program = $file.BaseName
            Case = $file.Directory.Name
            Bytes = $file.Length
            SavedBytes = 0
            SavedPercent = 0
            TextRaw = [int]$sections['.text']
            TextVirtual = $pe.GetSectionData('.text').Length
            CoffSymbols = $headers.CoffHeader.NumberOfSymbols
            RdataRaw = [int]$sections['.rdata']
            UnwindRaw = [int]$sections['.pdata'] + [int]$sections['.xdata']
            ResourceSize = $resource.Size
            Leaves = $leaves.Count
            Version = $version
            Machine = $headers.CoffHeader.Machine
            EntryPointRVA = $headers.PEHeader.AddressOfEntryPoint
            Subsystem = $headers.PEHeader.Subsystem
            SHA256 = (Get-FileHash -LiteralPath $file.FullName).Hash
        }
    } finally {
        $pe.Dispose()
    }
}

$results = foreach ($project in 'ningora','BatteryTray') {
    if (!(Test-Path "$root/$project")) { continue }
    $baselines = @(Get-ChildItem "$root/$project/baseline/*.exe")
    if (!$baselines.Count) { throw "No baseline for $project" }
    foreach ($file in $baselines) {
        $original = Measure-Binary $file
        $original
        foreach ($case in Get-ChildItem "$root/$project" -Directory -Exclude baseline) {
            $exe = Get-Item -LiteralPath (Join-Path $case.FullName $file.Name)
            $sample = Measure-Binary $exe
            if ($sample.Machine -ne $original.Machine -or $sample.Subsystem -ne $original.Subsystem -or
                $sample.Version -ne $original.Version -or $sample.ResourceSize -ne $original.ResourceSize -or
                (Get-Content -Raw ($exe.FullName+'.resources.txt')) -cne (Get-Content -Raw ($file.FullName+'.resources.txt'))) {
                throw "Not comparable: $exe"
            }
            $sample.SavedBytes = $original.Bytes - $sample.Bytes
            $sample.SavedPercent = [math]::Round(100.0 * $sample.SavedBytes / $original.Bytes, 3)
            $sample
        }
    }
}
if (!$results) { throw "No size reports in $root" }
$results | Export-Csv "$root/results.csv"
$results | Format-Table Program,Case,Bytes,SavedBytes,SavedPercent,TextRaw,ResourceSize,Version
