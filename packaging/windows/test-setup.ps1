# Test the signed or unsigned production payload using the isolated /D path.
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '../..')
try {
    $version = (Get-Content tauri.conf.json -Raw | ConvertFrom-Json).version
    $parent = (Resolve-Path target).Path
    $destination = Join-Path $parent ("setup-smoke-" + [guid]::NewGuid().ToString('N'))
    if (Test-Path -LiteralPath $destination) { throw 'Test folder must not exist' }
    $setup = (Resolve-Path 'dist\Vanish-Windows-x64-Setup.exe').Path
    $install = Start-Process -FilePath $setup -ArgumentList "/S /D=$destination" -WindowStyle Hidden -Wait -PassThru
    if ($install.ExitCode -ne 0) { throw "Setup returned $($install.ExitCode)" }
    $resolved = (Resolve-Path -LiteralPath $destination).Path
    if ($resolved -ne $destination -or (Split-Path $resolved -Parent) -ne $parent) { throw 'Unexpected setup path' }
    foreach ($name in 'Vanish.exe','vanish-cli.exe','LICENSE.md','COMMERCIAL.md','CLA.md','README.md','THIRD-PARTY-NOTICES.txt','SHA256SUMS.txt') {
        $staged = Get-FileHash -LiteralPath "dist\Vanish-$version-windows-x64\$name"
        $installed = Get-FileHash -LiteralPath (Join-Path $resolved $name)
        if ($installed.Hash -ne $staged.Hash) { throw "Payload mismatch for $name" }
    }
    $output = & (Join-Path $resolved 'vanish-cli.exe') demo | ConvertFrom-Json
    if (!$output.demo) { throw 'Installed CLI failed' }
    $uninstaller = Join-Path $resolved 'Uninstall.exe'
    $uninstall = Start-Process -FilePath $uninstaller -ArgumentList '/S' -WindowStyle Hidden -Wait -PassThru
    if ($uninstall.ExitCode -ne 0 -or (Test-Path -LiteralPath $resolved)) { throw "Uninstall failed in $resolved" }
    Write-Output 'Setup, installed CLI, file checks and uninstall passed.'
} finally { Pop-Location }
