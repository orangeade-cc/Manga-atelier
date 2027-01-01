param([switch]$FullExport, [switch]$KeepArtifacts)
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
    # 默认保留界面截图，回收样稿副本及成稿中的大图。失败时保留现场。
    if (!$KeepArtifacts) {
        $run = Get-Item -LiteralPath $testRoot
        if ($run.LinkType -or $run.Name -notmatch '^edit-[0-9a-f]{32}$' -or
            $run.Parent.FullName -ne (Join-Path $PSScriptRoot 'target') -or $run.Parent.LinkType -or
            (Get-Item -LiteralPath $env:LAB_EDIT_TEST).LinkType) {
            throw "测试目录异常，已保留 $testRoot"
        }
        foreach ($png in Get-ChildItem -LiteralPath $env:LAB_EDIT_TEST -Recurse -File -Filter '*.png') {
            if (!$png.LinkType) { Remove-Item -LiteralPath $png.FullName }
        }
    }
    Write-Output $testRoot
} finally {Pop-Location}
