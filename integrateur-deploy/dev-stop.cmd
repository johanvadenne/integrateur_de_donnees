@echo off
rem Arrete moteur + API + frontend (PostgreSQL reste actif)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0dev-start.ps1" -Stop
pause
