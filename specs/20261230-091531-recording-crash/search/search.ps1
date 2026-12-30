# Runs one test binary many times and writes down how each run ended (task T005).
# A crash or a failed check never stops the runs; the counting job judges them.
param(
  [Parameter(Mandatory)][string]$Program,
  [Parameter(Mandatory)][int]$Runs,
  [Parameter(Mandatory)][string]$Machine,
  [Parameter(Mandatory)][string]$Out,
  # Given to the program, each time.
  [string[]]$Arguments = @(),
  # A run that hangs is ended and counted as such, so that it does not take the machine's 6 hours.
  [int]$LimitSeconds = 600
)
$ErrorActionPreference = 'Stop'
# The runner's programs inherit an error mode with which Windows keeps no record of a crash
# (SEM_NOGPFAULTERRORBOX, 2). What starts from here inherits it without that flag.
$mode = Add-Type -PassThru -Name ErrorMode -Namespace Win32 -MemberDefinition '
  [DllImport("kernel32.dll")] public static extern uint GetErrorMode();
  [DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint mode);'
$null = $mode::SetErrorMode($mode::GetErrorMode() -band -bnot 2)
$Program = (Resolve-Path $Program).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$table = Join-Path $Out "runs-$Machine.csv"
'machine,run,start,seconds,exit,kind' | Out-File -Encoding utf8 $table
foreach ($run in 1..$Runs) {
  $log = Join-Path $Out "run-$Machine-$run.log"
  $start = Get-Date
  $start_with = @{ FilePath = $Program; PassThru = $true; NoNewWindow = $true; RedirectStandardOutput = $log; RedirectStandardError = "$log.err" }
  if ($Arguments) { $start_with.ArgumentList = $Arguments }
  $p = Start-Process @start_with
  # Without the handle taken now, the exit code is lost once the process ends.
  $null = $p.Handle
  $ended = $p.WaitForExit($LimitSeconds * 1000)
  if (-not $ended) { $p.Kill(); $p.WaitForExit() }
  $seconds = [math]::Round(((Get-Date) - $start).TotalSeconds, 1)
  $exit = '0x{0:x8}' -f $p.ExitCode
  $kind = if (-not $ended) { 'hung' } elseif ($p.ExitCode -eq 0) { 'passed' }
    elseif ($p.ExitCode -eq 101) { 'check-failed' } else { 'crashed' }
  "$Machine,$run,$($start.ToUniversalTime().ToString('s')),$seconds,$exit,$kind" | Out-File -Append -Encoding utf8 $table
  if ($kind -eq 'passed') { Remove-Item $log, "$log.err" } else { Write-Host "run ${run}: $kind $exit after $seconds s" }
}
Import-Csv $table | Group-Object kind | ForEach-Object { Write-Host "$($_.Name): $($_.Count)" }
exit 0
