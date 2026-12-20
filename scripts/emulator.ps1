param([string]$Serial='emulator-5576')
if (!$Serial.StartsWith('emulator-')) {throw "Use an isolated emulator"}
Push-Location apps/android
try {
 .\gradlew.bat assembleDebug
 if ($LASTEXITCODE) { throw "APK build failed" }
 adb -s $Serial install -r build/outputs/apk/debug/Tempo-debug.apk
 adb -s $Serial shell pm grant nz.tempo android.permission.POST_NOTIFICATIONS
 adb -s $Serial shell am start -W nz.tempo/.Main
}finally{Pop-Location}
