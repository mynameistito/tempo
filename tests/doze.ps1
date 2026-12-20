# Use only the disposable TempoLab AVD with the 30s quick timer visible at the supplied coordinates.
param([int]$X=114,[int]$Y=993)
$d='emulator-5576'
if ((adb -s $d emu avd name |Select-Object -First 1).Trim() -ne 'TempoLab'){throw 'Wrong emulator'}
try{
 adb -s $d shell input tap $X $Y
 Start-Sleep 2
 $alarm=adb -s $d shell dumpsys alarm |Select-String 'ELAPSED_WAKEUP.*nz.tempo' -Context 0,2
 if(!$alarm){throw 'Start a short timer first'}
 $alarm|ForEach-Object {$_.ToString()}
 adb -s $d shell input keyevent 3
 Start-Sleep 2
 adb -s $d shell am kill nz.tempo
 adb -s $d shell input keyevent 223
 adb -s $d shell dumpsys battery unplug
 Start-Sleep 2
 adb -s $d shell dumpsys deviceidle force-idle deep
 $idle=adb -s $d shell dumpsys deviceidle|Select-String 'mState=|mScreenOn|mCharging|mForceIdle'|ForEach-Object {$_.Line}
 $idle
 if(!($idle -match "mState=IDLE")){throw "Did not reach deep idle"}
 Start-Sleep 29
 $service=adb -s $d shell dumpsys activity services nz.tempo|Select-String 'isForeground|ServiceRecord'|ForEach-Object {$_.Line}
 $focus=adb -s $d shell dumpsys window|Select-String 'mCurrentFocus'|ForEach-Object {$_.Line}
 $service
 $focus
 if(!($service -match "isForeground=true") -or !($focus -match "nz.tempo.Ringing")){throw "No foreground alarm screen"}
}finally{
 adb -s $d shell dumpsys deviceidle unforce
 adb -s $d shell dumpsys battery reset
}
