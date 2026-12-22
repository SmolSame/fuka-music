# Opens Fuka on a Windows machine the way a person would, walks through the settings and changes one
# over and over, and fails when the window stops answering, the app quits, or its memory keeps
# growing. The build runs it on GitHub's machine, which has no sound device and no graphics card.
# $More is another script to run in the open app afterwards, with everything here at its hand.
param([Parameter(Mandatory)][string]$Exe, [string]$Seen = 'seen', [int]$Rounds = 100, [string]$More, [switch]$Told)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Win {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsHungAppWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@
[Win]::SetProcessDPIAware() | Out-Null
$Seen = (New-Item -ItemType Directory -Force $Seen).FullName

function Keys($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys) }
function Shot($name) {
  $size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = New-Object System.Drawing.Bitmap $size.Width, $size.Height
  $canvas = [System.Drawing.Graphics]::FromImage($image)
  $canvas.CopyFromScreen(0, 0, 0, 0, $image.Size); $canvas.Dispose()
  $image.Save("$Seen\$name.png"); $image.Dispose()
}
function Find($name) {
  $root = [System.Windows.Automation.AutomationElement]::FromHandle($window)
  $named = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::NameProperty), $name
  $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $named) |
    Where-Object { -not $_.Current.BoundingRectangle.IsEmpty }
}
function Press($element) {
  $box = $element.Current.BoundingRectangle
  $x = [int]($box.X + $box.Width / 2); $y = [int]($box.Y + $box.Height / 2)
  if ($Told) { Write-Host "press '$($element.Current.Name)' at $x,$y of $box" }
  # the pointer has to be seen moving for the window to know what it is over
  [Win]::SetCursorPos($x - 3, $y) | Out-Null; [Win]::mouse_event(1, 1, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60
  [Win]::SetCursorPos($x, $y) | Out-Null; [Win]::mouse_event(1, 1, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60
  [Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60
  [Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
}
function Need($name) {
  $found = Find $name | Select-Object -First 1
  if (-not $found) { throw "'$name' is not on the screen" }
  $found
}
function Cost($when) {
  if ($app.HasExited) { throw "the app quit: $when" }
  $app.Refresh()
  $own = $app.PrivateMemorySize64 / 1MB
  $line = '{0,-24} own {1,6:n1} MB  in RAM {2,6:n1} MB  handles {3,5}  threads {4,3}' -f $when, $own, ($app.WorkingSet64 / 1MB), $app.HandleCount, $app.Threads.Count
  Add-Content -Encoding utf8 "$Seen\cost.txt" $line; Write-Host $line
  if ([Win]::IsHungAppWindow($window)) { throw "the window stopped answering: $when" }
  $own
}

# a library of one silent minute, since the welcome screen asks for a folder
$songs = Join-Path ([System.IO.Path]::GetPathRoot($env:SystemRoot)) 'fuka-songs'
New-Item -ItemType Directory -Force $songs | Out-Null
$out = New-Object System.IO.BinaryWriter ([System.IO.File]::Create("$songs\still.wav"))
$ascii = [Text.Encoding]::ASCII; $rate = 8000; $length = $rate * 60 * 2
$out.Write($ascii.GetBytes('RIFF')); $out.Write([int](36 + $length)); $out.Write($ascii.GetBytes('WAVEfmt '))
$out.Write([int]16); $out.Write([int16]1); $out.Write([int16]1); $out.Write([int]$rate); $out.Write([int]($rate * 2))
$out.Write([int16]2); $out.Write([int16]16); $out.Write($ascii.GetBytes('data')); $out.Write([int]$length)
$out.Write((New-Object byte[] $length)); $out.Close()

$app = Start-Process -PassThru (Resolve-Path $Exe).Path
try {
  # Windows' own folder dialog now and then never gets past listing its first folder on a machine
  # that has just been made, and stays that way however often the app is started. The app is then
  # told of the folder in its settings, and goes past the welcome screen by itself
  for ($try = 1; ; $try++) {
    Start-Sleep 20
    $app.Refresh()
    # kept, since a process has only one main window by Windows' account, and the mini player is another
    $window = $app.MainWindowHandle
    Cost 'started' | Out-Null
    [Win]::SetForegroundWindow($window) | Out-Null
    # the names are only there some time after they are first asked for
    for ($wait = 0; $wait -lt 15 -and -not (Find 'Continue offline') -and -not (Find 'Settings'); $wait++) { Start-Sleep 1 }
    # the dialog does not always take the first answer, so it is asked for until the app is in
    for ($ask = 1; $ask -le 4 -and -not (Find 'Settings'); $ask++) {
      if (Find 'Cancel') { Keys '{ESC}'; Start-Sleep 2 }
      Press (Need 'Continue offline')
      for ($wait = 0; $wait -lt 15 -and -not (Find 'Cancel'); $wait++) { Start-Sleep 1 }
      Shot "dialog-$try-$ask"
      if (-not (Find 'Cancel')) { break }
      Start-Sleep 2; Keys "$songs{ENTER}"; Start-Sleep 4; Shot "folder-$try-$ask"
      # the folder is open in the dialog now, and its button takes it
      $take = Find 'Select Folder' | Where-Object { $_.Current.BoundingRectangle.Height -lt 40 } | Select-Object -Last 1
      if ($take) { Press $take }
      Start-Sleep 8
    }
    if (Find 'Settings') { break }
    if ($try -eq 2) { throw 'the welcome screen does not go away' }
    Write-Host 'the folder dialog of Windows did not open, going on without it'
    $app.Kill(); $app.WaitForExit()
    New-Item -ItemType Directory -Force "$env:APPDATA\fuka" | Out-Null
    [IO.File]::WriteAllText("$env:APPDATA\fuka\settings.toml", "[general]`nprovider = 'local'`n[library]`nfolders = ['$songs']`n")
    $app = Start-Process -PassThru (Resolve-Path $Exe).Path
  }
  Shot 'home'
  Keys '^,'; Start-Sleep 4

  foreach ($tab in 'General', 'Music sources', 'Storage', 'Appearance', 'Player', 'Screensaver', 'Lyrics', 'Playback', 'Sound', 'Connections', 'Keybinds', 'About', 'Liquid glass') {
    Press (Need $tab); Start-Sleep 2; Shot $tab; Cost $tab | Out-Null
  }
  # the switch shares its name with the tab, and is looked at rather than measured, since this
  # machine draws the glass without a graphics card
  function Glass {
    Find 'Liquid glass' | Where-Object { $_.Current.ControlType -ne [System.Windows.Automation.ControlType]::TabItem } | Select-Object -Last 1
  }
  if ($glass = Glass) {
    Press $glass; Start-Sleep 5; Shot 'glass-on'
    Press (Need 'Appearance'); Start-Sleep 3; Shot 'glass-appearance'
    Press (Need 'Liquid glass'); Start-Sleep 3
    if ($glass = Glass) { Press $glass; Start-Sleep 3 }
    Shot 'glass-off'
  } else { Write-Host 'the liquid glass switch was not found' }
  if (Find 'Controls side') { throw 'Controls side is back' }

  # the search puts the switch on the screen
  Keys '/'; Start-Sleep 1; Keys 'show time left'; Start-Sleep 2; Keys '{ENTER}'; Start-Sleep 2
  Press (Need 'Show time left'); Start-Sleep 3; Shot 'switch'
  $file = "$env:APPDATA\fuka\settings.toml"
  $before = Cost 'before switching'
  $saved = 0
  $was = Get-Content -Raw $file
  for ($round = 1; $round -le $Rounds; $round++) {
    Press (Find 'Show time left' | Select-Object -Last 1)
    # the file is written a moment later, and a change that is late would hide the next one
    Start-Sleep -Milliseconds 600
    for ($wait = 0; $wait -lt 24; $wait++) {
      Start-Sleep -Milliseconds 100
      $now = Get-Content -Raw $file
      if ($now -ne $was) { $saved++; break }
    }
    $was = $now
    if ($round % 25 -eq 0) { $after = Cost "$round switches" }
  }
  Shot 'after'
  Write-Host "$saved of $Rounds switches reached the settings file"
  if ($saved -lt $Rounds * 0.9) { throw 'changes do not reach the settings file' }
  if ($after -gt $before + 40) { throw "the memory grew from $before to $after MB" }
  if ($More) { . (Resolve-Path $More).Path }
  Start-Sleep 45
} finally {
  Shot 'end'
  $log = "$env:LOCALAPPDATA\fuka\fuka.log"
  if (Test-Path $log) { Copy-Item $log $Seen }
  if (-not $app.HasExited) { $app.Kill() }
}
$log = Get-Content "$Seen\fuka.log"
if ($log -match ' panic: ') { throw 'the log has a panic' }
foreach ($line in 'Using GPU', 'the computer has') {
  if (-not ($log -match $line)) { throw "the log lacks '$line'" }
}
$log -match 'Using GPU|the computer has' | Write-Host
