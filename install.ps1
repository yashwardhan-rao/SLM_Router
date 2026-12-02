# SLM_Router installer for Windows, in Windows PowerShell 5.1 or PowerShell 7. Paste into a terminal:
#   irm https://github.com/yashwardhan-rao/SLM_Router/releases/latest/download/install.ps1 | iex
# It downloads the release binary, checks its SHA-256, installs it for this user only (no admin),
# puts it on PATH and starts `slm-router setup`. To pin a version first: $env:SLM_ROUTER_VERSION = 'v1.1.0'

# A script block keeps these variables out of the user's session; never `exit`, it closes the window.
& { try {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue' # with a progress bar, 5.1 downloads very slowly
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

    # ARM64 Windows runs the x64 build under emulation.
    if (-not [Environment]::Is64BitOperatingSystem) { throw 'slm-router needs 64-bit Windows.' }
    $releases = 'https://github.com/yashwardhan-rao/SLM_Router/releases'
    if ($env:SLM_ROUTER_VERSION) { $base = "$releases/download/$env:SLM_ROUTER_VERSION" }
    else { $base = "$releases/latest/download" }
    $asset = 'slm-router-windows-x86_64.exe'
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\slm-router'
    $exe = Join-Path $dir 'slm-router.exe'
    $tmp = "$exe.download"
    New-Item -ItemType Directory -Force $dir | Out-Null

    function Get-Download($url, $out) {
        try { Invoke-WebRequest $url -OutFile $out -UseBasicParsing }
        catch { throw "cannot download $url ($($_.Exception.Message))" }
    }
    Write-Host "Downloading $asset from $base ..."
    Get-Download "$base/$asset" $tmp
    Get-Download "$base/$asset.sha256" "$tmp.sha256"
    $want = (-split (Get-Content -Raw "$tmp.sha256"))[0].ToLower()
    $got = (Get-FileHash $tmp -Algorithm SHA256).Hash.ToLower()
    Remove-Item "$tmp.sha256"
    if ($got -ne $want) {
        Remove-Item $tmp
        throw "The download is damaged (SHA-256 $got, expected $want). Nothing was installed."
    }
    # A router started with `slm-router start` keeps the exe open, so stop it first and start it
    # again at the end. 1.1.0 has no `stop`: its error is caught, and nothing restarts.
    $restart = $false
    if (Test-Path $exe) {
        try { $restart = [string](& $exe stop 2>&1) -match 'Stopped the router' } catch {}
    }
    # From here on, any failure still brings back the router stopped above (old exe or new).
    try {
        try { Move-Item $tmp $exe -Force }
        catch {
            Remove-Item $tmp
            throw "Cannot replace $exe. If slm-router is running, stop it and run this again."
        }
        Unblock-File $exe

        # The raw registry value, so entries such as %USERPROFILE%\bin stay unexpanded.
        $key = 'HKCU:\Environment'
        $path = [string](Get-Item $key).GetValue('Path', '', 'DoNotExpandEnvironmentNames')
        if (($path -split ';') -notcontains $dir) {
            $new = (@($path.TrimEnd(';'), $dir) | Where-Object { $_ }) -join ';'
            Set-ItemProperty $key -Name Path -Value $new -Type ExpandString
            # Removing an unset variable makes Windows tell running programs the environment changed.
            [Environment]::SetEnvironmentVariable('SLM_ROUTER_INSTALL', $null, 'User')
            Write-Host "Added $dir to your PATH."
        }
        if (($env:Path -split ';') -notcontains $dir) { $env:Path += ";$dir" }

        Write-Host "Installed $(& $exe --version) at $exe"
        & $exe setup
    } finally {
        # Setup may have started it already; `start` then says so and does nothing.
        if ($restart) { & $exe start }
    }
} catch { Write-Host "slm-router install failed: $_" -ForegroundColor Red } }
