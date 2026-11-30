@echo off
setlocal

set "ROOT_DIR=%~dp0"
set "PKG_DIR=%ROOT_DIR%pkg"
pushd "%ROOT_DIR%"

node scripts/build_sharing_service.mjs
set "RC=%ERRORLEVEL%"
if %RC% NEQ 0 (
    popd
    endlocal & exit /b %RC%
)
call sass --no-source-map static/style.scss static/style.css
set "RC=%ERRORLEVEL%"
if %RC% NEQ 0 (
    popd
    endlocal & exit /b %RC%
)

if exist "%PKG_DIR%" (
    rmdir /S /Q "%PKG_DIR%"
    if exist "%PKG_DIR%" (
        echo Failed to clean previous local package output.
        popd
        endlocal & exit /b 1
    )
)

wasm-pack build --target web
set "RC=%ERRORLEVEL%"
if %RC% NEQ 0 (
    echo wasm-pack build failed with exit code %RC%.
    popd
    endlocal & exit /b %RC%
)

node scripts/package_sharing_modules.mjs
set "RC=%ERRORLEVEL%"
if %RC% NEQ 0 (
    popd
    endlocal & exit /b %RC%
)

call "%ROOT_DIR%sync_docs.bat"
set "SYNC_RC=%ERRORLEVEL%"

popd
endlocal & exit /b %SYNC_RC%
