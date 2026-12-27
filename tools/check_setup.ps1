# Installs the setup of dist\release-rust for this user, checks that Windows shows the details of a RouteDock file,
# installs again while the DLL that reads them is in use (as Explorer has it), and uninstalls.
# For the release workflow's throwaway computer: it replaces a RouteDock installed here.
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'It would replace the RouteDock installed on this computer: only for CI' }
$root = Split-Path $PSScriptRoot
$setup = (Get-Item "$root\dist\release-rust\*-setup.exe").FullName
$app = "$env:RUNNER_TEMP\RouteDock setup check"
$file = "$env:RUNNER_TEMP\check.rdconf"

function Install {
    $p = Start-Process $setup -Wait -PassThru -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER', "/DIR=`"$app`"", "/LOG=`"$env:RUNNER_TEMP\setup.log`""
    if ($p.ExitCode) { Get-Content "$env:RUNNER_TEMP\setup.log" -Tail 60; throw "setup: $($p.ExitCode)" }
}

function Look {
    $shown = cargo run -q --manifest-path "$root\native\Cargo.toml" -p routedock-props --example look -- $file
    $shown | Out-Host
    if (-not ($shown -match '^System.ApplicationName: RouteDock ')) { throw 'Windows does not show the details' }
}

Install
Look
$dll = [Runtime.InteropServices.NativeLibrary]::Load("$app\routedock-props.dll")
Install
Look
if (-not (Get-Item "$app\routedock-props-*.old")) { throw 'the DLL in use was not moved away' }
[Runtime.InteropServices.NativeLibrary]::Free($dll)
$dll = [Runtime.InteropServices.NativeLibrary]::Load("$app\routedock-props.dll")
Start-Process "$app\unins000.exe" -Wait -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'
for ($i = 0; (Test-Path $app) -and $i -lt 60; $i++) { Start-Sleep 1 }
if (Test-Path $app) { Get-ChildItem -Recurse $app | Out-Host; throw 'the program folder is still there' }
if (Test-Path 'HKCU:\Software\Classes\.rdconf') { throw 'the file type is still registered' }
'setup is fine'
