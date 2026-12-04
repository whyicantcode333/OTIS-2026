@echo off
setlocal
chcp 65001 >nul
pushd "%~dp0" || exit /b 1

echo [ЛР №6] Релизная сборка и запуск текущего редактора (микро-IDE).

where cargo >nul 2>nul
if errorlevel 1 (
    echo.
    echo [ОШИБКА] Cargo не найден. Установите Rust: https://rustup.rs/
    popd
    pause
    exit /b 1
)

cargo run --release --locked
set "result=%ERRORLEVEL%"
popd
if not "%result%"=="0" (
    echo.
    echo [ОШИБКА] Сборка или запуск завершились с кодом %result%.
    pause
)
exit /b %result%
