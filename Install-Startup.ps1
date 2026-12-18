# Run after cargo build --release. Installs only for the current Windows user.
$ErrorActionPreference = 'Stop'
$source = Join-Path $PSScriptRoot 'target\release\better-mute.exe'
$folder = Join-Path $PSScriptRoot 'app'
$exe = Join-Path $folder 'Better Mute.exe'
$startup = [Environment]::GetFolderPath('Startup')
if (!$startup) { throw 'Windows Startup folder unavailable.' }
$link = Join-Path $startup 'Better Mute.lnk'
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($link)
if ((Test-Path -LiteralPath $link) -and ($shortcut.TargetPath -ne $exe)) {
    throw 'An existing Better Mute shortcut points to a different program.'
}
New-Item -ItemType Directory -Path $folder -Force | Out-Null
Copy-Item -LiteralPath $source -Destination $exe -Force
if ((Get-FileHash $source).Hash -ne (Get-FileHash $exe).Hash) { throw 'Build verification failed.' }
$shortcut.TargetPath = $exe
$shortcut.WorkingDirectory = $folder
$shortcut.Arguments = '--startup'
$shortcut.Save()
$check = $shell.CreateShortcut($link)
if ($check.TargetPath -ne $exe -or $check.Arguments -ne '--startup') { throw 'Startup verification failed.' }
$check.TargetPath
$check.Arguments
