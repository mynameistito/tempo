$ErrorActionPreference = 'Stop'
$rev = '974f808cfceb4dee911c2a258c42007a3c206d69'
if (!(Test-Path .tools/rune/.git)) {
 git init .tools/rune
 git -C .tools/rune fetch --depth 1 https://github.com/anomalyco/rune $rev
 git -C .tools/rune checkout --detach FETCH_HEAD
}
if ((git -C .tools/rune rev-parse HEAD) -ne $rev) {throw 'Rune revision mismatch'}
