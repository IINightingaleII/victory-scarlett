@echo off
rem Starts the game with buffer-copy memory hooks (VICTORY_KNOWN_WRITES=1).
rem Reduces write-watch guards lock contention on buffer refreshes while leaving
rem texture refreshes untouched. All other settings still come from the F1 menu
rem (%LOCALAPPDATA%\victory\victory-settings.txt).
setlocal
cd /d "%~dp0"
if "%~1"=="" (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-scarlett.ps1" -KnownWrites
) else (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-scarlett.ps1" -KnownWrites -Game "%~1" %2 %3 %4 %5 %6 %7 %8 %9
)
if errorlevel 1 pause
