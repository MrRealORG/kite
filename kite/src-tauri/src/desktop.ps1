$ErrorActionPreference = 'Stop'
$desktop = [Environment]::GetFolderPath('DesktopDirectory')
if (!$desktop) { throw 'Desktop not found.' }
$base = Join-Path $desktop $env:KITE_LINK_NAME
$path = "$base.lnk"
$i = 1
while (Test-Path -LiteralPath $path) {
  $i++
  $path = "$base ($i).lnk"
}
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($path)
$link.TargetPath = $env:KITE_LINK_EXE
$link.WorkingDirectory = [IO.Path]::GetDirectoryName($env:KITE_LINK_EXE)
if ($env:KITE_LINK_ID) { $link.Arguments = '--kite-app ' + $env:KITE_LINK_ID }
$link.IconLocation = $env:KITE_LINK_EXE + ',0'
$link.Save()
if (!(Test-Path -LiteralPath $path)) { throw 'Could not create the shortcut.' }
