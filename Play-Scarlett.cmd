@echo off
rem Starts the game. Settings come from the F1 menu, saved to
rem %LOCALAPPDATA%\victory\victory-settings.txt. With no saved file, this is
rem Series S, ray tracing off, DLSS off (the script's defaults).
rem Drag your dump's folder (the one with game_scarlett_master.exe) onto this
rem file the first time; it is remembered in game-folder.txt, so a double-click
rem is enough afterwards. Other options: see the top of scripts\play-scarlett.ps1
rem (for example -Console series-x, -RayTracing, -NoRayTracing, -DLSS quality).
rem The older Play-Scarlett-*.cmd shortcuts now live in scripts\dev\.
setlocal
cd /d "%~dp0"
if "%~1"=="" (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-scarlett.ps1"
) else (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-scarlett.ps1" -Game "%~1" %2 %3 %4 %5 %6 %7 %8 %9
)
if errorlevel 1 pause