$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$Exe = Join-Path $Root "target\release\BahamutLagoonRWE.exe"
$Icon = Join-Path $Root "assets\branding\bahamut-lagoon-rwe.ico"
$Desktop = [Environment]::GetFolderPath("Desktop")
$LinkPath = Join-Path $Desktop "Bahamut Lagoon RWE.lnk"

$WshShell = New-Object -ComObject WScript.Shell
$Shortcut = $WshShell.CreateShortcut($LinkPath)
$Shortcut.TargetPath = $Exe
$Shortcut.WorkingDirectory = $Root
$Shortcut.IconLocation = $Icon
$Shortcut.Description = "Bahamut Lagoon RUST Windows Edition (BahamutLagoonRWE)"
$Shortcut.Save()
Write-Host "Created Desktop shortcut: $LinkPath"
