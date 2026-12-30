# Writes beside each full dump what it shows: the place of the crash and every thread, with GStreamer's symbols.
param([Parameter(Mandatory)][string]$Dumps, [Parameter(Mandatory)][string]$Tests)
$cdb = 'C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe'
$folders = (Get-ChildItem 'C:\Program Files\gstreamer' -Recurse -Filter *.pdb).DirectoryName | Sort-Object -Unique
$symbols = (@((Resolve-Path $Tests).Path) + $folders + 'srv*C:\symbols*https://msdl.microsoft.com/download/symbols') -join ';'
foreach ($dump in Get-ChildItem $Dumps -Filter *.dmp) {
  & $cdb -z $dump.FullName -y $symbols -lines -c '.ecxr; r; kn 60; !heap -s; ~*kn 60; lm; q' | Out-File -Encoding utf8 "$($dump.FullName).txt"
}
exit 0
