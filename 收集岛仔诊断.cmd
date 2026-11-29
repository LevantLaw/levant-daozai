@echo off
setlocal
chcp 65001 >nul
set "exe=%~dp0target\x86_64-pc-windows-msvc\release\daozai.exe"
if not exist "%exe%" set "exe=D:\Program Files\Daozai\daozai.exe"
"%exe%" --collect-diagnostics
if errorlevel 1 echo 诊断收集失败，请将此窗口截图发给开发者。
pause
