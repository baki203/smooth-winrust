# Installs Smooth (taskbar, Start, search) and WinRust (desktop, file manager, tools) for the signed-in user.
param([switch]$Yes)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$parts = 'rust-search', 'rtaskmgr-win32', 'topbar', 'wiztree', 'photoview', 'rust-settings', 'rust-shortcuts', 'wintools', 'rust-explorer'

function Stop-Setup([string]$text) { Write-Host $text -ForegroundColor Red; exit 1 }

if ([Environment]::OSVersion.Version.Build -lt 22000 -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { Stop-Setup 'This needs Windows 11 on an x64 processor.' }
$me = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if ($me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { Stop-Setup 'Start this without administrator rights. Windows asks for them once, later on.' }
foreach ($file in 'smooth.exe', 'WinRust.exe', 'SHA256SUMS.txt') {
    if (-not (Test-Path -LiteralPath (Join-Path $here $file))) { Stop-Setup "$file is missing. Unpack the whole ZIP file first." }
}
foreach ($line in Get-Content -LiteralPath (Join-Path $here 'SHA256SUMS.txt')) {
    $sum, $name = $line -split '\s+\*?', 2
    if ((Get-FileHash -LiteralPath (Join-Path $here $name) -Algorithm SHA256).Hash -ne $sum) { Stop-Setup "$name is damaged. Download the ZIP file again." }
}

Write-Host @'
Smooth + WinRust replaces parts of Windows:

  - Smooth becomes the taskbar, Start, search and Alt+Tab.
  - WinRust becomes the desktop, file manager, Task Manager, settings,
    notepad, calculator, registry editor and media player.
  - Explorer as the shell and the Windows Search service are switched off.

Uninstall.cmd puts everything back. Save your work and close open folders first.
'@
if (-not $Yes -and (Read-Host 'Type YES to install') -cne 'YES') { Stop-Setup 'Nothing was changed.' }

# Smooth first: it has to be there before anything hides the taskbar of Windows.
$smooth = Join-Path $env:LOCALAPPDATA 'Programs\Smooth\smooth.exe'
$setup = Start-Process -FilePath (Join-Path $here 'smooth.exe') -ArgumentList '--install' -PassThru
if (-not $setup.WaitForExit(60000)) { Stop-Setup 'Smooth did not finish installing. WinRust was not touched.' }
$want = (Get-FileHash -LiteralPath (Join-Path $here 'smooth.exe')).Hash
if (-not (Test-Path -LiteralPath $smooth) -or (Get-FileHash -LiteralPath $smooth).Hash -ne $want) { Stop-Setup 'Smooth was not installed. WinRust was not touched.' }
Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Smooth' -Value "`"$smooth`""
Write-Host 'Smooth is installed. Windows now asks for administrator rights for WinRust.'

try { $winrust = Start-Process -FilePath (Join-Path $here 'WinRust.exe') -ArgumentList (@('install') + $parts + '--yes') -Verb RunAs -PassThru }
catch { Stop-Setup 'WinRust was not installed. Smooth stays and works next to Windows; Uninstall.cmd removes it.' }
[void]$winrust.Handle # keeps the exit code readable
$winrust.WaitForExit()
if ($winrust.ExitCode -ne 0) { Stop-Setup "WinRust reported a problem (code $($winrust.ExitCode)). See $env:ProgramData\plugin-launcher\install.log" }
Write-Host 'Done. Sign out and in again to finish.' -ForegroundColor Green
