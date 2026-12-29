$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$base = 'https://github.com/elitecdog/bettermute-releases/releases'
function Read-Release {
    $web = New-Object Net.WebClient
    try { $web.DownloadString("$base/latest/download/version.txt").Trim() }
    finally { $web.Dispose() }
}
function Receive-App($version, $file) {
    $web = New-Object Net.WebClient
    try { $web.DownloadFile("$base/download/v$version/BetterMute.exe", $file) }
    finally { $web.Dispose() }
}
function Set-Link($path, $argsText) {
    $shortcut = $shell.CreateShortcut($path)
    $shortcut.TargetPath = $exe
    $shortcut.WorkingDirectory = $folder
    $shortcut.Arguments = $argsText
    $shortcut.Save()
}
function Install-App {
    $manifest = Read-Release
    if ($manifest -notmatch '^(\d+\.\d+\.\d+) ([a-f0-9]{64})$') { throw 'Invalid release information.' }
    $version = [version]$Matches[1]
    $hash = $Matches[2]
    $record = Join-Path $folder 'version.txt'
    $exe = Join-Path $folder 'Better Mute.exe'
    $current = $null
    if ((Test-Path -LiteralPath $record) -and (Test-Path -LiteralPath $exe)) {
        $current = [version]([IO.File]::ReadAllText($record).Trim())
        if ($current -gt $version) { return "Version $current is newer than the latest public release." }
    }
    $links = @($startup, $programs) | ForEach-Object {
        if (!$_) { throw 'Cannot locate Windows shortcuts folder.' }
        $link = Join-Path $_ 'Better Mute.lnk'
        if ((Test-Path -LiteralPath $link) -and ($shell.CreateShortcut($link).TargetPath -ne $exe)) {
            throw "Another installation owns $link. Remove its shortcut before continuing."
        }
        $link
    }
    $replace = !(Test-Path -LiteralPath $exe) -or ((Get-FileHash -LiteralPath $exe).Hash -ne $hash)
    if ($replace) {
        $temp = Join-Path $folder ([IO.Path]::GetRandomFileName())
        try {
            Receive-App $version $temp
            if ((Get-FileHash -LiteralPath $temp).Hash -ne $hash) { throw 'Download failed SHA-256 verification.' }
            while ($true) {
                try {
                    $lock = [IO.File]::Open((Join-Path $folder 'instance.lock'), 'OpenOrCreate', 'Write', 'None')
                    break
                } catch [IO.IOException] {
                    if ($shell.Popup('Choose Exit Better Mute in the app to restore audio, then click Retry.',0,'BetterMute Setup',53) -ne 4) { return 'Update cancelled.' }
                }
            }
            try {
                if (Test-Path -LiteralPath $exe) {
                    [IO.File]::Replace($temp, $exe, ($temp + '.bak'))
                    [IO.File]::Delete(($temp + '.bak'))
                } else { [IO.File]::Move($temp, $exe) }
            } finally { $lock.Dispose() }
        } finally { [IO.File]::Delete($temp) }
    }
    Set-Link $links[0] '--startup'
    Set-Link $links[1] ''
    [IO.File]::WriteAllText($record, $version.ToString())
    if (!$replace -and $current -eq $version) { return "BetterMute $version is already up to date." }
    Start-Process -FilePath $exe -WorkingDirectory $folder
    return "BetterMute $version installed. It starts in the tray at sign-in. If an older version left apps muted, unmute them once in Windows Volume Mixer. Approve the Windows prompt to update administrator startup, or choose No for standard mode."
}

# Desktop entry point
$shell = New-Object -ComObject WScript.Shell
try {
    $folder = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'BetterMute'
    $startup = [Environment]::GetFolderPath('Startup')
    $programs = [Environment]::GetFolderPath('Programs')
    [void][IO.Directory]::CreateDirectory($folder)
    $guard = [IO.File]::Open((Join-Path $folder 'setup.lock'), 'OpenOrCreate', 'Write', 'None')
    try { $message = Install-App } finally { $guard.Dispose() }
    [void]$shell.Popup($message,0,'BetterMute Setup',64)
} catch {
    [void]$shell.Popup($_.Exception.Message,0,'BetterMute Setup failed',16)
    exit 2
}
