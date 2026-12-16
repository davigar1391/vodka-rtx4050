#requires -Version 5.1
# DXC 1.8.2502.11 produces the release shader hashes checked by v072_cache_compat.
$ErrorActionPreference = 'Stop'
$version = '10.0.26100.7175'
$url = "https://api.nuget.org/v3-flatcontainer/microsoft.windows.sdk.cpp/$version/microsoft.windows.sdk.cpp.$version.nupkg"
$sha512 = '16NfM6svD+9ogOfL9QzGJf6f18T6rHRfPVKSnFuRLk7LwXbdC68ydNWdhJJZjTPxpP1zpyMN5tFwFJ39cMHGxQ=='
$dir = Join-Path $env:RUNNER_TEMP ("vodka-dxc-" + [guid]::NewGuid())
$null = New-Item -ItemType Directory -Path $dir
$archive = Join-Path $dir 'sdk.nupkg'
curl.exe --fail --silent --show-error --retry 3 --output $archive $url
if ($LASTEXITCODE -ne 0) { throw 'DXC package download failed.' }
$expected = [BitConverter]::ToString([Convert]::FromBase64String($sha512)).Replace('-', '')
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA512).Hash -ne $expected) {
    throw 'Unexpected Windows SDK package digest.'
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($archive)
try {
    foreach ($name in 'dxc.exe', 'dxcompiler.dll', 'dxil.dll') {
        $entry = $zip.GetEntry("c/bin/10.0.26100.0/x64/$name")
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $dir $name))
    }
} finally {
    $zip.Dispose()
    Remove-Item -LiteralPath $archive
}
Join-Path $dir 'dxc.exe'
