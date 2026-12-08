@echo off
chcp 65001 >nul
title Configurar Frame Gen, Resolucao, FPS e Upscaler - GTA 6 (Larp)
set "OPT_INI=%~dp0options.ini"
set "SET_INI=%~dp0data\7952987A\settings.ini"

:step_fg
cls
echo ============================================================
echo   PASSO 1/4 - FRAME GENERATION
echo ============================================================
echo.
echo   [1] FSR Frame Gen 2x   (xess_fg=off, FSR 3.1 FG 2x)
echo   [2] XeSS Frame Gen 2x  (xess_fg=2,   FSR FG off)
echo   [3] Desligado (OFF)    (sem Frame Generation)
echo   [0] Sair
echo.
set /p "sel=Escolha o Frame Gen [0-3]: "

if "%sel%"=="1" set "XESS=off" & set "FG=2x"  & set "GEN=fsr" & set "FGNAME=FSR Frame Gen 2x"  & goto step_res
if "%sel%"=="2" set "XESS=2"   & set "FG=off" & set "GEN=fsr" & set "FGNAME=XeSS Frame Gen 2x" & goto step_res
if "%sel%"=="3" set "XESS=off" & set "FG=off" & set "GEN=fsr" & set "FGNAME=Desligado (OFF)"   & goto step_res
if "%sel%"=="0" exit /b 0
goto step_fg

:step_res
cls
echo ============================================================
echo   PASSO 2/4 - RESOLUCAO  (Frame Gen: %FGNAME%)
echo ============================================================
echo.
echo   [1] 720p   (1280x720)
echo   [2] 1080p  (1920x1080)
echo   [3] 2.5K   (2560x1440)
echo   [4] 4K     (3840x2160)
echo   [0] Voltar
echo.
set /p "sel=Escolha a resolucao [0-4]: "

if "%sel%"=="1" set "RES=1280x720"  & goto step_fps
if "%sel%"=="2" set "RES=1920x1080" & goto step_fps
if "%sel%"=="3" set "RES=2560x1440" & goto step_fps
if "%sel%"=="4" set "RES=3840x2160" & goto step_fps
if "%sel%"=="0" goto step_fg
goto step_res

:step_fps
cls
echo ============================================================
echo   PASSO 3/4 - FRAME-RATE CAP  (%FGNAME% / %RES%)
echo ============================================================
echo.
echo   [1] 30 FPS
echo   [2] 40 FPS
echo   [3] 60 FPS
echo   [0] Voltar
echo.
set /p "sel=Escolha o limite de FPS [0-3]: "

if "%sel%"=="1" set "FPS=30" & goto step_up
if "%sel%"=="2" set "FPS=40" & goto step_up
if "%sel%"=="3" set "FPS=60" & goto step_up
if "%sel%"=="0" goto step_res
goto step_fps

:step_up
cls
echo ============================================================
echo   PASSO 4/4 - UPSCALER MODE  (%FGNAME% / %RES% / %FPS% FPS)
echo ============================================================
echo.
echo   [1] Native             (100%% - Native AA)
echo   [2] Quality            (67%%)
echo   [3] Balanced           (58%%)
echo   [4] Performance        (50%%)
echo   [5] Ultra Performance  (33%%)
echo   [0] Voltar
echo.
set /p "sel=Escolha o Upscaler Mode [0-5]: "

if "%sel%"=="1" set "UP=native"            & goto apply
if "%sel%"=="2" set "UP=quality"           & goto apply
if "%sel%"=="3" set "UP=balanced"          & goto apply
if "%sel%"=="4" set "UP=performance"       & goto apply
if "%sel%"=="5" set "UP=ultra performance" & goto apply
if "%sel%"=="0" goto step_fps
goto step_up

:apply
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0bin\set-framegen.ps1" ^
  -OptPath "%OPT_INI%" -SetPath "%SET_INI%" ^
  -Xess "%XESS%" -Fg "%FG%" -Gen "%GEN%" ^
  -Resolution "%RES%" -FrameRate "%FPS%" -UpscalerMode "%UP%"

if errorlevel 1 (
    echo.
    echo [ERRO] Falha ao atualizar os arquivos de configuracao.
    pause
    goto step_fg
)

echo.
echo ============================================================
echo   [OK] CONFIGURACAO APLICADA!
echo ============================================================
echo   Frame Gen     : %FGNAME% (xess_fg=%XESS%, frame_generation=%FG%)
echo   Resolucao     : %RES%
echo   Frame-rate Cap: %FPS% FPS
echo   Upscaler Mode : %UP%
echo.
echo Agora basta abrir o jogo (series-s.cmd ou series-x.cmd)!
pause
exit /b 0
