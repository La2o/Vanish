Add-Type -AssemblyName System.Drawing
$folder = Join-Path $PSScriptRoot '..\icons'
New-Item -ItemType Directory -Path $folder -Force | Out-Null
$bitmap = [Drawing.Bitmap]::new(256,256)
$canvas = [Drawing.Graphics]::FromImage($bitmap)
$canvas.SmoothingMode = 'AntiAlias'
function Draw-Shape($color, $coords) {
    $points = for($i=0; $i -lt $coords.Count; $i+=2) { [Drawing.Point]::new($coords[$i],$coords[$i+1]) }
    $brush = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml($color))
    $canvas.FillPolygon($brush,[Drawing.Point[]]$points)
    $brush.Dispose()
}
$canvas.Clear([Drawing.ColorTranslator]::FromHtml('#112824'))
Draw-Shape '#EBFFF7' @(29,54,80,54,146,203,96,203)
Draw-Shape '#50DFB5' @(175,54,227,54,164,195,139,137)
$stream = [IO.MemoryStream]::new()
$bitmap.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
$writer = [IO.BinaryWriter]::new([IO.File]::Create((Join-Path $folder 'icon.ico')))
$writer.Write([byte[]]@(0,0,1,0,1,0,0,0,0,0,1,0,32,0))
$writer.Write([int]$stream.Length)
$writer.Write([int]22)
$writer.Write($stream.ToArray())
$writer.Dispose()
$stream.Dispose()
$canvas.Dispose()
$bitmap.Dispose()
