$ErrorActionPreference='Stop'
$env:TEMPO_HOME=(New-Item -ItemType Directory -Force (Join-Path .tools ("window-lab-"+[guid]::NewGuid()))).FullName
$env:TEMPO_SILENT_TEST='1'
$exe=(Resolve-Path dist/Tempo.exe).Path
function Start-WindowTest {
 $p=Start-Process -FilePath $exe -WindowStyle Hidden -PassThru
 for($i=0;$i -lt 50;$i++) {
    $p.Refresh()
    if($p.HasExited){throw "window exited unexpectedly"}
    if($p.MainWindowHandle -ne 0){break}
    Start-Sleep -Milliseconds 300
 }
 $p
}
function Close-WindowTest($process){
 if ($process.CloseMainWindow()){if(!$process.WaitForExit(10000)){throw "close timed out"}}
 else{throw "No Rune window to close"}
}
try {
 $first=Start-WindowTest
 $first.Refresh()
 "Window title $($first.MainWindowTitle)"
 $duplicate=Start-Process -FilePath $exe -WindowStyle Hidden -PassThru
 if(!$duplicate.WaitForExit(6000)){throw 'Duplicate window'}
 "Second instance exited $($duplicate.ExitCode)"
 Start-Sleep 20
 $first.Refresh()
 $before=$first.TotalProcessorTime
 Start-Sleep 10
 $first.Refresh()
 "Main process CPU milliseconds in ten wall seconds $([math]::Round(($first.TotalProcessorTime-$before).TotalMilliseconds,1))"
 Close-WindowTest $first
 $helper=Get-CimInstance Win32_Process -Filter "Name='Tempo.exe'" | Where-Object {$_.ParentProcessId -eq $first.Id -and $_.CommandLine.Contains('--background')}
 if(!$helper){throw 'Scheduler exited with window'}
 'Scheduler survived window close'
 $second=Start-WindowTest
 Start-Sleep 3
 Close-WindowTest $second
 'Reopened and closed'
}finally{
 Get-CimInstance Win32_Process -Filter "Name='Tempo.exe'" | Where-Object {$_.ExecutablePath -eq $exe -and ($_.ProcessId -in @($first.Id,$second.Id,$duplicate.Id) -or $_.ParentProcessId -in @($first.Id,$second.Id))} | ForEach-Object {Stop-Process -Id $_.ProcessId}
}
