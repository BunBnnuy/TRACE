@echo off
setlocal
set "TRACE_OPENCODE_WINDOWS_SANDBOX_GUEST=1"
"C:\TRACE\tools\node.exe" "C:\TRACE\lab\run-real-opencode-windows-sandbox-guest.mjs"
set "TRACE_WINDOWS_SANDBOX_EXIT=%ERRORLEVEL%"
echo TRACE_WINDOWS_SANDBOX_EXIT=%TRACE_WINDOWS_SANDBOX_EXIT%
