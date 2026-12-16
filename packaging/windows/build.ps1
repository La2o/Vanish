param([string]$MakeNSIS)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '../..')
try {
    & ./scripts/preview.ps1
    $version = (Get-Content tauri.conf.json -Raw | ConvertFrom-Json).version
    $folder = "dist\Vanish-$version-windows-x64"
    if (-not $MakeNSIS) {
        $MakeNSIS = (Get-Command makensis.exe -ErrorAction SilentlyContinue).Source
        if (-not $MakeNSIS) {
            $url = 'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip'
            $hash = 'BA63DFFC4410EE89193E1CB5A41989991BD77C61068DA17E3156D136B7B0B3D8'
            New-Item -Type Directory -Force -Path artifacts | Out-Null
            if (-not (Test-Path -LiteralPath artifacts/nsis.zip)) {
                Invoke-WebRequest -Uri $url -OutFile artifacts/nsis.zip
            }
            if ((Get-FileHash artifacts/nsis.zip).Hash -ne $hash) { throw 'NSIS compiler checksum mismatch' }
            Expand-Archive -LiteralPath artifacts/nsis.zip -DestinationPath artifacts/nsis-tools -Force
            $MakeNSIS = 'artifacts\nsis-tools\nsis-3.13\makensis.exe'
        }
    }
    & $MakeNSIS /V2 /WX "/DVERSION=$version" packaging/windows/setup.nsi
    if ($LASTEXITCODE) { throw 'Installer compilation failed' }
    $names = 'Vanish.exe','vanish-cli.exe','LICENSE.md','COMMERCIAL.md','CLA.md','README.md','THIRD-PARTY-NOTICES.txt','SHA256SUMS.txt'
    $zip = 'dist\Vanish-Windows-x64.zip'
    Compress-Archive -LiteralPath ($names | ForEach-Object { Join-Path $folder $_ }) -DestinationPath $zip -Force
    Get-Item -LiteralPath $zip,'dist\Vanish-Windows-x64-Setup.exe' |
        ForEach-Object { "$((Get-FileHash $_.FullName).Hash.ToLowerInvariant())  $($_.Name)" } |
        Set-Content 'dist\SHA256SUMS.txt' -Encoding ascii
    Get-Content 'dist\SHA256SUMS.txt'
} finally { Pop-Location }
