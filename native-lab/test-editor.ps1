param([switch]$FullExport)
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
    $testRoot=Join-Path $PSScriptRoot "target/edit-$([guid]::NewGuid().ToString('N'))"
    New-Item -ItemType Directory -Path $testRoot | Out-Null
    $env:LAB_EDIT_TEST=Join-Path $testRoot "edit-sample"
    Copy-Item sample $env:LAB_EDIT_TEST -Recurse
    $env:MANGA_SESSION_DIR=Join-Path $env:TEMP ("ma-"+[guid]::NewGuid().ToString("N").Substring(0,12))
    $env:LAB_CLI=(Resolve-Path ../target/release/manga.exe).Path
    $env:ATELIER_LAB_SNAPSHOT=Join-Path $testRoot 'editor.png'
    $env:LAB_FULL_EXPORT=if($FullExport){'1'}else{$null}
    cargo test --manifest-path cpu/Cargo.toml --bin atelier-editor --release --locked -- --nocapture
    if($LASTEXITCODE){throw "编辑器回归失败"}
    Write-Output $testRoot
} finally {Pop-Location}
