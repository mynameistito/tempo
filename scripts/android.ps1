./scripts/native-android.ps1
Push-Location apps/android
try { .\gradlew.bat assembleDebug; if($LASTEXITCODE){throw "APK assembly failed"} } finally { Pop-Location }
New-Item -ItemType Directory -Force dist |Out-Null
Copy-Item apps/android/build/outputs/apk/debug/Tempo-debug.apk dist/Tempo-debug.apk
