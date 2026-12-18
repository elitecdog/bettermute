param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
$metadata = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'Cannot read package metadata.' }
$version = ($metadata.packages | Where-Object name -eq 'better-mute').version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a stable package version.' }
$publisher = $null
foreach ($name in 'BetterMuteInstaller.exe','BetterMute.exe') {
    $file = Join-Path $Directory $name
    $sig = Get-AuthenticodeSignature -LiteralPath $file
    if ($sig.Status -ne 'Valid' -or $sig.SignatureType -ne 'Authenticode' -or !$sig.TimeStamperCertificate) {
        throw "$name requires a valid timestamped Authenticode signature. Status $($sig.Status)"
    }
    if ($publisher -and $publisher -ne $sig.SignerCertificate.Subject) { throw 'Publisher mismatch.' }
    $publisher = $sig.SignerCertificate.Subject
    $digest = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
    Write-Host "$name $publisher SHA256 $digest"
    if ($name -eq 'BetterMute.exe') { $appDigest = $digest }
}
Set-Content -LiteralPath (Join-Path $Directory 'version.txt') -Encoding ascii -NoNewline -Value "$version $appDigest"
