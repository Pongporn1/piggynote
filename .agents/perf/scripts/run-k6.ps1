# Runs k6 scenarios against the LOCAL perf Worker only, with workerd CPU/RAM sampling alongside.
param([string[]]$Scenarios = @('vu1','vu10','vu50','vu100','ramp','spike','stress'), [string]$Soak = '30m')
$ErrorActionPreference = 'Continue'
$k6 = 'C:\Program Files\k6\k6.exe'
$res = (Resolve-Path "$PSScriptRoot\..\results").Path
New-Item -ItemType Directory -Force "$res\k6" | Out-Null
$dur = @{ vu1 = 30; vu10 = 60; vu50 = 60; vu100 = 60; ramp = 135; spike = 70; stress = 180 }
foreach ($s in $Scenarios) {
  $secs = if ($s -eq 'soak') { [int]([timespan]::Parse("00:" + $Soak.TrimEnd('m') + ":00")).TotalSeconds } else { $dur[$s] }
  $mon = Start-Process pwsh -ArgumentList '-NoProfile', '-File', "$PSScriptRoot\procmon.ps1", '-Seconds', ($secs + 4), '-Out', "$res\k6\workerd-$s.csv" -PassThru -WindowStyle Hidden
  & $k6 run --quiet --no-color -e SCEN=$s -e SOAK=$Soak -e OUT="$res\k6" "$PSScriptRoot\k6-local.js" *> "$res\k6\k6-$s.log"
  "$s exit=$LASTEXITCODE"
  $mon | Wait-Process -Timeout 30 -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 10   # cool-down between scenarios
}
