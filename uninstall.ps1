# Removes what install.ps1 added. Your downloads and settings are kept.
#
#   irm https://raw.githubusercontent.com/renasarenasalt/seetun/main/uninstall.ps1 | iex
& {
    $ErrorActionPreference = 'Stop'
    $folder = Join-Path $env:LOCALAPPDATA 'Programs\Seetun'

    if (Get-Process -Name seetun -ErrorAction SilentlyContinue) {
        throw 'Seetun is running. Close it and run this again.'
    }

    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Seetun.lnk'
    if (Test-Path $shortcut) { Remove-Item $shortcut }
    if (Test-Path $folder) { Remove-Item $folder -Recurse }

    $key = Get-Item 'HKCU:\Environment'
    $path = $key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    $entries = @($path -split ';' | Where-Object { $_ -and $_ -ne $folder })
    Set-ItemProperty 'HKCU:\Environment' -Name Path -Value ($entries -join ';') -Type ExpandString

    Write-Host 'Seetun was removed.'
}
