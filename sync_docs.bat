@echo off
setlocal

set "ROOT_DIR=%~dp0"
pushd "%ROOT_DIR%"

set "DOCS_DIR=%CD%\docs"
if not exist "%DOCS_DIR%" (
    mkdir "%DOCS_DIR%"
    if errorlevel 1 goto :SYNC_FAILED
)

call :CopyFile index.html
if errorlevel 1 goto :SYNC_FAILED
call :CopyFile manifest.json
if errorlevel 1 goto :SYNC_FAILED

call :SyncDir static "%DOCS_DIR%\static"
if errorlevel 1 goto :SYNC_FAILED
call :SyncDir icons "%DOCS_DIR%\icons"
if errorlevel 1 goto :SYNC_FAILED
call :SyncDir assets "%DOCS_DIR%\assets"
if errorlevel 1 goto :SYNC_FAILED
if exist pkg (
    call :SyncPackage pkg "%DOCS_DIR%\pkg"
    if errorlevel 1 goto :SYNC_FAILED
)

popd
endlocal
exit /b 0

:SYNC_FAILED
set "SYNC_RC=%ERRORLEVEL%"
if "%SYNC_RC%"=="0" set "SYNC_RC=1"
echo Failed to synchronize deployment files.
popd
endlocal & exit /b %SYNC_RC%

:CopyFile
set "SOURCE=%~1"
if not exist "%SOURCE%" (
    echo Skipping missing file "%SOURCE%".
    exit /b 0
)
copy /Y "%SOURCE%" "%DOCS_DIR%\%~1" >nul
if errorlevel 1 exit /b 1
exit /b 0

:SyncDir
set "SOURCE_DIR=%~1"
set "TARGET_DIR=%~2"

if not exist "%SOURCE_DIR%" (
    echo Skipping missing source "%SOURCE_DIR%".
    exit /b 0
)

robocopy "%SOURCE_DIR%" "%TARGET_DIR%" /MIR >nul
set "RC=%ERRORLEVEL%"
if %RC% GEQ 8 (
    echo Failed to copy "%SOURCE_DIR%" to "%TARGET_DIR%".
    exit /b %RC%
)
exit /b 0

:SyncPackage
set "SOURCE_DIR=%~1"
set "TARGET_DIR=%~2"

if not exist "%TARGET_DIR%" (
    mkdir "%TARGET_DIR%"
    if errorlevel 1 exit /b 1
)

robocopy "%SOURCE_DIR%" "%TARGET_DIR%" /MIR /XF .gitignore /R:3 /W:1 >nul
set "RC=%ERRORLEVEL%"
if %RC% GEQ 8 (
    echo Failed to copy deployable package files to "%TARGET_DIR%".
    exit /b %RC%
)

if exist "%TARGET_DIR%\.gitignore" del /Q "%TARGET_DIR%\.gitignore"
if exist "%TARGET_DIR%\.gitignore" exit /b 1
exit /b 0
