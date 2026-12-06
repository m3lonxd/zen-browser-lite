# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.

[CmdletBinding()]
param(
  [string]$ZenExe = "",
  [Parameter(ValueFromRemainingArguments = $true)]
  [string[]]$BrowserArgs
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
  throw "Could not locate zen.exe. Pass -ZenExe <path-to-zen.exe>."
}

$hasProfileArg = $false
if ($BrowserArgs) {
  foreach ($arg in $BrowserArgs) {
    if ($arg -match '^(-P|-p|--profile|-profile|--ProfileManager|-ProfileManager)(=|$)') {
      $hasProfileArg = $true
      break
    }
  }
}

$env:MOZ_APP_REMOTINGNAME = "zen-lite"

$forwardArgs = @()
if (-not $hasProfileArg) {
  $profileDir = Join-Path $env:APPDATA "Zen Browser Lite\profile"
  New-Item -ItemType Directory -Force -Path $profileDir | Out-Null
  $forwardArgs += @("--profile", $profileDir)
}
if ($BrowserArgs) {
  $forwardArgs += $BrowserArgs
}

& $ZenExe @forwardArgs
exit $LASTEXITCODE
