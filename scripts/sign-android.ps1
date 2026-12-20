# Called only after the native release build. Keep provider credentials out of Gradle.
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
if (!$env:TEMPO_STORE_PASSWORD -or !$env:TEMPO_FIREBASE_CONFIG) {throw 'Missing signing or Firebase configuration'}
$config=$env:TEMPO_FIREBASE_CONFIG | ConvertFrom-Json
if ($config.TEMPO_FIREBASE_PROJECT -ne 'tempo-clock') { throw 'Unexpected Firebase project' }
$env:TEMPO_KEY_ALIAS='tempo'
$env:TEMPO_KEY_PASSWORD=$env:TEMPO_STORE_PASSWORD
foreach ($name in 'TEMPO_FIREBASE_APP_ID','TEMPO_FIREBASE_CLIENT_KEY','TEMPO_FIREBASE_PROJECT','TEMPO_FIREBASE_SENDER'){
 if(!$config.$name){throw "Missing $name"}
 [Environment]::SetEnvironmentVariable($name,$config.$name,'Process')
}
$temporary=$null
if ($env:GITHUB_ACTIONS -eq 'true'){
 $temporary=Join-Path $env:RUNNER_TEMP ("tempo-"+[Guid]::NewGuid()+".p12")
 [IO.File]::WriteAllBytes($temporary,[Convert]::FromBase64String($env:TEMPO_KEYSTORE_BASE64))
 $env:TEMPO_KEYSTORE=$temporary
} else {
 $env:TEMPO_KEYSTORE=Join-Path $env:LOCALAPPDATA 'TempoSigning/tempo-release.p12'
}
try {
 if (!(Test-Path -LiteralPath $env:TEMPO_KEYSTORE)){throw 'Signing key unavailable'}
 $env:TEMPO_KEYSTORE_BASE64=$null
 $env:TEMPO_FIREBASE_CONFIG=$null
 Push-Location apps/android
 try { ./gradlew.bat --no-daemon assembleRelease } finally {Pop-Location}
 New-Item -ItemType Directory -Force dist |Out-Null
 Copy-Item apps/android/build/outputs/apk/release/Tempo-release.apk dist/Tempo.apk
 & "$env:ANDROID_HOME/build-tools/35.0.0/apksigner.bat" verify --verbose dist/Tempo.apk
} finally {
 if($temporary){Remove-Item -LiteralPath $temporary}
 foreach ($name in 'TEMPO_KEY_PASSWORD','TEMPO_STORE_PASSWORD','TEMPO_FIREBASE_CLIENT_KEY','TEMPO_KEYSTORE') {
    [Environment]::SetEnvironmentVariable($name,$null,'Process')
 }
}
