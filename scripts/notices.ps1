# Requires a populated Cargo cache, e.g. after cargo build --release --locked.
# Uses only the locked Windows dependency graph and the active Rust toolchain.
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'
$manifest = Join-Path $root 'Cargo.toml'
$metadata = cargo metadata --format-version 1 --offline --locked --filter-platform $target --manifest-path $manifest
if ($LASTEXITCODE -ne 0) { throw 'Unable to resolve the locked Windows packages offline.' }
$graph = $metadata | ConvertFrom-Json
$packages = @($graph.packages | Where-Object { $_.id -notin $graph.workspace_members } | Sort-Object name, version)
if (!$packages.Count) { throw 'Empty dependency graph.' }

$sections = [System.Collections.Generic.List[string]]::new()
$sections.Add('MousePulse third-party notices')
$sections.Add("Cargo dependencies for $target, including build tools. Where a choice is available, the MIT option is used.")
foreach ($crate in $packages) {
    $folder = Split-Path -Parent $crate.manifest_path
    $title = "$($crate.name) $($crate.version)"
    $sections.Add("===== $title ($($crate.license)) =====")
    # Fail closed when a dependency introduces a license that needs review.
    $expected = switch -Exact ($crate.license) {
        'MIT'                               { 'MIT' }
        'MIT OR Apache-2.0'                 { 'MIT' }
        'Apache-2.0 OR MIT'                 { 'MIT' }
        'MIT/Apache-2.0'                    { 'MIT' }
        'Unlicense OR MIT'                  { 'MIT' }
        '(MIT OR Apache-2.0) AND Unicode-3.0' { 'MIT'; 'Unicode' }
        'Zlib'                              { 'Zlib' }
        default { throw "Review required for $title ($($crate.license))." }
    }
    $files = Get-ChildItem -LiteralPath $folder -File
    foreach ($kind in $expected) {
        $names = switch ($kind) {
            'MIT'     { 'LICENSE-MIT'; 'LICENSE'; 'LICENSE.txt' }
            'Unicode' { 'LICENSE-UNICODE' }
            'Zlib'    { 'LICENSE' }
        }
        $file = $files | Where-Object { $_.Name -in $names } | Select-Object -First 1
        if (!$file) { throw "Missing $kind text for $title." }
        $body = [System.IO.File]::ReadAllText($file.FullName)
        $marker = switch ($kind) {
            'MIT'     { 'Permission is hereby granted.*THE SOFTWARE IS PROVIDED' }
            'Unicode' { 'UNICODE LICENSE V3.*Unicode, Inc.*Permission is hereby granted' }
            'Zlib'    { 'Permission is granted to anyone.*This notice may not be removed' }
        }
        if (($body -replace '\s+', ' ') -notmatch $marker) { throw "Verify $title $kind license text." }
        $sections.Add($body.TrimEnd())
    }
    foreach ($extra in ($files | Where-Object { $_.Name -match '^(NOTICE|COPYING)(\.txt)?$' })) {
        $sections.Add([System.IO.File]::ReadAllText($extra.FullName).TrimEnd())
    }
    if ($crate.name -eq 'libsqlite3-sys') {
        $sqlite = Join-Path $folder 'sqlite3/sqlite3.c'
        $header = (Get-Content -LiteralPath $sqlite -TotalCount 60) -join [Environment]::NewLine
        $version = [regex]::Match($header, 'version ([0-9.]+)\. ').Groups[1].Value
        $notice = [regex]::Match($header, '(?s)The author disclaims copyright.*?more than you give\.').Value
        if (!$version -or !$notice) { throw 'Check the bundled SQLite source notice.' }
        $sections.Add("===== SQLite $version (bundled amalgamation) =====")
        $sections.Add(($notice -replace '\*\*\s', '').Trim())
    }
}

# The standard library is linked into the executable but absent in cargo metadata.
$sysroot = rustc --print sysroot
if ($LASTEXITCODE -ne 0) { throw 'Unable to locate the Rust toolchain.' }
$doc = Join-Path $sysroot 'share/doc/rust'
$html = [System.IO.File]::ReadAllText((Join-Path $doc 'COPYRIGHT-library.html'))
$plain = [System.Net.WebUtility]::HtmlDecode(($html -replace '<[^>]+>', ''))
if ($plain -notmatch 'Rust Standard Library') { throw 'Check the Rust standard library notices.' }
$sections.Add('===== Rust Standard Library =====')
$sections.Add([System.IO.File]::ReadAllText((Join-Path $doc 'licenses/MIT.txt')).Replace('<year> <copyright holders>', 'The Rust Project Developers').Trim())
$sections.Add(($plain -replace '(\r?\n[ \t]*){3,}', "`n`n").Trim())

$dist = Join-Path $root 'dist'
[void][System.IO.Directory]::CreateDirectory($dist)
$output = Join-Path $dist 'THIRD-PARTY.txt'
$text = ($sections -join "`n`n") -replace '\r?\n', "`r`n"
[System.IO.File]::WriteAllText($output, "$text`r`n", [System.Text.UTF8Encoding]::new($false))
Write-Output "Checked $($packages.Count) crates, bundled SQLite and Rust library notices. Wrote $output"
