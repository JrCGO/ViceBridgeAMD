@echo off
chcp 65001 >nul
title Trocar Preset Grafico - GTA 6 (Larp 2.5K / FSR Balanced)
set "TARGET=%~dp0data\7952987A\settings.ini"
set "PRESETS=%~dp0presets"

:menu
cls
echo ============================================================
echo   PRESETS GRAFICOS - 2560x1440 (2.5K) / FSR Balanced
echo ============================================================
echo.
echo   [1] Baixo     (tudo no minimo - maximo FPS, RTGI/BVH Default)
echo   [2] Medio     (equilibrio medio em tudo, RTGI/BVH Default)
echo   [3] Alto      (qualidade alta, RTGI/BVH Default)
echo   [4] Ultra     (tudo no maximo, RTGI/BVH Default)
echo   [5] Mesclado  (Texturas High + Sombras Low, RTGI/BVH Default)
echo   [6] Original  (restaurar settings.ini.bak)
echo   [0] Sair
echo.
set /p "opt=Escolha o preset [0-6]: "

if "%opt%"=="1" set "SRC=%PRESETS%\settings_baixo.ini" & set "NAME=BAIXO" & goto apply
if "%opt%"=="2" set "SRC=%PRESETS%\settings_medio.ini" & set "NAME=MEDIO" & goto apply
if "%opt%"=="3" set "SRC=%PRESETS%\settings_alto.ini" & set "NAME=ALTO" & goto apply
if "%opt%"=="4" set "SRC=%PRESETS%\settings_ultra.ini" & set "NAME=ULTRA" & goto apply
if "%opt%"=="5" set "SRC=%PRESETS%\settings_mesclado.ini" & set "NAME=MESCLADO" & goto apply
if "%opt%"=="6" set "SRC=%~dp0data\7952987A\settings.ini.bak" & set "NAME=ORIGINAL (BACKUP)" & goto apply
if "%opt%"=="0" exit /b 0
goto menu

:apply
if not exist "%SRC%" (
    echo [ERRO] Arquivo nao encontrado: %SRC%
    pause
    goto menu
)
copy /y "%SRC%" "%TARGET%" >nul
echo.
echo [OK] Preset %NAME% aplicado em:
echo      %TARGET%
echo.
echo Agora basta abrir o series-x.cmd!
pause
exit /b 0
