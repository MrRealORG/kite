$ErrorActionPreference = 'Stop'
try {
  $root = Join-Path $env:LOCALAPPDATA 'Kite\Runtime'
  $sdk = Join-Path $root 'sdk'
  $env:ANDROID_HOME = $sdk
  $env:ANDROID_SDK_ROOT = $sdk
  $env:ANDROID_USER_HOME = Join-Path $root 'user'
  $env:ANDROID_AVD_HOME = Join-Path $root 'avd'
  $tools = Join-Path $sdk 'cmdline-tools\latest'
  $jbr = Join-Path $env:ProgramFiles 'Android\Android Studio\jbr'
  if (Test-Path "$jbr\bin\java.exe") { $env:JAVA_HOME=$jbr }
  if (!(Test-Path "$env:JAVA_HOME\bin\java.exe") -and !(Get-Command java.exe -ErrorAction SilentlyContinue)) {
    throw 'Install a 64-bit JDK 17 or 21, then restart KITE and run setup again. Android Studio users can set JAVA_HOME to their jbr folder.'
  }
  Write-Host 'KITE | Android 15 virtual device' -ForegroundColor Cyan
  Write-Host 'Setup downloads several GB of Google Android SDK packages. Review the license prompts before accepting. Use Ctrl+C to cancel.'
  Write-Host "Folder  $root"
  if ((Read-Host 'Type YES to continue') -ne 'YES') { return }
  foreach ($dir in @($root,$sdk,$env:ANDROID_USER_HOME,$env:ANDROID_AVD_HOME,"$sdk\cmdline-tools")) {
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
  }
  if (!(Test-Path "$tools\bin\sdkmanager.bat")) {
    $temp = Join-Path $root ([guid]::NewGuid().ToString())
    New-Item -ItemType Directory -Path $temp | Out-Null
    try {
      $ProgressPreference='SilentlyContinue'
      Write-Host 'Getting command-line tools from Google...'
      Invoke-WebRequest -UseBasicParsing -Uri 'https://dl.google.com/android/repository/commandlinetools-win-13114758_latest.zip' -OutFile "$temp\tools.zip"
      if ((Get-FileHash -Algorithm SHA256 -LiteralPath "$temp\tools.zip").Hash -ne '98b565cb657b012dae6794cefc0f66ae1efb4690c699b78a614b4a6a3505b003') {throw 'Unexpected SDK tools checksum.'}
      Expand-Archive -LiteralPath "$temp\tools.zip" -DestinationPath $temp
      Move-Item -LiteralPath "$temp\cmdline-tools" -Destination $tools
    } finally {Remove-Item -Recurse -Force -LiteralPath $temp}
  }
  $image='system-images;android-35;google_apis;x86_64'
  & "$tools\bin\sdkmanager.bat" "--sdk_root=$sdk" 'platform-tools' 'emulator' 'build-tools;35.0.0' $image
  if ($LASTEXITCODE -ne 0 -or !(Test-Path "$sdk\system-images\android-35\google_apis\x86_64\system.img")) {throw 'SDK installation incomplete. Check Java, available space and SDK license choices.'}
  if (!(Test-Path "$env:ANDROID_AVD_HOME\KITE_35.ini")) {
    'no' | & "$tools\bin\avdmanager.bat" create avd -n KITE_35 -k $image -d pixel_2
    if ($LASTEXITCODE -ne 0) {throw 'Could not create KITE_35.'}
    $config=Join-Path $env:ANDROID_AVD_HOME 'KITE_35.avd\config.ini'
    if (Test-Path $config) {
      $lines=Get-Content -LiteralPath $config | Where-Object {$_ -notmatch '^(hw.lcd.(width|height|density)|hw.ramSize|hw.cpu.ncore|skin.name|skin.path)\s*='}
      $lines += @('hw.lcd.width=720','hw.lcd.height=1280','hw.lcd.density=320','hw.ramSize=3072','hw.cpu.ncore=2','skin.name=720x1280','skin.path=_no_skin')
      [IO.File]::WriteAllLines($config,[string[]]$lines,[Text.UTF8Encoding]::new($false))
    }
  }
  & "$sdk\emulator\emulator.exe" -accel-check
  if ($LASTEXITCODE -ne 0) {throw 'Enable CPU virtualization and Windows Hypervisor Platform, then restart Windows.'}
  Write-Host 'Ready. Return to KITE and open your APK.' -ForegroundColor Green
} catch {
  Write-Host $_.Exception.Message -ForegroundColor Red
} finally {
  Read-Host 'Press Enter to close setup' | Out-Null
}
