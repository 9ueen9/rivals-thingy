# Builds the portable "Rivals Mods Suite" app next to this script. Needs internet once (downloads Electron ~115 MB from GitHub).
# No Node.js / npm needed. Python 3.12 runs the swap engine; rivals-cli.exe (bundled in .\tools) reads the game and installs the mod.
$ErrorActionPreference = 'Stop'
try {
  [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
  $here = Split-Path -Parent $MyInvocation.MyCommand.Path
  $ver  = '33.2.1'
  $out  = $here          # Rivals Mods Suite.exe is created right here, next to Setup.bat
  $zip  = Join-Path $env:TEMP "electron-v$ver-win32-x64.zip"

  if (-not (Test-Path (Join-Path $here 'app\main.js')) -or -not (Test-Path (Join-Path $here 'engine\mrswap.py'))) {
    throw 'The "app" and "engine" folders must sit next to Setup.ps1. Extract the whole zip first (do not run Setup from inside the zip).'
  }

  if (Test-Path $zip) {
    # a half-downloaded file from an earlier try would break Expand-Archive
    try { Add-Type -AssemblyName System.IO.Compression.FileSystem; [IO.Compression.ZipFile]::OpenRead($zip).Dispose() }
    catch { Remove-Item $zip -Force }
  }
  if (-not (Test-Path $zip)) {
    Write-Host "Downloading Electron $ver (about 115 MB)..."
    $ProgressPreference = 'SilentlyContinue'
    $part = "$zip.part"
    Invoke-WebRequest "https://github.com/electron/electron/releases/download/v$ver/electron-v$ver-win32-x64.zip" -OutFile $part
    Move-Item $part $zip -Force
  }

  # re-running Setup: remove the previous unpack (never the source folders app / engine / tools)
  foreach ($old in @('resources', 'Rivals Mods Suite.exe', 'MR Swapper.exe', 'electron.exe')) { $p = Join-Path $out $old; if (Test-Path $p) { Remove-Item $p -Recurse -Force } }
  Write-Host 'Unpacking...'
  Expand-Archive $zip -DestinationPath $out -Force
  Rename-Item (Join-Path $out 'electron.exe') 'Rivals Mods Suite.exe'
  Remove-Item (Join-Path $out 'resources\default_app.asar') -Force -ErrorAction SilentlyContinue
  # trim: keep only the English language pack and drop the Chromium licence page (about 40 MB less on disk)
  $loc = Join-Path $out 'locales'
  if (Test-Path $loc) { Get-ChildItem $loc -Filter *.pak | Where-Object { $_.Name -ne 'en-US.pak' } | Remove-Item -Force -ErrorAction SilentlyContinue }
  Remove-Item (Join-Path $out 'LICENSES.chromium.html') -Force -ErrorAction SilentlyContinue
  Copy-Item (Join-Path $here 'app')    (Join-Path $out 'resources\app')    -Recurse
  Copy-Item (Join-Path $here 'engine') (Join-Path $out 'resources\engine') -Recurse
  if (Test-Path (Join-Path $here 'tools')) { Copy-Item (Join-Path $here 'tools') (Join-Path $out 'resources\tools') -Recurse }
  # the app logo on the exe itself (skipped quietly when offline)
  $ai = Join-Path $here 'Apply-Icon.ps1'; if (Test-Path $ai) { & $ai -Folder $out -Quiet }
  $cliOk = Test-Path (Join-Path $out 'resources\tools\rivals-cli.exe'); $dllOk = Test-Path (Join-Path $out 'resources\tools\oo2core_9_win64.dll')
  if ($cliOk -and $dllOk) { Write-Host 'rivals-cli.exe + oo2core_9_win64.dll + .usmap bundled.' } else { Write-Host 'Note: the tools folder (rivals-cli.exe, oo2core_9_win64.dll) is missing; choose your Rivals Toolkit folder in Settings.' -ForegroundColor Yellow }

  # Python check (the app also lets you pick another interpreter in Settings)
  $py = $null
  $tries = @(
    @{ exe = 'py';      args = @('-3.12', '-c', 'import sys;print(sys.version.split()[0])') },
    @{ exe = 'py';      args = @('-3',    '-c', 'import sys;print(sys.version.split()[0])') },
    @{ exe = 'python';  args = @('-c', 'import sys;print(sys.version.split()[0])') },
    @{ exe = 'python3'; args = @('-c', 'import sys;print(sys.version.split()[0])') }
  )
  foreach ($t in $tries) {
    try {
      $v = & $t.exe @($t.args) 2>$null
      if ($LASTEXITCODE -eq 0 -and $v) { $py = "$($t.exe) -> Python $v"; break }
    } catch {}
  }
  if ($py) { Write-Host "Python found: $py" } else { Write-Host 'WARNING: Python was not found on PATH. Install Python 3.12 (tick "Add python.exe to PATH") or choose it in the app under Settings > Python.' -ForegroundColor Yellow }

  Write-Host ''
  Write-Host "Done. Run: $out\Rivals Mods Suite.exe  (it uses the rivals-cli, usmap, oo2core and hero list from this zip; the old MR Swapper.exe was removed, and your settings move over on the first start)" -ForegroundColor Green
} catch {
  Write-Host ''
  Write-Host "Setup failed: $($_.Exception.Message)" -ForegroundColor Red
}
