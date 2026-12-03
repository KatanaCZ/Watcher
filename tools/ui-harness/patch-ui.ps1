$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$uiPath = Join-Path $root 'src\ui.html'
$utf8 = New-Object System.Text.UTF8Encoding $false
$ui = [System.IO.File]::ReadAllText($uiPath, $utf8)
$inject = '<script src="/tools/ui-harness/mock-ipc.js"></script>'
if ($ui -notmatch [regex]::Escape($inject)) {
    $ui = $ui -replace '<body([^>]*)>', "<body`$1>`n$inject"
}
$outDir = Join-Path $root 'target'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$out = Join-Path $outDir 'harness-ui.html'
[System.IO.File]::WriteAllText($out, $ui, $utf8)
Write-Host "Wrote $out"