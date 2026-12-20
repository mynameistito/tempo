$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
./scripts/rune.ps1
cargo.exe fmt -p tempo -p tempo-domain -- --check
cargo.exe clippy --locked --workspace --all-targets --no-deps -- -D warnings
cargo.exe test --workspace --locked
bun.exe install --frozen-lockfile
bun.exe run lint
bun.exe run check
bun.exe run test
bun.exe build apps/worker/index.ts --target=browser --external cloudflare:workers --outfile=.tools/worker.mjs
node tests/workerd.mjs
cargo.exe build --locked --bin tempo
python tests/windows.py
./scripts/render.ps1
