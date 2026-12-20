# Runs the .ps1 scripts that are placed in the .jobs folder of this repo, one at
# a time, and saves what they print in .jobs\logs. Used to build and measure
# Seetun while it is being developed. It only looks inside .jobs.
# Close this window (or create .jobs\STOP) to stop it.
$ErrorActionPreference = 'Continue'
$repo = Split-Path -Parent $PSScriptRoot
$jobs = Join-Path $repo '.jobs'
$logs = Join-Path $jobs 'logs'
$done = Join-Path $jobs 'done'
New-Item -ItemType Directory -Force $logs, $done | Out-Null
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
Remove-Item (Join-Path $jobs 'STOP') -ErrorAction SilentlyContinue
Write-Host "Seetun job runner. Repo: $repo"
Write-Host "Only scripts inside $jobs are run. Close this window to stop."
while (-not (Test-Path (Join-Path $jobs 'STOP'))) {
    Set-Content (Join-Path $logs 'heartbeat.txt') (Get-Date -Format o)
    $next = Get-ChildItem $jobs -Filter *.ps1 -File | Sort-Object Name | Select-Object -First 1
    if ($next) {
        $name = $next.BaseName
        $log = Join-Path $logs "$name.log"
        Write-Host ("[{0}] running {1}" -f (Get-Date -Format T), $next.Name) -ForegroundColor Cyan
        Push-Location $repo
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $next.FullName *>&1 | Tee-Object -FilePath $log
        $code = $LASTEXITCODE
        Pop-Location
        Set-Content (Join-Path $logs "$name.exit") $code
        Move-Item $next.FullName (Join-Path $done $next.Name) -Force
        Write-Host ("[{0}] finished {1} (exit {2})" -f (Get-Date -Format T), $next.Name, $code) -ForegroundColor Cyan
    } else {
        Start-Sleep -Milliseconds 500
    }
}
Write-Host "Stopped."
