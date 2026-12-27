@echo off
setlocal EnableExtensions DisableDelayedExpansion
pushd "%~dp0" || exit /b 1
call :build
set "result=%errorlevel%"
popd
exit /b %result%

:build
where rustc >nul 2>&1 || goto :missing_rust
where cargo >nul 2>&1 || goto :missing_rust
set "host="
for /f "tokens=1,2" %%A in ('rustc -vV') do if "%%A"=="host:" set "host=%%B"
set "output="
if "%host%"=="x86_64-pc-windows-msvc" set "output=Goida_AI_Unlocker_Windows.exe"
if "%host%"=="aarch64-pc-windows-msvc" set "output=Goida_AI_Unlocker_Windows_ARM64.exe"
if not defined output (
    echo Unsupported Rust toolchain: %host%. Use Windows MSVC x64 or ARM64. 1>&2
    exit /b 1
)

set "CARGO_BUILD_TARGET="
cargo build --release --locked --target-dir target
if errorlevel 1 exit /b %errorlevel%
if not exist "dist\" mkdir "dist" || exit /b 1
copy /y "target\release\goida-ai-unlocker.exe" "dist\%output%" >nul || exit /b 1
echo Built dist\%output%
exit /b 0

:missing_rust
echo Rust and Cargo are required. Install the MSVC toolchain from https://rustup.rs/ 1>&2
exit /b 1
