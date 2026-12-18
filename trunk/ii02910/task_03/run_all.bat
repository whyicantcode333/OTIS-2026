@echo off
setlocal
cd /d "%~dp0"

echo ==============================================
echo [STEP 1/4] Configure CMake
echo ==============================================
cmake -S . -B build -G "Visual Studio 17 2022" -A x64
if errorlevel 1 goto :error

echo.
echo ==============================================
echo [STEP 2/4] Build application and Google Tests
echo ==============================================
cmake --build build --config Release
if errorlevel 1 goto :error

echo.
echo ==============================================
echo [STEP 3/4] Run Google Tests
echo ==============================================
ctest --test-dir build -C Release --output-on-failure
if errorlevel 1 goto :error

echo.
echo ==============================================
echo [STEP 4/4] Generate Doxygen HTML
echo ==============================================
where doxygen >nul 2>nul
if errorlevel 1 (
  echo [WARNING] Doxygen is not installed or not in PATH.
  echo Install Doxygen to generate doc\html.
) else (
  doxygen Doxyfile
  if errorlevel 1 goto :error
)
echo.
echo All available steps completed.
pause
exit /b 0

:error
echo [ERROR] A build, test, or documentation step failed.
pause
exit /b 1
