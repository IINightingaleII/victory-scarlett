@echo off
rem Series S mode (--console series-s), Ray Tracing ON (BVH builder enabled), NVIDIA DLSS Super Resolution (quality) in place of the game's FSR.
rem Needs NVIDIA's DLSS files once: run Get-NVIDIA-DLSS.cmd first. Without them the game's own FSR upscales.
rem Another DLSS mode: scripts\play-scarlett.ps1 -Console series-s -RayTracing -DLSS dlaa (or balanced, performance, ...).
rem Drag your dump's folder onto this file the first time; it is remembered in game-folder.txt.
setlocal
cd /d "%~dp0"
if "%~1"=="" (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-scarlett.ps1" -Console series-s -RayTracing -DLSS quality
) else (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-scarlett.ps1" -Console series-s -RayTracing -DLSS quality -Game "%~1" %2 %3 %4 %5 %6 %7 %8 %9
)
if errorlevel 1 pause
