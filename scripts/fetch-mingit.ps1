# Tai MinGit (Git portable chinh thuc) vao src-tauri/mingit de dong kem app.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$url = 'https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.2/MinGit-2.56.1.2-64-bit.zip'
$sha256 = 'e9a9cad9be796c049d2bf709aadb728d85615011675b8e0c67548bda66f30d28'

$dest = Join-Path $PSScriptRoot '..\src-tauri\mingit'
$marker = Join-Path $dest '.version'
if ((Test-Path "$dest\cmd\git.exe") -and (Test-Path $marker) -and ((Get-Content $marker) -eq $sha256)) {
    Write-Host 'MinGit da co san.'
    exit 0
}

$zip = Join-Path ([IO.Path]::GetTempPath()) 'cpd-mingit.zip'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $sha256) {
    Remove-Item $zip
    throw 'SHA-256 cua MinGit khong khop. Dung build.'
}

Get-ChildItem $dest -Exclude 'README.txt' -Force | Remove-Item -Recurse -Force
Expand-Archive -Path $zip -DestinationPath $dest -Force
Remove-Item $zip

# Giong mac dinh cua bo cai Git for Windows, tranh bao "modified" hang loat vi CRLF.
& "$dest\cmd\git.exe" config --file "$dest\etc\gitconfig" core.autocrlf true
if ($LASTEXITCODE -ne 0) { throw 'Khong cau hinh duoc MinGit.' }

Set-Content -Path $marker -Value $sha256
Write-Host 'Da tai MinGit.'
