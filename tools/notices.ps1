# Writes the licenses of everything that the programs are built from into one
# file. Whoever passes the programs on has to pass these texts on as well.
param([Parameter(Mandatory)][string]$Out)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$metadata = cargo metadata --format-version 1 --locked `
    --filter-platform x86_64-pc-windows-msvc `
    --manifest-path (Join-Path $root 'Cargo.toml') | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'cargo metadata failed' }
$packages = $metadata.packages |
    Where-Object { $_.id -notin $metadata.workspace_members } |
    Sort-Object name, version

$pattern = '(LICEN[SC]E|COPYING|NOTICE)'
$texts = [ordered]@{}
$bare = @()
# Texts for packages that name a license and forgot to add it.
$standard = @{}

function Read-Text([string]$path) {
    ([IO.File]::ReadAllText($path) -replace "`r`n?", "`n").Trim()
}

foreach ($package in $packages) {
    $folder = Split-Path $package.manifest_path
    $files = @(Get-ChildItem $folder -Recurse -File |
        Where-Object { $_.Name -match $pattern -and $_.Extension -notin '.rs', '.toml' })
    if (-not $files) {
        $bare += $package
        continue
    }
    foreach ($file in $files) {
        $text = Read-Text $file.FullName
        # Some packages have a link in place of the text.
        if ($text.Length -lt 200) { continue }
        $place = $file.FullName.Substring($folder.Length + 1).Replace('\', '/')
        $name = "$($package.name) $($package.version) ($place)"
        if ($texts.Contains($text)) { $texts[$text] += $name } else { $texts[$text] = @($name) }
        if ($text -match 'Apache License\s+Version 2\.0' -and $text -match 'END OF TERMS') {
            $standard['Apache-2.0'] ??= $text
        }
        if ($package.license -in 'BSL-1.0', 'MIT-0') { $standard[$package.license] ??= $text }
    }
}

$mit = @'
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
'@ -replace "`r`n?", "`n"

foreach ($package in $bare) {
    $name = "$($package.name) $($package.version)"
    $license = "$($package.license)"
    $chosen = 'Apache-2.0', 'BSL-1.0', 'MIT-0' |
        Where-Object { $license -match "(^|[ /(])$([regex]::Escape($_))($|[ /)])" } |
        Select-Object -First 1
    if ($chosen -and $standard[$chosen]) {
        $texts[$standard[$chosen]] += "$name (says $license)"
    } elseif ($license -match '(^|[ /(])MIT($|[ /)])') {
        $people = if ($package.authors) { $package.authors -join ', ' } else { "the authors of $($package.name)" }
        $texts["Copyright (c) $people`n`n$mit"] = @("$name (says $license)")
    } else {
        throw "no text for the license $license of $name"
    }
}

$line = '=' * 78
$parts = @("Licenses of the software that Warhorn is built from`n`n" +
    "$($packages.Count) packages. Where one offers a choice of licenses, all of them are here.`n" +
    'The license of Warhorn itself is in LICENSE.')
foreach ($text in $texts.Keys) {
    $parts += "$line`n$($texts[$text] -join "`n")`n$line`n`n$text"
}
[IO.File]::WriteAllText($Out, ($parts -join "`n`n") + "`n")
"$($packages.Count) packages, $($texts.Count) texts, $($bare.Count) without a file of their own"
