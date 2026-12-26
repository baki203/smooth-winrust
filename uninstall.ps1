# Takes WinRust off, which brings Explorer and Windows Search back, and then Smooth.
$ErrorActionPreference = 'Stop'
$winrust = Join-Path $env:ProgramFiles 'WinRust\WinRust.exe'
if (Test-Path -LiteralPath $winrust) {
    Write-Host 'Removing WinRust. Windows asks for administrator rights.'
    $run = Start-Process -FilePath $winrust -ArgumentList 'rollback', '--yes' -Verb RunAs -PassThru
    [void]$run.Handle
    $run.WaitForExit()
    if ($run.ExitCode -ne 0) { Write-Host "WinRust reported a problem (code $($run.ExitCode)). Smooth was left in place." -ForegroundColor Red; exit 1 }
}
$smooth = Join-Path $env:LOCALAPPDATA 'Programs\Smooth\smooth.exe'
if (Test-Path -LiteralPath $smooth) { Start-Process -FilePath $smooth -ArgumentList '--uninstall' -Wait }
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
Write-Host 'Done. Sign out and in again to finish.' -ForegroundColor Green
