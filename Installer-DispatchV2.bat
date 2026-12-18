@echo off
setlocal
cd /d "%~dp0"
if not exist "DispatchV2-Tray.exe" goto missing
if not exist "dispatchv2.exe" goto missing
start "" "%~dp0DispatchV2-Tray.exe" --install
exit /b
:missing
echo Placez ce script avec DispatchV2-Tray.exe et dispatchv2.exe.
pause
exit /b 1
