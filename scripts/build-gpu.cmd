@echo off
rem Builds mello with graphics-card support (Vulkan). See docs/learn/12-graphics-card.md.
rem Needs: the Vulkan SDK (VULKAN_SDK set) and Visual Studio 2022 Build Tools.
rem Why Ninja and a short build folder: the Vulkan part of whisper.cpp creates file paths longer
rem than Windows' 260-character limit when built with MSBuild under a normal project folder.
rem Usage:  scripts\build-gpu.cmd            (builds mello.exe)
rem         scripts\build-gpu.cmd run         (builds and runs it)
setlocal
set "VS=C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools"
call "%VS%\VC\Auxiliary\Build\vcvars64.bat" >nul
set "PATH=%VS%\Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja;%PATH%"
set CMAKE_GENERATOR=Ninja
if "%CARGO_TARGET_DIR%"=="" set "CARGO_TARGET_DIR=%USERPROFILE%\mt"
cd /d "%~dp0.."
if /i "%1"=="run" (
  cargo run --release --features gpu
) else (
  cargo build --release --features gpu && echo Built: %CARGO_TARGET_DIR%\release\mello.exe
)
