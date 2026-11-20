# Samples Windows performance counters once per second for a set of Chrome PIDs.
#   GPU 3D engine utilisation per PID, GPU memory (dedicated/shared) per PID,
#   total CPU %, CPU "% Processor Performance" (frequency vs. base; drop => throttling), AC power state.
# Usage: pwsh -File sampler.ps1 -Pids 1,2,3 -Seconds 60 -Out file.csv
param([string]$Pids, [int]$Seconds = 60, [string]$Out)
$pidList = $Pids -split ',' | ForEach-Object { [int]$_ }
$rows = New-Object System.Collections.Generic.List[object]
$end = (Get-Date).AddSeconds($Seconds)
while ((Get-Date) -lt $end) {
  $t = Get-Date
  try {
    $c = Get-Counter -Counter '\GPU Engine(*engtype_3D)\Utilization Percentage', '\GPU Process Memory(*)\Dedicated Usage', '\GPU Process Memory(*)\Shared Usage', '\Processor(_Total)\% Processor Time', '\Processor Information(_Total)\% Processor Performance' -ErrorAction SilentlyContinue
    $s = $c.CounterSamples
    $row = [ordered]@{ t = $t.ToString('HH:mm:ss') }
    foreach ($p in $pidList) {
      $row["gpu3d_$p"] = [math]::Round((($s | Where-Object { $_.Path -like "*gpu engine(pid_$($p)_*" } | Measure-Object CookedValue -Sum).Sum), 2)
      $row["gpuDedMB_$p"] = [math]::Round((($s | Where-Object { $_.Path -like "*gpu process memory(pid_$($p)_*\dedicated usage" } | Measure-Object CookedValue -Sum).Sum) / 1MB, 1)
      $row["gpuShrMB_$p"] = [math]::Round((($s | Where-Object { $_.Path -like "*gpu process memory(pid_$($p)_*\shared usage" } | Measure-Object CookedValue -Sum).Sum) / 1MB, 1)
    }
    $row['gpu3d_all'] = [math]::Round((($s | Where-Object { $_.Path -like '*gpu engine(*' } | Measure-Object CookedValue -Sum).Sum), 2)
    $row['cpuTotalPct'] = [math]::Round((($s | Where-Object { $_.Path -like '*processor(_total)\% processor time' }).CookedValue), 2)
    $row['cpuPerfPct'] = [math]::Round((($s | Where-Object { $_.Path -like '*processor information(_total)\% processor performance' }).CookedValue), 1)
    $rows.Add([pscustomobject]$row)
  } catch {}
  $sleep = 1000 - ((Get-Date) - $t).TotalMilliseconds
  if ($sleep -gt 0) { Start-Sleep -Milliseconds $sleep }
}
$rows | Export-Csv -Path $Out -NoTypeInformation -Encoding UTF8
