@echo off
rem Manual CodeRun installer/updater for the portable Windows ZIP.
rem The editor also runs install-coderun.ps1 automatically on first launch.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install-coderun.ps1" %*
exit /b %ERRORLEVEL%
