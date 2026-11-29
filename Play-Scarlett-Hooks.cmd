@echo off
rem Starts the game with full memory hooks (-Hooks: VICTORY_GPU_ONLY=1 and
rem VICTORY_KNOWN_WRITES=1). Fastest CPU write-watch overhead; a few small
rem textures may briefly show stale contents while streaming. All other settings
rem still come from the F1 menu (%LOCALAPPDATA%\victory\victory-settings.txt).
setlocal
cd /d "%~dp0"
if "%~1"=="" (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-scarlett.ps1" -Hooks
) else (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-scarlett.ps1" -Hooks -Game "%~1" %2 %3 %4 %5 %6 %7 %8 %9
)
if errorlevel 1 pause
