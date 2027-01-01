@echo off
title Dendro, version d'essai
if not exist "%~dp0essai\Essayer.ps1" (
  echo Decompresse d'abord tout le dossier : clic droit sur le ZIP, puis Extraire tout.
  pause
  exit /b 1
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0essai\Essayer.ps1"
if errorlevel 1 pause
