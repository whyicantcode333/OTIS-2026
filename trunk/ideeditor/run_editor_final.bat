@echo off
chcp 65001 >nul
cd /d "%~dp0"

echo ==============================================================================
echo [ЛР №6] Релизная сборка и запуск финального текстового редактора / микро-IDE
echo ==============================================================================

where cargo >nul 2>nul
if %ERRORLEVEL% NEQ 0 (
    echo.
    echo [ОШИБКА] Cargo не найден. Установите Rust: https://rustup.rs/
    pause
    exit /b 1
)

cargo build --release
if %ERRORLEVEL% NEQ 0 (
    echo.
    echo [ОШИБКА] Релизная сборка завершилась с ошибкой.
    pause
    exit /b %ERRORLEVEL%
)

set "EDITOR_EXE=target\release\ideeditor.exe"
if not exist "%EDITOR_EXE%" (
    echo.
    echo [ОШИБКА] Не найден собранный файл %EDITOR_EXE%
    pause
    exit /b 1
)

echo [OK] Релизная сборка завершена. Запуск приложения...
"%EDITOR_EXE%"

if %ERRORLEVEL% NEQ 0 (
    echo.
    echo [ОШИБКА] Приложение завершилось с кодом %ERRORLEVEL%.
    pause
    exit /b %ERRORLEVEL%
)
