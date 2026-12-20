@echo off
title Seetun job runner
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0job-runner.ps1"
pause
