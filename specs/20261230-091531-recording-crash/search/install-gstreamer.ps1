# The project's own installation steps (ci.yml), with the installation type to choose: `debug` adds the symbols.
param([string]$Type = 'devel')
$ErrorActionPreference = 'Stop'
$bin = 'C:\Program Files\gstreamer\1.0\msvc_x86_64\bin'
if (-not (Test-Path "$bin\pkg-config.exe")) {
  $name = "gstreamer-1.0-msvc-x86_64-$env:GST_VERSION.exe"
  $url = "https://gstreamer.freedesktop.org/data/pkg/windows/$env:GST_VERSION/msvc/$name"
  $file = "$env:RUNNER_TEMP\$name"
  foreach ($try in 1..12) {
    curl.exe --fail --location --silent --show-error --continue-at - --output $file $url
    if ($LASTEXITCODE -eq 0) { break }
    Write-Host "Download cut (curl $LASTEXITCODE), try $try"
    Start-Sleep -Seconds (10 * $try)
  }
  if ((Get-FileHash $file).Hash -ne $env:GST_SHA256) { throw 'GStreamer installer incomplete or changed' }
  $p = Start-Process $file -Wait -PassThru -ArgumentList '/VERYSILENT', '/NORESTART', '/ALLUSERS', "/TYPE=$Type"
  if ($p.ExitCode -ne 0) { throw "GStreamer installer exited with $($p.ExitCode)" }
  Remove-Item $file
}
$bin | Out-File -Append -Encoding utf8 $env:GITHUB_PATH
