# Builds the programs and packs them for a release:
# dist\warhorn-<version>-windows-x64.zip and its checksum.
#
# The build has a folder of its own, target\package, because it differs from
# the usual one: the C runtime is inside, so that players need not install it,
# and the folders of the computer that builds are left out.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Push-Location $root
try {
    $metadata = cargo metadata --format-version 1 --locked --no-deps | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'cargo metadata failed' }
    $version = ($metadata.packages | Where-Object name -eq 'warhorn').version

    $cargo = $env:CARGO_HOME ?? (Join-Path $HOME '.cargo')
    $flags = '-Ctarget-feature=+crt-static', "--remap-path-prefix=$root=warhorn", "--remap-path-prefix=$cargo=cargo"
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
    cargo build --release --locked -p warhorn -p warhorn_cli --target-dir target\package
    if ($LASTEXITCODE) { throw 'the build failed' }

    $name = "warhorn-$version-windows-x64"
    $folder = Join-Path $root "dist\$name"
    if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
    New-Item -ItemType Directory -Force $folder | Out-Null
    Copy-Item target\package\release\warhorn.exe, target\package\release\warhorn_cli.exe $folder
    Copy-Item LICENSE, CHANGELOG.md $folder
    Copy-Item docs\PLAYING.md (Join-Path $folder 'README.md')
    & (Join-Path $PSScriptRoot 'notices.ps1') -Out (Join-Path $folder 'THIRD-PARTY-LICENSES.txt')

    $zip = "$folder.zip"
    if (Test-Path $zip) { Remove-Item $zip }
    Compress-Archive $folder $zip
    $sum = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
    [IO.File]::WriteAllText("$zip.sha256", "$sum  $name.zip`n")
    "$zip, $([math]::Round((Get-Item $zip).Length / 1mb, 1)) MB, sha256 $sum"
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $null
    Pop-Location
}
