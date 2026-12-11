# Puts the app logo (resources\app\icon.ico) on Rivals Mods Suite.exe itself (Explorer, desktop, taskbar). Close the app first.
# Run through Apply-Icon.bat. Needs internet once (downloads the small rcedit tool from the Electron GitHub page).
param([string]$Folder = $PSScriptRoot, [switch]$Quiet)
$ErrorActionPreference = 'Stop'
try {
  $exe = Join-Path $Folder 'Rivals Mods Suite.exe'; $ico = Join-Path $Folder 'resources\app\icon.ico'
  if (-not (Test-Path $exe)) { throw "Rivals Mods Suite.exe was not found in $Folder" }
  if (-not (Test-Path $ico)) { throw "resources\app\icon.ico was not found (install the latest patch first)" }
  if (Get-Process -Name 'Rivals Mods Suite' -ErrorAction SilentlyContinue) { throw 'Rivals Mods Suite is running. Close it and run this again.' }
  $tool = Join-Path $env:TEMP 'rcedit-x64.exe'
  if (-not (Test-Path $tool)) {
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest 'https://github.com/electron/rcedit/releases/download/v2.0.0/rcedit-x64.exe' -OutFile "$tool.part"
    Move-Item "$tool.part" $tool -Force
  }
  & $tool $exe --set-icon $ico
  if ($LASTEXITCODE -ne 0) { throw "rcedit failed (code $LASTEXITCODE)" }
  try { & "$env:SystemRoot\System32\ie4uinit.exe" -show } catch { }
  Write-Host 'Done: Rivals Mods Suite.exe now has the logo. If Explorer still shows the old picture, restart Explorer or sign out and in again (Windows caches icons).'
} catch {
  Write-Host ("Icon not changed: " + $_.Exception.Message)
  if (-not $Quiet) { exit 1 }
}
