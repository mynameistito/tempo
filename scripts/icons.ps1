# Build the original clock face at each native size. No fonts or external assets.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$dest = 'apps/android/src/main/res'
New-Item -ItemType Directory -Force "$dest/drawable-nodpi", "$dest/mipmap-anydpi-v26", 'apps/desktop/icons' | Out-Null
function Write-TempoFace([int]$Size, [string]$Path, [switch]$Adaptive) {
    $bitmap = [Drawing.Bitmap]::new($Size,$Size)
    $g = [Drawing.Graphics]::FromImage($bitmap)
    $g.SmoothingMode = 'AntiAlias'
    $g.ScaleTransform($Size/100.,$Size/100.)
    if ($Adaptive) {
        $g.TranslateTransform(18,18)
        $g.ScaleTransform(0.64,0.64)
    }
    $dial = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#B6C7FF'))
    $ink = [Drawing.Pen]::new([Drawing.ColorTranslator]::FromHtml('#182955'), 8)
    $ink.StartCap = $ink.EndCap = [Drawing.Drawing2D.LineCap]::Round
    $dot = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#516BCE'))
    $g.FillEllipse($dial,2,2,96,96)
    $g.DrawLines($ink,[Drawing.Point[]]@([Drawing.Point]::new(34,37),[Drawing.Point]::new(50,52),[Drawing.Point]::new(73,29)))
    $ink.Width = 3
    $g.DrawLine($ink,50,52,50,76)
    $g.FillEllipse($dot,44,46,12,12)
    $g.FillEllipse($dot,46,10,8,8)
    $bitmap.Save($Path,[Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose()
    $bitmap.Dispose()
    $ink.Dispose()
    $dot.Dispose()
    $dial.Dispose()
}
Write-TempoFace 432 "$dest/drawable-nodpi/tempo_face.png" -Adaptive
$sizes = @(16,24,32,48,64,128,256)
$images = foreach ($size in $sizes) {
    $path = "apps/desktop/icons/tempo-$size.png"
    Write-TempoFace $size $path
    ,([IO.File]::ReadAllBytes($path))
    if ($size -notin 32,128) { Remove-Item -LiteralPath $path }
}
$writer = [IO.BinaryWriter]::new([IO.File]::Create('apps/desktop/icons/tempo.ico'))
try {
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]$sizes.Count)
    $offset = 6 + $sizes.Count * 16
    for ($i = 0; $i -lt $sizes.Count; $i++) {
        $side = [byte]($sizes[$i] % 256)
        $writer.Write([byte[]]@($side,$side,0,0))
        $writer.Write([uint16]1)
        $writer.Write([uint16]32)
        $writer.Write([uint32]$images[$i].Length)
        $writer.Write([uint32]$offset)
        $offset += $images[$i].Length
    }
    foreach ($bytes in $images) { $writer.Write([byte[]]$bytes) }
} finally { $writer.Dispose() }
