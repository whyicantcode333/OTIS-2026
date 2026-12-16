@echo off
setlocal
cd /d "%~dp0"

echo Configuring and building Task 03...
cmake -S src -B build --fresh -G "MinGW Makefiles"
if errorlevel 1 exit /b 1
cmake --build build --target Task03
if errorlevel 1 exit /b 1

echo Starting the application...
build\Task03.exe
if errorlevel 1 exit /b 1

endlocal
