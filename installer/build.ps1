[CmdletBinding()]
param(
    [string]$Dist = (Join-Path $PSScriptRoot '..\dist')
)

$ErrorActionPreference = 'Stop'
$Dist = (Resolve-Path -LiteralPath $Dist).Path
foreach ($name in 'MousePulse.exe', 'LICENSE', 'THIRD-PARTY.txt') {
    if (-not (Test-Path -LiteralPath (Join-Path $Dist $name) -PathType Leaf)) {
        throw "Missing $Dist\$name"
    }
}

$manifest = Join-Path $PSScriptRoot '..\Cargo.toml'
$line = Select-String -LiteralPath $manifest -Pattern '^version\s*=\s*"(\d+\.\d+\.\d+)"' | Select-Object -First 1
if (-not $line) {
    throw "Expected a numeric release version in $manifest"
}
$version = $line.Matches[0].Groups[1].Value

# Portable NSIS mirrored by tauri-apps/binary-releases. Use only the command-line
# compiler from this pinned archive. No registry changes or tool installation.
$target = Join-Path $PSScriptRoot '..\target'
$null = New-Item -Path $target -ItemType Directory -Force
$zip = Join-Path $target 'nsis-3.13.zip'
$url = 'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip'
$expected = 'BA63DFFC4410EE89193E1CB5A41989991BD77C61068DA17E3156D136B7B0B3D8'
if (-not (Test-Path -LiteralPath $zip -PathType Leaf)) {
    Invoke-WebRequest -Uri $url -OutFile $zip
}
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash -ne $expected) {
    throw "Unexpected SHA-256 in $zip. Replace it with the official archive before retrying."
}
Expand-Archive -LiteralPath $zip -DestinationPath $target -Force
$compiler = Join-Path $target 'nsis-3.13\Bin\makensis.exe'
$source = Join-Path $PSScriptRoot 'MousePulse.nsi'
& $compiler /NOCONFIG /WX /V3 /INPUTCHARSET UTF8 "/DDIST=$Dist" "/DAPPVERSION=$version" $source
if ($LASTEXITCODE -ne 0) {
    throw "makensis returned $LASTEXITCODE"
}
Get-Item -LiteralPath (Join-Path $Dist 'MousePulse-Setup.exe')
