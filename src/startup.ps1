# Embedded in the app. This script runs only for an approved settings change.
$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$sid = $identity.User.Value
$name = "BetterMute-$sid"
$root = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) $name
$target = Join-Path $root 'BetterMute.exe'
$source = [Diagnostics.Process]::GetProcessById([int]$env:BM_PARENT).MainModule.FileName
$service = New-Object -ComObject Schedule.Service
$service.Connect()
$folder = $service.GetFolder('\')
$old = $folder.GetTasks(1) | Where-Object Name -eq $name
if ($old -and ($old.Definition.Actions.Item(1).Path -ne $target)) {
    throw 'A different task already owns this name.'
}
if ($env:BM_MODE -eq 'off') {
    if ($old) { $folder.DeleteTask($name, 0) }
    if ($folder.GetTasks(1) | Where-Object Name -eq $name) { throw 'Task still present' }
    exit 0
}
if ($env:BM_MODE -ne 'on') { throw 'Invalid mode' }
[void][IO.Directory]::CreateDirectory($root)
if ((Get-Item -LiteralPath $root -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
    throw 'Invalid installation folder'
}
# Use a fresh file and rename it. Never overwrite a link or run a writable user copy at logon.
if ($source -ne $target) {
    $temp = Join-Path $root ([IO.Path]::GetRandomFileName())
    try {
        [IO.File]::Copy($source,$temp)
        if ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $temp).Hash) {
            throw 'Copy verification failed'
        }
        if (Test-Path -LiteralPath $target) { [IO.File]::Delete($target) }
        [IO.File]::Move($temp,$target)
        [IO.File]::WriteAllText((Join-Path $root 'source.txt'),$source)
    } finally { [IO.File]::Delete($temp) }
}
$task = $service.NewTask(0)
$task.RegistrationInfo.Description = 'Start BetterMute in the notification area for this user.'
$task.Principal.UserId = $sid
$task.Principal.LogonType = 3 # Interactive token, no stored credentials
$task.Principal.RunLevel = 1 # Highest available
$task.Settings.ExecutionTimeLimit = 'PT0S'
$task.Settings.DisallowStartIfOnBatteries = $false
$task.Settings.StopIfGoingOnBatteries = $false
$task.Settings.MultipleInstances = 2
$trigger = $task.Triggers.Create(9) # At logon
$trigger.UserId = $sid
$action = $task.Actions.Create(0)
$action.Path = $target
$action.WorkingDirectory = $root
$action.Arguments = '--startup --scheduled'
$registered = $folder.RegisterTaskDefinition($name,$task,6,$sid,$null,3)
if (!$registered.Enabled -or $registered.Definition.Principal.RunLevel -ne 1 -or
    $registered.Definition.Actions.Item(1).Path -ne $target) { throw 'Task verification failed' }
