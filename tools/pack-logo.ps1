param([Parameter(Mandatory=$true)][string]$Destination)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$source = Join-Path $PSScriptRoot '../assets/branding/bahamut-lagoon-rwe.png'
$logo = [System.Drawing.Bitmap]::new((Resolve-Path $source).Path)
function Write-Bitmap($logo, $Destination) {
try {
    $area = [System.Drawing.Rectangle]::new(0,0,$logo.Width,$logo.Height)
    $data = $logo.LockBits($area, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppPArgb)
    try {
        if ($data.Stride -ne 4*$logo.Width) {throw 'Unexpected image stride'}
        $pixels = [byte[]]::new($data.Stride*$logo.Height + 8)
        [BitConverter]::GetBytes($logo.Width).CopyTo($pixels,0)
        [BitConverter]::GetBytes($logo.Height).CopyTo($pixels,4)
        [Runtime.InteropServices.Marshal]::Copy($data.Scan0,$pixels,8,$pixels.Length-8)
        [IO.File]::WriteAllBytes($Destination,$pixels)
    } finally { $logo.UnlockBits($data) }
} finally { $logo.Dispose() }

}
Write-Bitmap $logo $Destination
$footer = [System.Drawing.Bitmap]::new(1800,112)
$g = [System.Drawing.Graphics]::FromImage($footer)
$g.SmoothingMode = 'AntiAlias'
$family = [System.Drawing.FontFamily]::new('Segoe UI')
$outline = [System.Drawing.Pen]::new([System.Drawing.Color]::FromArgb(255,12,18,49),14)
$outline.LineJoin = 'Round'
$path = [System.Drawing.Drawing2D.GraphicsPath]::new()
$format = [System.Drawing.StringFormat]::new()
$format.Alignment = 'Center'
$format.LineAlignment = 'Center'
$text = ([char]169).ToString()+'1996 SQUARE     '+[char]169+'2026 Santolege'
$path.AddString($text,$family,1,92,[System.Drawing.RectangleF]::new(0,0,1800,112),$format)
$g.DrawPath($outline,$path)
$g.FillPath([System.Drawing.Brushes]::Cornsilk,$path)
$g.Dispose()
$path.Dispose()
$outline.Dispose()
$format.Dispose()
$family.Dispose()
Write-Bitmap $footer ([IO.Path]::ChangeExtension($Destination,'credits'))
