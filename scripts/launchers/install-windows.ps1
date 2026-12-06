# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.

[CmdletBinding()]
param(
  [string]$ZenExe = "",
  [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Zen Browser Lite")
)

$ErrorActionPreference = "Stop"

if (-not $ZenExe) {
  $candidates = @(
    (Join-Path $PSScriptRoot "zen.exe"),
    (Join-Path (Split-Path -Parent $PSScriptRoot) "zen.exe"),
    (Join-Path $env:ProgramFiles "Zen Browser\zen.exe"),
    (Join-Path ${env:ProgramFiles(x86)} "Zen Browser\zen.exe"),
    (Join-Path $env:LOCALAPPDATA "Zen Browser\zen.exe")
  ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) }

  $ZenExe = $candidates | Select-Object -First 1
}

if (-not $ZenExe -or -not (Test-Path -LiteralPath $ZenExe)) {
  throw "Could not locate zen.exe. Extract portable zip or run the installer first, or pass -ZenExe <path>."
}

$ZenExe = (Resolve-Path -LiteralPath $ZenExe).Path
$launcherSrc = Join-Path $PSScriptRoot "zen-lite.ps1"
if (-not (Test-Path -LiteralPath $launcherSrc)) {
  throw "Expected launcher script alongside installer: $launcherSrc"
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
$installedLauncher = Join-Path $InstallDir "zen-lite.ps1"
Copy-Item -LiteralPath $launcherSrc -Destination $installedLauncher -Force

$shell = New-Object -ComObject WScript.Shell
$shortcutTargets = @(
  (Join-Path ([Environment]::GetFolderPath("Programs")) "Zen Browser Lite.lnk"),
  (Join-Path ([Environment]::GetFolderPath("Desktop")) "Zen Browser Lite.lnk")
)

foreach ($lnkPath in $shortcutTargets) {
  $sc = $shell.CreateShortcut($lnkPath)
  $sc.TargetPath = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
  $sc.Arguments = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$installedLauncher`" -ZenExe `"$ZenExe`""
  $sc.WorkingDirectory = Split-Path -Parent $ZenExe
  $sc.IconLocation = "$ZenExe,0"
  $sc.Description = "Zen Browser Lite (Low Memory + Rust Core)"
  $sc.Save()
}

Write-Host "Installed Zen Browser Lite launcher to: $installedLauncher"
Write-Host "Shortcuts created (isolated profile + MOZ_APP_REMOTINGNAME=zen-lite)."
