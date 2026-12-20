param([switch]$Release)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$env:ANDROID_NDK_HOME="$env:ANDROID_HOME/ndk/27.2.12479018"
[string[]]$flags=if ($Release) {@('--release')} else {@()}
cargo.exe ndk --platform 26 -t arm64-v8a -t x86_64 -o apps/android/src/main/jniLibs build --locked -p tempo --lib @flags
foreach ($abi in 'arm64-v8a','x86_64'){
    & "$env:ANDROID_NDK_HOME/toolchains/llvm/prebuilt/windows-x86_64/bin/llvm-strip.exe" --strip-unneeded "apps/android/src/main/jniLibs/$abi/libtempo.so"
}
