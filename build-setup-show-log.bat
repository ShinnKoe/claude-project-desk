@echo off

rem --- Ghi log: chay lai chinh file nay, vua in ra man hinh vua ghi vao build-logs\ ---
if defined CPD_LOGGING goto :main
set "CPD_LOGGING=1"
set CPD_SELF="%~f0"
set "FORCE_COLOR=0"
set "NO_COLOR=1"
set "CARGO_TERM_COLOR=never"
powershell -NoProfile -ExecutionPolicy Bypass -Command "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $dir = Join-Path (Split-Path $env:CPD_SELF.Trim([char]34)) 'build-logs'; New-Item -ItemType Directory -Force -Path $dir | Out-Null; $log = Join-Path $dir ('build-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.log'); & $env:ComSpec /d /c 'call %%CPD_SELF%% 2>&1' | ForEach-Object { Write-Host $_; Add-Content -LiteralPath $log -Value $_ -Encoding UTF8 }; $code = $LASTEXITCODE; Write-Host ''; Write-Host ('Log: ' + $log); exit $code"
set "CPD_EXIT=%ERRORLEVEL%"
pause
exit /b %CPD_EXIT%

:main
setlocal EnableExtensions EnableDelayedExpansion
rem ===========================================================================
rem  Claude Project Desk - build installer (Windows x64)
rem  Yeu cau: Node.js 20+, Rust stable (MSVC), Visual Studio Build Tools (Desktop C++),
rem           WebView2 Runtime (chi can de chay thu - installer da kem bootstrapper).
rem  Ket qua: release\Claude-Project-Desk-<version>-setup.exe
rem           release\Claude-Project-Desk-<version>-portable.exe
rem ===========================================================================
cd /d "%~dp0"

set "APP_NAME=Claude Project Desk"
set "VERSION=0.2.7-beta.1"

echo.
echo === %APP_NAME% v%VERSION% - build installer ===
echo.

where node >nul 2>nul
if errorlevel 1 (
  echo [LOI] Khong tim thay Node.js. Cai dat Node.js 20+ tu https://nodejs.org/ roi chay lai.
  exit /b 1
)
where npm >nul 2>nul
if errorlevel 1 (
  echo [LOI] Khong tim thay npm. Cai dat Node.js 20+ tu https://nodejs.org/ roi chay lai.
  exit /b 1
)
where cargo >nul 2>nul
if errorlevel 1 (
  echo [LOI] Khong tim thay cargo/rustc. Cai Rust stable tu https://rustup.rs/ va mo terminal moi.
  exit /b 1
)

if not exist "node_modules" (
  echo [1/4] Cai dependencies frontend ^(npm ci^)...
  call npm ci
  if errorlevel 1 goto :failed
) else (
  echo [1/4] node_modules da co - bo qua npm ci.
)

echo --- Phien ban cong cu ---
ver
call node -v
call npm -v
cargo -V
rustc -V

echo [2/4] Chay unit test frontend ^(vitest^)...
call npm test
if errorlevel 1 goto :failed

echo [3/4] Chay unit test backend ^(cargo test^)...
call cargo test --manifest-path src-tauri\Cargo.toml
if errorlevel 1 goto :failed

echo [4/4] Build app + bo cai NSIS ^(npm run tauri build^)...
call npm run tauri build
if errorlevel 1 goto :failed

if not exist "release" mkdir "release"

set "PORTABLE=src-tauri\target\release\claude-project-desk.exe"
if not exist "%PORTABLE%" (
  echo [LOI] Khong tim thay %PORTABLE%
  exit /b 1
)
copy /Y "%PORTABLE%" "release\Claude-Project-Desk-%VERSION%-portable.exe" >nul

set "SETUP="
for %%F in ("src-tauri\target\release\bundle\nsis\*-setup.exe") do set "SETUP=%%~fF"
if not defined SETUP (
  echo [LOI] Khong tim thay installer NSIS trong src-tauri\target\release\bundle\nsis\
  exit /b 1
)
copy /Y "!SETUP!" "release\Claude-Project-Desk-%VERSION%-setup.exe" >nul

echo.
echo === HOAN THANH ===
echo   Installer: release\Claude-Project-Desk-%VERSION%-setup.exe
echo   Portable : release\Claude-Project-Desk-%VERSION%-portable.exe
echo.
echo Cai dat bang cach chay file setup.exe (cai cho tung user, khong can quyen admin).
exit /b 0

:failed
echo.
echo [LOI] Build that bai. Xem log phia tren de biet chi tiet.
exit /b 1
