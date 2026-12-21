# Offer KITE as a choice. Windows and the user keep control of the default.
$ErrorActionPreference = 'Stop'
$root = [Microsoft.Win32.Registry]::CurrentUser
$exe = $env:KITE_LINK_EXE
$key = $root.CreateSubKey('Software\Classes\KITE.Apk')
$key.SetValue('', 'Android package')
$key.CreateSubKey('DefaultIcon').SetValue('', ('"{0}",0' -f $exe))
$key.CreateSubKey('shell\open\command').SetValue('', ('"{0}" "%1"' -f $exe))
$root.CreateSubKey('Software\Classes\.apk\OpenWithProgids').SetValue('KITE.Apk', [byte[]]@(), [Microsoft.Win32.RegistryValueKind]::None)
$cap = $root.CreateSubKey('Software\KITE\Capabilities')
$cap.SetValue('ApplicationName','KITE')
$cap.SetValue('ApplicationDescription','Open APKs in KITE Core or Android Emulator')
$cap.CreateSubKey('FileAssociations').SetValue('.apk','KITE.Apk')
$root.CreateSubKey('Software\RegisteredApplications').SetValue('KITE','Software\KITE\Capabilities')
Start-Process 'ms-settings:defaultapps'
