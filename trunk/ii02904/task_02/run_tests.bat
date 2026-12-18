@echo off
setlocal
cd /d "%~dp0"
chcp 65001 >nul

echo =======================================
echo  Сборка проекта и запуск тестов
echo =======================================

where cmake >nul 2>nul
if errorlevel 1 (
    echo Ошибка: CMake не найден в PATH.
    goto failed
)

where g++ >nul 2>nul
if errorlevel 1 (
    set "BUILD_DIR=build-msvc"
    cmake -S . -B build-msvc
) else (
    set "BUILD_DIR=build-mingw"
    cmake -S . -B build-mingw -G "MinGW Makefiles"
)
if errorlevel 1 goto failed

cmake --build %BUILD_DIR% --config Release
if errorlevel 1 goto failed

echo.
echo =======================================
echo  Google Test
echo =======================================
ctest --test-dir %BUILD_DIR% --output-on-failure --output-junit test-results.xml
if errorlevel 1 goto failed

where gcovr >nul 2>nul
if errorlevel 1 (
    echo gcovr не найден; покрытие не измерено.
    echo Установите его командой: python -m pip install gcovr
    echo Отчет о прохождении тестов сохранен в test-results.xml.
    goto succeeded
)

gcovr --root . --filter "src/.*\.cpp$" --exclude "src/main.cpp" --xml-pretty --output %BUILD_DIR%\coverage.xml --html-details %BUILD_DIR%\coverage.html --print-summary
if errorlevel 1 goto failed

echo Отчет покрытия: %BUILD_DIR%\coverage.xml
echo HTML-отчет покрытия: %BUILD_DIR%\coverage.html
start "" "%CD%\%BUILD_DIR%\coverage.html"
goto succeeded

:failed
set "RESULT=1"
echo.
echo Выполнение завершилось с ошибкой. См. сообщения выше.
goto finish

:succeeded
set "RESULT=0"
echo.
echo Тесты завершены. Итоговое количество пройденных тестов и покрытие указаны выше.

:finish
echo.
pause
exit /b %RESULT%
