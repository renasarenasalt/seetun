# Installs or updates Seetun for the current user. No administrator rights needed.
#
#   irm https://raw.githubusercontent.com/renasarenasalt/seetun/main/install.ps1 | iex
#
# It downloads the latest release, checks it, copies it to
# %LOCALAPPDATA%\Programs\Seetun, adds that folder to your PATH and creates a
# Start Menu shortcut.

# The script block keeps the variables out of your PowerShell session.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue' # much faster downloads
    # Windows PowerShell 5.1 may not use TLS 1.2 by default.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $release = 'https://github.com/renasarenasalt/seetun/releases/latest/download'
    $folder = Join-Path $env:LOCALAPPDATA 'Programs\Seetun'
    $exe = Join-Path $folder 'seetun.exe'
    $download = Join-Path $env:TEMP 'seetun-download.exe'

    if (Get-Process -Name seetun -ErrorAction SilentlyContinue) {
        throw 'Seetun is running. Close it and run the installer again.'
    }

    Write-Host 'Downloading Seetun...'
    Invoke-WebRequest "$release/seetun.exe" -OutFile $download -UseBasicParsing
    $checksumFile = "$download.sha256"
    Invoke-WebRequest "$release/seetun.exe.sha256" -OutFile $checksumFile -UseBasicParsing

    # Detects a damaged or incomplete download.
    $expected = (Get-Content $checksumFile -Raw).Trim().Split(' ')[0]
    $actual = (Get-FileHash $download -Algorithm SHA256).Hash
    if ($actual -ne $expected) {
        Remove-Item $download, $checksumFile
        throw 'The downloaded file does not match its checksum. Nothing was installed.'
    }

    New-Item -ItemType Directory -Force $folder | Out-Null
    Move-Item $download $exe -Force
    Remove-Item $checksumFile

    # The live wallpaper player. Seetun still works without it, so a failure here is not fatal.
    try {
        $live = Join-Path $env:TEMP 'seetun-live-download.exe'
        Invoke-WebRequest "$release/seetun-live.exe" -OutFile $live -UseBasicParsing
        Invoke-WebRequest "$release/seetun-live.exe.sha256" -OutFile "$live.sha256" -UseBasicParsing
        $liveExpected = (Get-Content "$live.sha256" -Raw).Trim().Split(' ')[0]
        if ((Get-FileHash $live -Algorithm SHA256).Hash -eq $liveExpected) {
            Get-Process -Name seetun-live -ErrorAction SilentlyContinue | Stop-Process -Force
            Move-Item $live (Join-Path $folder 'seetun-live.exe') -Force
        }
        Remove-Item $live, "$live.sha256" -ErrorAction SilentlyContinue
    } catch { Write-Host 'The live wallpaper player could not be downloaded.' }

    # Add the folder to the user's PATH, keeping the existing entries as they are.
    $key = Get-Item 'HKCU:\Environment'
    $path = $key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    if (($path -split ';') -notcontains $folder) {
        $entries = @($path -split ';' | Where-Object { $_ }) + $folder
        Set-ItemProperty 'HKCU:\Environment' -Name Path -Value ($entries -join ';') -Type ExpandString
        # Setting any variable this way tells Windows that the environment changed.
        [Environment]::SetEnvironmentVariable('SEETUN_REFRESH', '1', 'User')
        [Environment]::SetEnvironmentVariable('SEETUN_REFRESH', $null, 'User')
    }
    if (($env:Path -split ';') -notcontains $folder) {
        $env:Path = "$env:Path;$folder"
    }

    $menu = [Environment]::GetFolderPath('Programs')
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $menu 'Seetun.lnk'))
    $shortcut.TargetPath = $exe
    $shortcut.WorkingDirectory = $folder
    $shortcut.Save()

    Write-Host "Installed in $folder"
    Write-Host 'Open Seetun from the Start Menu, or type: seetun'
}
