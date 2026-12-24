# Builds the app and makes installer\Glimpi and the same folder as a ZIP, the file to give to people.
# Right-click this file and choose "Run with PowerShell", or run .\make-installer.ps1
$ErrorActionPreference = 'Stop'

Push-Location $PSScriptRoot
try {
    cargo zigbuild --release --target aarch64-unknown-linux-gnu.2.41
    if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }

    $folder = 'installer/Glimpi'
    if (Test-Path $folder) { Remove-Item -Recurse -Force $folder }
    New-Item -ItemType Directory -Force 'installer' | Out-Null
    Copy-Item -Recurse 'pi/stick' $folder
    Copy-Item 'target/aarch64-unknown-linux-gnu/release/glimpi' "$folder/files"
    Copy-Item 'LICENSE' "$folder/files/LICENSE.txt"

    $version = (Select-String -Path 'Cargo.toml' -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
    $zip = "installer/Glimpi-$version.zip"
    Compress-Archive -Path $folder -DestinationPath $zip -Force

    Write-Host "Ready: $PSScriptRoot\installer\Glimpi-$version.zip"
    Write-Host 'On the Pi, right-click it, choose Extract Here, and double-click "Install Glimpi" in the new folder.'
} finally {
    Pop-Location
}
