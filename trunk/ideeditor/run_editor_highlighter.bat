@echo off
setlocal
chcp 65001 >nul
pushd "%~dp0" || exit /b 1

echo [ЛР №5] Запуск текущего редактора для демонстрации подсветки и стилей.
echo Режим сборки: отладочный. Возможности поздних стадий доступны.

cargo run --locked
set "result=%ERRORLEVEL%"
popd
if not "%result%"=="0" (
    echo.
    echo [ОШИБКА] Сборка или запуск завершились с кодом %result%.
    pause
)
exit /b %result%
