@echo off
rem Same as Play-Scarlett.cmd, but starts the title in Series S mode (--console series-s).
rem Drag your dump's folder (the one with game_scarlett_master.exe) onto this file the first time;
rem it is remembered in game-folder.txt, so a double-click is enough afterwards.
rem Other options: see the top of scripts\play-scarlett.ps1 (for example -RayTracing, -Hooks, -AutoStart).
rem Session logs (stdout+stderr) go to logs\run-series-x- or logs\run-series-s- plus a date-time, unless you pass -NoLog.
setlocal
cd /d "%~dp0"
if "%~1"=="" (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-scarlett.ps1" -Console series-s
) else (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-scarlett.ps1" -Console series-s -Game "%~1" %2 %3 %4 %5 %6 %7 %8 %9
)
if errorlevel 1 pause
