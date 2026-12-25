@echo off
if not exist "%~dp0sample" mkdir "%~dp0sample"
start "" "%~dp0Telegram.exe" --root "%LOCALAPPDATA%\TelegramSample" --sample "%~dp0sample"
