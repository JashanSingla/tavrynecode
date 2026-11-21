@echo off
rem Tavryne Code command-line launcher.
rem
rem This file is installed as <install>\bin\tavrynecode.cmd by the Inno Setup
rem installer and shipped at the root of the portable ZIP. It forwards every
rem argument to tavryne.exe without putting the whole application directory on
rem PATH.
setlocal

set "TAVRYNE_EXE=%~dp0tavryne.exe"
if not exist "%TAVRYNE_EXE%" set "TAVRYNE_EXE=%~dp0..\tavryne.exe"
"%TAVRYNE_EXE%" %*

exit /b %ERRORLEVEL%
