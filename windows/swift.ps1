# Installs the Swift toolchain without assertions: the usual one stops while it compiles TelegramCoreBackend.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$version = '6.4.4'
$name = "swift-$version-RELEASE-windows10.exe"
$installer = "$env:RUNNER_TEMP\$name"
curl.exe --fail --silent --show-error --location --retry 4 --output $installer "https://download.swift.org/swift-$version-release/windows10/swift-$version-RELEASE/$name"
$signature = Get-AuthenticodeSignature $installer
"$name is signed by $($signature.SignerCertificate.Subject): $($signature.Status)"
if ($signature.Status -ne 'Valid') { throw 'the Swift installer has no valid signature' }
$setup = Start-Process $installer -ArgumentList '/quiet', '/norestart', 'OptionsInstallAssertsToolchain=0', 'OptionsInstallNoAssertsToolchain=1' -Wait -PassThru
if ($setup.ExitCode -notin 0, 3010) { throw "the Swift installer ended with $($setup.ExitCode)" }
Remove-Item $installer
foreach ($level in 'Machine', 'User') {
    foreach ($item in [Environment]::GetEnvironmentVariables($level).GetEnumerator()) {
        if ($item.Name -ieq 'Path') {
            $item.Value -split ';' | Where-Object { $_ -match '\\Swift\\' } | ForEach-Object { "path: $_"; Add-Content $env:GITHUB_PATH $_ }
        } elseif ($item.Value -match '\\Swift\\') {
            "$($item.Name)=$($item.Value)"
            Add-Content $env:GITHUB_ENV "$($item.Name)=$($item.Value)"
        }
    }
}
