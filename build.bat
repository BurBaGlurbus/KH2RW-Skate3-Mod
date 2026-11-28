@echo off
rem Builds the Skate 3 Riding code mod: out\skate3-ride.kh2mod (and the
rem folder mod out\skate3-ride). Double-click it, or from a terminal:
rem   build.bat                      build and pack
rem   build.bat -Install "<mods dir>"  also copy it into the game's mods folder
rem Needs Rust (rustup; rust-toolchain.toml picks the version) and a clang
rem that targets WebAssembly: set WASM_CLANG to its clang.exe, or have LLVM
rem (C:\Program Files\LLVM) or the Android NDK installed (ANDROID_NDK_HOME,
rem ANDROID_HOME, or the Android\Sdk folder Android Studio makes) and it is found.
rem The game's SDK must be at ..\KH2FinalRewrite\modding\sdk.
setlocal EnableDelayedExpansion
cd /d "%~dp0"

if not exist "..\KH2FinalRewrite\modding\sdk\Cargo.toml" (
    echo The game's code mod SDK is not at ..\KH2FinalRewrite\modding\sdk.
    echo Put this folder beside your KH2FinalRewrite checkout.
    goto :failed
)

where cargo >nul 2>nul
if errorlevel 1 if not exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
    echo Rust is not installed: get it from https://rustup.rs and run this again.
    goto :failed
)

if not defined WASM_CLANG if exist "%ProgramFiles%\LLVM\bin\clang.exe" set "WASM_CLANG=%ProgramFiles%\LLVM\bin\clang.exe"
rem The Android NDK: its own variables first, then the SDK folders Android
rem Studio uses (newest NDK last, so it wins).
set "NDK_BIN=toolchains\llvm\prebuilt\windows-x86_64\bin\clang.exe"
for %%R in ("%ANDROID_NDK_HOME%" "%ANDROID_NDK_ROOT%" "%ANDROID_NDK%") do (
    if not defined WASM_CLANG if not "%%~R"=="" if exist "%%~R\!NDK_BIN!" set "WASM_CLANG=%%~R\!NDK_BIN!"
)
if not defined WASM_CLANG (
    for %%S in ("%ANDROID_HOME%" "%ANDROID_SDK_ROOT%" "%LOCALAPPDATA%\Android\Sdk" "%USERPROFILE%\Android\Sdk" "%USERPROFILE%\AppData\Local\Android\Sdk") do (
        if not "%%~S"=="" if exist "%%~S\ndk" (
            for /d %%N in ("%%~S\ndk\*") do (
                if exist "%%N\!NDK_BIN!" set "WASM_CLANG=%%N\!NDK_BIN!"
            )
        )
    )
)
if not defined WASM_CLANG (
    for /f "delims=" %%C in ('where clang 2^>nul') do if not defined WASM_CLANG set "WASM_CLANG=%%C"
)
if not defined WASM_CLANG (
    echo No clang found. Install LLVM from https://github.com/llvm/llvm-project/releases
    echo or set WASM_CLANG to a clang.exe that can target WebAssembly.
    goto :failed
)
echo Using clang: %WASM_CLANG%

powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0pack.ps1" %*
if errorlevel 1 goto :failed
echo.
echo Built out\skate3-ride.kh2mod
call :pause_if_clicked
exit /b 0

:failed
echo.
echo The build failed.
call :pause_if_clicked
exit /b 1

:pause_if_clicked
rem Only when double-clicked: Explorer starts it as cmd /c ""<path>" "
rem (a terminal, PowerShell included, never adds that trailing " ").
set "TAIL=!cmdcmdline:~-3!"
set TAIL=!TAIL:"=Q!
if "!TAIL!"=="Q Q" pause
exit /b 0
