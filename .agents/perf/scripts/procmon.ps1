# Samples CPU% (of whole machine) and memory of the local Worker runtime (workerd) every 2 s until -Seconds elapse.
param([int]$Seconds = 60, [string]$Out, [string]$Name = 'workerd')
$cores = [Environment]::ProcessorCount
$rows = New-Object System.Collections.Generic.List[object]
$prev = @{}
$end = (Get-Date).AddSeconds($Seconds)
while ((Get-Date) -lt $end) {
  $t = Get-Date
  $ps = Get-Process -Name $Name -ErrorAction SilentlyContinue
  $cpu = 0; $ws = 0; $priv = 0
  foreach ($p in $ps) {
    $c = $p.TotalProcessorTime.TotalSeconds
    if ($prev.ContainsKey($p.Id)) { $cpu += $c - $prev[$p.Id].c; $dt = ($t - $prev[$p.Id].t).TotalSeconds }
    $prev[$p.Id] = @{ c = $c; t = $t }
    $ws += $p.WorkingSet64; $priv += $p.PrivateMemorySize64
  }
  if ($dt) { $rows.Add([pscustomobject]@{ t = $t.ToString('HH:mm:ss'); cpuPctOfMachine = [math]::Round($cpu / $dt / $cores * 100, 1); cpuCores = [math]::Round($cpu / $dt, 2); wsMB = [math]::Round($ws / 1MB, 1); privMB = [math]::Round($priv / 1MB, 1); procs = @($ps).Count }) }
  Start-Sleep -Seconds 2
}
$rows | Export-Csv -Path $Out -NoTypeInformation -Encoding UTF8
