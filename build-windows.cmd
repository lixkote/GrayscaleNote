@echo off
rem Builds GrayscaleNote.exe that runs on Windows 7, 8.1, 10 and 11.
rem Needs: rustup (https://rustup.rs), Visual Studio Build Tools (C++), CMake in PATH.
rem Rust 1.75 is the last release whose Windows targets still support Windows 7/8.1.
setlocal
set TC=1.75.0
set TARGET=x86_64-pc-windows-msvc
if /i "%1"=="x86" set TARGET=i686-pc-windows-msvc

rustup toolchain install %TC% --profile minimal --target %TARGET% || goto :err
cargo +%TC% build --release --locked --target %TARGET% || goto :err

if not exist dist mkdir dist
copy /y target\%TARGET%\release\grayscalenote.exe dist\GrayscaleNote.exe >nul
echo.
echo Done: dist\GrayscaleNote.exe
exit /b 0
:err
echo Build failed.
exit /b 1
