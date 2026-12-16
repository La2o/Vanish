$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $target = 'x86_64-pc-windows-msvc'
    cargo build --locked --release --target $target
    if ($LASTEXITCODE) { throw 'Build failed' }
    $dest = 'dist\Vanish-0.3.0-windows-x64'
    New-Item -Type Directory -Path $dest -Force | Out-Null
    Copy-Item -LiteralPath "target\$target\release\vanish.exe" -Destination "$dest\Vanish.exe"
    Copy-Item -LiteralPath "target\$target\release\vanish-cli.exe" -Destination $dest
    Copy-Item -LiteralPath LICENSE.md,COMMERCIAL.md,CLA.md,README.md -Destination $dest
    python scripts/notices.py "$dest\THIRD-PARTY-NOTICES.txt"
    if ($LASTEXITCODE) { throw 'Notice generation failed' }
    $files = 'Vanish.exe','vanish-cli.exe','LICENSE.md','COMMERCIAL.md','CLA.md','README.md','THIRD-PARTY-NOTICES.txt'
    Get-Item -LiteralPath ($files | ForEach-Object { Join-Path $dest $_ }) |
        ForEach-Object { "$((Get-FileHash $_.FullName).Hash.ToLowerInvariant())  $($_.Name)" } |
        Set-Content "$dest\SHA256SUMS.txt" -Encoding ascii
    Write-Output (Resolve-Path $dest).Path
} finally { Pop-Location }
