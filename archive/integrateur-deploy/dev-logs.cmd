@echo off
rem Suit les logs de la stack en direct (Ctrl+C pour quitter)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0dev-logs.ps1" %*
