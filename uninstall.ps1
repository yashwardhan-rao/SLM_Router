# SLM_Router uninstaller for Windows, in Windows PowerShell 5.1 or PowerShell 7. Paste into a terminal:
#   irm https://github.com/yashwardhan-rao/SLM_Router/releases/latest/download/uninstall.ps1 | iex
# It undoes install.ps1 and `start --at-login`: stops the router, removes the login file, the
# binary and its PATH entry, then asks before deleting your settings (config, API key, logs).

# A script block keeps these variables out of the user's session; never `exit`, it closes the window.
& { try {
    $ErrorActionPreference = 'Stop'
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\slm-router'
    $exe = Join-Path $dir 'slm-router.exe'
    $cfg = Join-Path $env:APPDATA 'slm-router'

    # `slm-router stop` is a hard kill on Windows too, so do it here: this works with any version
    # (1.1.0 has no `stop`) and also ends a router running in a window, which keeps the exe locked.
    # Only this exe: never a build run from somewhere else.
    Get-Process slm-router -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | ForEach-Object {
        $_.Kill(); [void]$_.WaitForExit(10000)
        Write-Host "Stopped the router (process $($_.Id))."
    }
    # The file `start --at-login` writes (src/login.rs).
    $login = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Startup\slm-router.cmd'
    if (Test-Path $login) { Remove-Item $login; Write-Host "Removed $login, so it no longer starts at login." }
    if (Test-Path $dir) { Remove-Item -Recurse -Force $dir; Write-Host "Removed $dir." }

    # The raw registry value, so entries such as %USERPROFILE%\bin stay unexpanded.
    $key = 'HKCU:\Environment'
    $path = [string](Get-Item $key).GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    if (($path -split ';') -contains $dir) {
        $new = ($path -split ';' | Where-Object { $_ -ne $dir }) -join ';'
        Set-ItemProperty $key -Name Path -Value $new -Type ExpandString
        # Removing an unset variable makes Windows tell running programs the environment changed.
        [Environment]::SetEnvironmentVariable('SLM_ROUTER_INSTALL', $null, 'User')
        Write-Host "Removed $dir from your PATH."
    }
    $env:Path = ($env:Path -split ';' | Where-Object { $_ -ne $dir }) -join ';'

    if (Test-Path $cfg) {
        # A -NonInteractive session cannot ask, so it keeps them.
        $answer = try { Read-Host "Also delete your settings in $cfg (config, API key, logs)? [y/N]" } catch { '' }
        if ($answer -match '^\s*y') { Remove-Item -Recurse -Force $cfg; Write-Host "Removed $cfg." }
        else { Write-Host "Kept your settings in $cfg." }
    }
    Write-Host 'slm-router is uninstalled.'
} catch { Write-Host "slm-router uninstall failed: $_" -ForegroundColor Red } }
