@echo off
rem Downloads the NVIDIA files DLSS Super Resolution needs (sl.interposer.dll, sl.common.dll, sl.dlss.dll,
rem nvngx_dlss.dll and their licences) from NVIDIA's own GitHub release of Streamline, into nvidia-sdk\ in
rem this folder (git-ignored), where scripts\play-scarlett.ps1 -DLSS looks for them. Run it once.
rem They are NVIDIA's files under NVIDIA's licences, saved beside them; this repository does not and may not
rem contain them. Without them the game runs as before, with its own FSR upscaling.
rem (Taken from trustno1-coder/VIctory-NVIDIA, GPL-3.0-or-later, with frame generation's files left out.)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\get-nvidia-sdks.ps1" %*
echo.
pause
