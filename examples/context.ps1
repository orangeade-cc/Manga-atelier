$ctx = manga context | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw '未找到原生编辑窗口' }
$ctx.page.title
$ctx.selected_id
manga context --session $ctx.session --candidates
