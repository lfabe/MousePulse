[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    # Rust can embed absolute source paths in panic messages even with symbols
    # stripped. Map local paths before compiling the application and its crates.
    $previous = $env:CARGO_ENCODED_RUSTFLAGS
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $flags = if ($previous) {
        $previous.Split([char]31)
    } elseif ($env:RUSTFLAGS) {
        $env:RUSTFLAGS -split '\s+'
    } else {
        # CARGO_ENCODED_RUSTFLAGS takes precedence over .cargo/config.toml.
        @('-C', 'target-feature=+crt-static')
    }
    try {
        $env:CARGO_ENCODED_RUSTFLAGS = (@($flags) + @(
            "--remap-path-prefix=$HOME=/profile"
            "--remap-path-prefix=$cargoHome=/cargo"
            "--remap-path-prefix=$root=/mousepulse"
        )) -join [char]31
        cargo build --release --locked
        if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
    } finally { $env:CARGO_ENCODED_RUSTFLAGS = $previous }
    & "$PSScriptRoot/notices.ps1"
    # An identical portable build may already be running in the notification area.
    $source = 'target/release/mousepulse.exe'
    $binary = 'dist/MousePulse.exe'
    if (!(Test-Path -LiteralPath $binary) -or (Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $binary).Hash) {
        Copy-Item -LiteralPath $source -Destination $binary
    }
    $docs = 'README.md','README.ru.md','LICENSE'
    foreach ($file in $docs) { Copy-Item -LiteralPath $file -Destination 'dist' }
    # Include only the images used by the localized guides.
    $previews = @('mousepulse.png','verification.md')
    foreach ($lang in 'en','ru') {
        $images = foreach ($name in 'panel-dark','panel-light','tooltip','on-click','on-hover') {
            "screenshots/$lang/$name.png"
        }
        $guide = if ($lang -eq 'en') { 'README.md' } else { 'README.ru.md' }
        $references = [regex]::Matches((Get-Content -Raw -LiteralPath $guide), 'src="docs/([^"]+)"')
        $paths = @($references | ForEach-Object { $_.Groups[1].Value })
        $expected = @('mousepulse.png') + $images
        if (Compare-Object -CaseSensitive -ReferenceObject $expected -DifferenceObject $paths) {
            throw "Check the screenshot language and paths in $guide"
        }
        $previews += $images
    }
    foreach ($file in $previews) {
        $destination = Join-Path $root "dist/docs/$file"
        [void][IO.Directory]::CreateDirectory((Split-Path -Parent $destination))
        Copy-Item -LiteralPath "docs/$file" -Destination $destination
    }
    & "$root/installer/build.ps1"
    $files = @('MousePulse.exe','THIRD-PARTY.txt') + $docs + @($previews | ForEach-Object { "docs/$_" })
    $zip = 'dist/MousePulse-portable-x64.zip'
    $archive = [IO.Compression.ZipFile]::Open((Join-Path $root "$zip.tmp-$PID"), 'Create')
    try {
        foreach ($file in $files) {
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, (Join-Path $root "dist/$file"), $file)
        }
    } finally { $archive.Dispose() }
    Move-Item -LiteralPath "$zip.tmp-$PID" -Destination $zip -Force
    $archive = [IO.Compression.ZipFile]::OpenRead((Resolve-Path $zip))
    try {
        if ($archive.Entries.Count -ne $files.Count) { throw 'Unexpected ZIP content' }
        foreach ($required in $files) {
            if (!$archive.GetEntry($required)) { throw "Missing ZIP entry $required" }
        }
        $stream = $archive.GetEntry('MousePulse.exe').Open()
        try {
            $digest = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($stream))
            if ($digest -ne (Get-FileHash -LiteralPath 'dist/MousePulse.exe').Hash) { throw 'Portable payload mismatch' }
        } finally { $stream.Dispose() }
    } finally { $archive.Dispose() }
    $hashes = foreach ($name in 'MousePulse.exe','MousePulse-portable-x64.zip','MousePulse-Setup.exe') {
        $file = Get-Item -LiteralPath "dist/$name"
        if ($file.Length -lt 100KB) { throw "Unexpected size of $name" }
        $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
        "$($hash.ToLowerInvariant())  $name"
    }
    Set-Content -LiteralPath 'dist/SHA256SUMS.txt' -Value $hashes -Encoding ascii
    $hashes
} finally { Pop-Location }
