$shell = New-Object -ComObject WScript.Shell
$folder = Join-Path $env:TEMP ([IO.Path]::GetRandomFileName())
$startup = Join-Path $folder 'Startup'
$programs = Join-Path $folder 'Programs'
[void][IO.Directory]::CreateDirectory($startup)
[void][IO.Directory]::CreateDirectory($programs)
$payload = Join-Path $folder 'payload'
$settings = Join-Path $folder 'settings.txt'
$installed = Join-Path $folder 'Better Mute.exe'
function Start-Process($FilePath,$WorkingDirectory) { $script:launches++ }
function Check($ok) { if (!$ok) { throw "Failed check at $($MyInvocation.ScriptLineNumber)" } }
if (!$live) {
    function Read-Release { "$tag $digest" }
    function Receive-App($version,$file) { [IO.File]::Copy($payload,$file) }
}
try {
    $launches = 0
    [IO.File]::WriteAllText($settings,'preserve')
    [IO.File]::WriteAllText($payload,'original')
    $tag = '1.1.0'
    $preference = Join-Path $folder 'startup-mode.txt'
    [IO.File]::WriteAllText($preference,'standard')
    $digest = (Get-FileHash $payload).Hash
    Check ((Install-App) -like '*installed*')
    Check ($launches -eq 1)
    Check ((Install-App) -like '*up to date*')
    Check ($launches -eq 1)
    if (!$live) {
        $tag = '1.2.0'
        [IO.File]::WriteAllText($payload,'upgrade')
        $digest = '0' * 64
        try { Install-App; throw 'Accepted invalid download' } catch { if ($_ -notlike '*SHA-256*') { throw } }
        Check ([IO.File]::ReadAllText($installed) -eq 'original')
        $digest = (Get-FileHash $payload).Hash
        Check ((Install-App) -like '*1.2.0 installed*')
        Check ($launches -eq 2)
        Check ([IO.File]::ReadAllText($installed) -eq 'upgrade')
        $tag = '1.0.0'
        Check ((Install-App) -like '*newer*')
    }
    Check ([IO.File]::ReadAllText($settings) -eq 'preserve')
    Check ([IO.File]::ReadAllText($preference) -eq 'standard')
    Check ($shell.CreateShortcut("$startup\Better Mute.lnk").Arguments -eq '--startup')
    Check ($shell.CreateShortcut("$programs\Better Mute.lnk").TargetPath -eq $installed)
    Write-Output 'Setup tests passed'
} finally {
    if ([IO.Path]::GetDirectoryName($folder) -eq $env:TEMP.TrimEnd('\')) {
        Remove-Item -LiteralPath $folder -Recurse -Force
    }
}
