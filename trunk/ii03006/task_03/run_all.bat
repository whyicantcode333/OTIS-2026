@echo off
setlocal
cd /d "%~dp0"

echo =======================================
echo [STEP 1/5] Configuring and building with coverage enabled...
echo =======================================
cmake -S src -B build --fresh -G "MinGW Makefiles" -DCMAKE_BUILD_TYPE=Debug -DCMAKE_EXPORT_COMPILE_COMMANDS=ON
if errorlevel 1 exit /b 1
del /s /q build\CMakeFiles\*.gcda >nul 2>nul
cmake --build build
if errorlevel 1 exit /b 1

echo =======================================
echo [STEP 2/5] Running Google Tests...
echo =======================================
del /s /q build\CMakeFiles\*.gcda >nul 2>nul
ctest --test-dir build --output-on-failure
if errorlevel 1 exit /b 1

echo =======================================
echo [STEP 3/5] Generating coverage reports...
echo =======================================
where gcov >nul 2>nul
if errorlevel 1 (
    echo ERROR: gcov is not installed or not available in PATH.
    exit /b 1
)
if not exist build\coverage mkdir build\coverage
del /q build\coverage\*.gcov build\coverage\*.gcov.txt >nul 2>nul
gcov -r -b -c build\CMakeFiles\pid_core.dir\plant.cpp.gcda > build\coverage\plant.gcov.txt
if errorlevel 1 exit /b 1
move /y plant.cpp.gcov build\coverage\ >nul
if errorlevel 1 exit /b 1
if exist plant.h.gcov move /y plant.h.gcov build\coverage\ >nul

gcov -r -b -c build\CMakeFiles\pid_core.dir\pid.cpp.gcda > build\coverage\pid.gcov.txt
if errorlevel 1 exit /b 1
move /y pid.cpp.gcov build\coverage\ >nul
if errorlevel 1 exit /b 1

gcov -r -b -c build\CMakeFiles\pid_core.dir\simulation.cpp.gcda > build\coverage\simulation.gcov.txt
if errorlevel 1 exit /b 1
move /y simulation.cpp.gcov build\coverage\ >nul
if errorlevel 1 exit /b 1
if exist simulation.h.gcov move /y simulation.h.gcov build\coverage\ >nul

if exist ..\stability_analyzer.cpp.gcov del /q ..\stability_analyzer.cpp.gcov
if exist ..\stability_analyzer.h.gcov del /q ..\stability_analyzer.h.gcov
for /r build\CMakeFiles\pid_core.dir %%F in (*.gcda) do (
    if /i "%%~nxF"=="stability_analyzer.cpp.gcda" (
        call :generate_stability_coverage "%%~fF"
        if errorlevel 1 exit /b 1
    )
)
if not defined STABILITY_COVERAGE_FOUND (
    echo ERROR: gcov did not generate the stability analyzer report.
    exit /b 1
)

if not exist build\coverage\plant.cpp.gcov (
    echo ERROR: gcov did not generate the expected source reports.
    exit /b 1
)

echo =======================================
echo [STEP 4/5] Generating Doxygen docs...
echo =======================================
where doxygen >nul 2>nul
if errorlevel 1 (
    echo ERROR: doxygen is not installed or not available in PATH.
    exit /b 1
)
doxygen Doxyfile
if errorlevel 1 exit /b 1

echo =======================================
echo [STEP 5/5] Generating demonstration plots...
echo =======================================
where python >nul 2>nul
if errorlevel 1 (
    echo ERROR: Python is not installed or not available in PATH.
    exit /b 1
)
build\Task03.exe --demo build
if errorlevel 1 exit /b 1
if not exist build\results_10.csv (
    echo ERROR: Demo CSV files were not generated.
    exit /b 1
)
if not exist build\results_20.csv exit /b 1
if not exist build\results_30.csv exit /b 1

echo All steps completed successfully.
echo Coverage reports: build\coverage
echo Demo graph: doc\img\pid_processes.png
endlocal
exit /b 0

:generate_stability_coverage
pushd ..
gcov -r -b -c "%~1" > task_03\build\coverage\stability_analyzer.gcov.txt
if errorlevel 1 (
    popd
    exit /b 1
)
if not exist stability_analyzer.cpp.gcov (
    popd
    exit /b 1
)
move /y stability_analyzer.cpp.gcov task_03\build\coverage\ >nul
if errorlevel 1 (
    popd
    exit /b 1
)
if exist stability_analyzer.h.gcov move /y stability_analyzer.h.gcov task_03\build\coverage\ >nul
set "STABILITY_COVERAGE_FOUND=1"
popd
exit /b 0
