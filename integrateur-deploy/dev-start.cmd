@echo off
rem Demarre la stack complete (PostgreSQL, moteur, API, frontend)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0dev-start.ps1" %*
pause
