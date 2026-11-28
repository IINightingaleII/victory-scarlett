@echo off
rem Series S mode (--console series-s), Ray Tracing ON (BVH builder enabled, lower Series S resolution/budgets).
rem Launchers: Play-Scarlett.cmd | Play-Scarlett-RT.cmd | Play-Scarlett-SeriesS.cmd | Play-Scarlett-SeriesS-RT.cmd
rem Drag your dump's folder (the one with game_scarlett_master.exe) onto this file the first time;
rem it is remembered in game-folder.txt, so a double-click is enough afterwards.
rem Other options: see the top of scripts\play-scarlett.ps1 (for example -Hooks, -AutoStart).
setlocal
cd /d "%~dp0"
if "%~1"=="" (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-scarlett.ps1" -Console series-s -RayTracing
) else (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-scarlett.ps1" -Console series-s -RayTracing -Game "%~1" %2 %3 %4 %5 %6 %7 %8 %9
)
if errorlevel 1 pause
