@echo off
setlocal

pushd "%~dp0"

set "BUILD_AND_SYNC=%CD%\build_and_sync.bat"
set "WATCH_RC=0"

call :RequireCommand cargo
if errorlevel 1 goto :SETUP_FAILED
call :RequireCommand wasm-pack
if errorlevel 1 goto :SETUP_FAILED
call :RequireCommand sass
if errorlevel 1 goto :SETUP_FAILED
call :RequireCommand browser-sync
if errorlevel 1 goto :SETUP_FAILED

cargo watch --version >nul 2>&1
if errorlevel 1 (
    echo Required Cargo subcommand "cargo watch" was not found.
    echo Install it with: cargo install cargo-watch
    goto :SETUP_FAILED
)

if /I "%~1"=="--check" (
    echo All watch prerequisites are available.
    goto :END
)

echo Compiling Sass...
call sass --no-source-map static/style.scss static/style.css
if errorlevel 1 (
    echo Sass compilation failed. Aborting watch setup.
    goto :SETUP_FAILED
)

echo Running initial build and docs sync...
call "%BUILD_AND_SYNC%"
if errorlevel 1 (
    echo Initial build failed. Aborting watch setup.
    goto :SETUP_FAILED
)

:: Keep background watchers attached to this terminal so they stop together.
start "" /b cmd /d /c "call sass --watch --no-source-map static/style.scss:static/style.css"

:: Watch and rebuild the Yew project, syncing docs afterward
start "" /b cargo watch --postpone -w src -w apps_script -w scripts -w Cargo.toml -s "build_and_sync.bat"

:: Watch for asset and static changes to keep docs in sync
start "" /b cargo watch --postpone -w static -w icons -w assets -w index.html -w manifest.json -s "sync_docs.bat"

echo.
echo Watchers started in this terminal. Keep it open while developing.
echo BrowserSync will print the localhost address below.
echo.

:: Serve generated deployment files so local preview matches GitHub Pages
call browser-sync start --server docs --files "docs/static/*.css, docs/pkg/*, docs/assets/*.json, docs/index.html, docs/manifest.json" --startPath index.html
if errorlevel 1 goto :SETUP_FAILED
goto :END

:SETUP_FAILED
set "WATCH_RC=1"

:END
popd
endlocal & exit /b %WATCH_RC%

:RequireCommand
call %~1 --version >nul 2>&1
if errorlevel 1 (
    echo Required command "%~1" was not found on PATH.
    exit /b 1
)
exit /b 0
