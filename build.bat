@echo off
rem Builds Voxshift and puts the finished programs in the "app" folder.
cd /d "%~dp0"
where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust is not installed yet, or this window was open before you installed it.
  echo See BUILDING.md, steps 1 to 3.
  pause
  exit /b 1
)
cargo build --release
if errorlevel 1 (
  echo.
  echo The build failed. See "If something goes wrong" in BUILDING.md.
  pause
  exit /b 1
)
if not exist app mkdir app
copy /y target\release\voxshift.exe app\ >nul
copy /y target\release\voxshift-app.exe app\ >nul
if errorlevel 1 (
  echo Could not replace the programs in "app". Close Voxshift and try again.
  pause
  exit /b 1
)
echo.
echo Done. Start app\voxshift-app.exe
pause
