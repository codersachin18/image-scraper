@echo off
setlocal EnableExtensions
cd /d "%~dp0"
if errorlevel 1 goto setup_failed

echo.
echo  Image Scraper - first-run setup
echo  --------------------------------

where cargo >nul 2>nul
if errorlevel 1 goto install_rust
goto rust_ready

:install_rust
echo Rust and Cargo are required to build this app.
choice /C YN /M "Download and install Rust from rust-lang.org now"
if errorlevel 2 goto rust_missing

set "RUSTUP_INSTALLER=%TEMP%\rustup-init-img-scrapper.exe"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$ProgressPreference='SilentlyContinue'; Invoke-WebRequest -Uri 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe' -OutFile '%RUSTUP_INSTALLER%'"
if errorlevel 1 goto rust_install_failed

"%RUSTUP_INSTALLER%" -y
if errorlevel 1 goto rust_install_failed
del "%RUSTUP_INSTALLER%" >nul 2>nul
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo >nul 2>nul
if errorlevel 1 goto rust_install_failed

:rust_ready
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
set "MSYS2_BIN=C:\msys64\mingw64\bin"
if exist "%MSYS2_BIN%\dlltool.exe" set "PATH=%MSYS2_BIN%;%PATH%"

call :load_vs_environment
for /f "tokens=2" %%H in ('rustc -vV ^| findstr /B /C:"host:"') do set "RUST_HOST=%%H"

if /I "%RUST_HOST%"=="x86_64-pc-windows-gnu" (
    where gcc >nul 2>nul
    if errorlevel 1 goto linker_missing
    where dlltool >nul 2>nul
    if errorlevel 1 goto linker_missing
) else (
    where cl >nul 2>nul
    if errorlevel 1 goto install_build_tools
)

echo.
echo Building the app and downloading Rust dependencies...
cargo build --release
if errorlevel 1 goto build_failed

set "APP_EXE=%CD%\target\release\img-scrapper.exe"
set "APP_ICON=%CD%\assets\image-scraper.ico"
if not exist "%APP_EXE%" goto build_failed

echo.
echo Creating a desktop shortcut...
powershell -NoProfile -ExecutionPolicy Bypass -Command "$exe='%APP_EXE%'; $icon='%APP_ICON%'; $desktop=[Environment]::GetFolderPath('Desktop'); $name='Image Scraper'; $shortcutPath=Join-Path $desktop ($name+'.lnk'); $suffix=2; $ws=New-Object -ComObject WScript.Shell; while (Test-Path $shortcutPath) { $existing=$ws.CreateShortcut($shortcutPath); if ($existing.TargetPath -ieq $exe) { break }; $shortcutPath=Join-Path $desktop ($name+' ('+$suffix+').lnk'); $suffix++ }; $shortcut=$ws.CreateShortcut($shortcutPath); $shortcut.TargetPath=$exe; $shortcut.WorkingDirectory=Split-Path $exe; $shortcut.IconLocation=$icon+',0'; $shortcut.Description='Launch Image Scraper'; $shortcut.Save(); Write-Output $shortcutPath"
if errorlevel 1 goto shortcut_failed

echo.
echo Setup complete. Starting Image Scraper...
start "" "%APP_EXE%"
exit /b 0

:load_vs_environment
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
if not exist "%VSWHERE%" exit /b 0
for /f "usebackq tokens=*" %%I in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VSINSTALL=%%I"
if not defined VSINSTALL exit /b 0
if not exist "%VSINSTALL%\Common7\Tools\VsDevCmd.bat" exit /b 0
call "%VSINSTALL%\Common7\Tools\VsDevCmd.bat" -arch=x64 -host_arch=x64 >nul
exit /b 0

:install_build_tools
echo Visual Studio C++ Build Tools were not found.
where winget >nul 2>nul
if errorlevel 1 goto build_tools_missing
echo The C++ workload may require several GB of disk space.
choice /C YN /M "Install Visual Studio C++ Build Tools using winget"
if errorlevel 2 goto build_tools_missing
winget install --id Microsoft.VisualStudio.2022.BuildTools --exact --accept-source-agreements --accept-package-agreements --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
if errorlevel 1 goto build_tools_missing
call :load_vs_environment
where cl >nul 2>nul
if errorlevel 1 goto build_tools_missing
goto rust_ready

:rust_missing
echo Install Rust from https://www.rust-lang.org/tools/install, then run this file again.
pause
exit /b 1

:rust_install_failed
echo Rust installation did not complete. Install it from https://www.rust-lang.org/tools/install and retry.
pause
exit /b 1

:linker_missing
echo A compatible GNU linker was not found. Install MSYS2 MinGW64 or use the MSVC Rust toolchain with Visual Studio C++ Build Tools.
echo See the setup notes in README.md.
pause
exit /b 1

:build_tools_missing
echo Install Visual Studio Build Tools with the "Desktop development with C++" workload, then run this file again.
pause
exit /b 1

:build_failed
echo The app build failed. Review the Cargo output above and check README.md for prerequisites.
pause
exit /b 1

:shortcut_failed
echo The app built, but the desktop shortcut could not be created.
echo You can start it directly from "%APP_EXE%".
pause
start "" "%APP_EXE%"
exit /b 0

:setup_failed
echo Could not open the project folder.
pause
exit /b 1
