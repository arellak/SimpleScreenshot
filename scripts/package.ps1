# Run from a Windows checkout with the x64 MSVC Rust toolchain.
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $hostLine = rustc -vV | Select-String -Pattern '^host: x86_64-pc-windows-msvc$'
    if (-not $hostLine) { throw 'Use the x86_64-pc-windows-msvc Rust toolchain.' }
    cargo build --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
    $metadata = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read dependency metadata.' }
    $version = ($metadata.packages | Where-Object name -EQ 'simple-screenshot').version
    $target = $metadata.target_directory
    $exe = Join-Path $target 'release/simple-screenshot.exe'
    $output = Join-Path $target "SimpleScreenshot-$version-windows-x64.zip"

    # Include the terms distributed with each crate. Keep local cache paths
    # and build artifacts out of both the notices and the source archive.
    $notices = [System.Text.StringBuilder]::new()
    foreach ($crate in $metadata.packages | Where-Object source -Like 'registry+*') {
        $root = Split-Path -Parent $crate.manifest_path
        [void]$notices.AppendLine("$($crate.name) $($crate.version)    $($crate.license)")
        [void]$notices.AppendLine("https://crates.io/crates/$($crate.name)/$($crate.version)")
        foreach ($notice in Get-ChildItem -LiteralPath $root -File | Where-Object Name -Match '^(license|copying|notice|copyright|unlicense)') {
            [void]$notices.AppendLine($notice.Name)
            [void]$notices.AppendLine([System.IO.File]::ReadAllText($notice.FullName))
        }
        [void]$notices.AppendLine(('=' * 72))
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $file = [System.IO.File]::Create($output)
    try {
        $archive = [System.IO.Compression.ZipArchive]::new($file,[System.IO.Compression.ZipArchiveMode]::Create)
        try {
            function Add-ScreenshotPackageFile([string]$path, [string]$entry) {
                $absolute = (Resolve-Path -LiteralPath $path).Path
                [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive,$absolute,$entry)
            }
            Add-ScreenshotPackageFile $exe 'simple-screenshot.exe'
            foreach ($path in @('README.md','LICENSE','docs/benchmarks.svg','docs/panel.png','docs/panel-light.png','docs/shortcut-record.png','docs/magnifier.png','docs/selection.png','docs/editor.png','docs/settings.png','docs/statistics.png','docs/about.png')) {
                Add-ScreenshotPackageFile $path $path
            }
            foreach ($path in @('Cargo.toml','Cargo.lock','app.rc','build.rs','.cargo/config.toml','LICENSE')) {
                Add-ScreenshotPackageFile $path "source/$path"
            }
            foreach ($module in Get-ChildItem -LiteralPath 'src','tests' -Recurse -Filter '*.rs' -File) {
                $path = $module.FullName.Substring((Get-Location).Path.Length + 1).Replace('\','/')
                Add-ScreenshotPackageFile $path "source/$path"
            }
            $writer = [System.IO.StreamWriter]::new($archive.CreateEntry('THIRD-PARTY-NOTICES.txt').Open())
            try { $writer.Write($notices.ToString()) } finally { $writer.Dispose() }
        } finally { $archive.Dispose() }
    } finally { $file.Dispose() }
    Get-FileHash -LiteralPath $output -Algorithm SHA256
} finally {
    Pop-Location
}
