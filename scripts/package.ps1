param([switch]$Release)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$profileName=if($Release){'release'}else{'debug'}
[string[]]$flags=if($Release){@('--release')}else{@()}
cargo.exe build --locked --bin tempo @flags
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item "target/$profileName/tempo.exe" dist/Tempo.exe
$env:TEMPO_BINARY=(Resolve-Path dist/Tempo.exe).Path
if($env:TEMPO_SIGN_CERT_SHA1){signtool sign /sha1 $env:TEMPO_SIGN_CERT_SHA1 /fd SHA256 dist/Tempo.exe}
rustc --edition 2024 -C strip=symbols scripts/setup.rs -o dist/Tempo-Setup.exe
if($env:TEMPO_SIGN_CERT_SHA1){signtool sign /sha1 $env:TEMPO_SIGN_CERT_SHA1 /fd SHA256 dist/Tempo-Setup.exe}
$env:TEMPO_INSTALL_TEST=(New-Item -ItemType Directory -Force .tools/installer-test).FullName
try {
  ./dist/Tempo-Setup.exe
  if((Get-FileHash dist/Tempo.exe).Hash -ne (Get-FileHash .tools/installer-test/Tempo/Tempo.exe).Hash){throw 'Installer verification failed'}
} finally {Remove-Item Env:TEMPO_INSTALL_TEST}
