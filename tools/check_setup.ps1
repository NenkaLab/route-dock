# Installs the setup of dist\release-rust as an ordinary user, checks that Windows shows the details of a RouteDock
# file, installs again while the DLL that reads them is in use (as Explorer has it), and uninstalls.
# A user of its own, made here: Windows does not look at a DLL registered for one user in an administrator's programs,
# which is what the build servers run everything as. Only for their throwaway computers.
param([switch]$AsUser)
$ErrorActionPreference = 'Stop'
$here = 'C:\routedock-check'

if (-not $AsUser) {
    if (-not $env:CI) { throw 'It makes a Windows user: only for CI' }
    $root = Split-Path $PSScriptRoot
    cargo build -q --manifest-path "$root\native\Cargo.toml" -p routedock-props --example look
    if ($LASTEXITCODE) { throw 'the example does not build' }
    New-Item -ItemType Directory $here | Out-Null
    icacls $here /grant '*S-1-5-32-545:(OI)(CI)M' | Out-Null
    Copy-Item "$root\native\target\debug\examples\look.exe", $PSCommandPath $here
    Copy-Item "$root\dist\release-rust\*-setup.exe" "$here\setup.exe"
    # (net user asks about one of more than 14 characters)
    $password = 'Aa1!' + "$([guid]::NewGuid())".Substring(0, 8)
    net user routedock-check $password /add | Out-Null
    $user = [pscredential]::new('routedock-check', (ConvertTo-SecureString $password -AsPlainText -Force))
    $p = Start-Process pwsh -Credential $user -LoadUserProfile -WorkingDirectory $here -PassThru `
        -RedirectStandardOutput "$here\out.txt" -RedirectStandardError "$here\err.txt" `
        -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$here\check_setup.ps1", '-AsUser'
    $done = $p.WaitForExit(5 * 60 * 1000)
    Get-Content "$here\out.txt", "$here\err.txt"
    if (-not $done) { throw 'it takes too long' }
    if (-not (Select-String -Quiet -SimpleMatch 'setup is fine' "$here\out.txt")) { throw 'the setup check failed' }
    exit 0
}

# (the variables came along from the administrator, whose folders are closed to this user)
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$env:USERPROFILE = (Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$sid").ProfileImagePath
$env:LOCALAPPDATA = "$env:USERPROFILE\AppData\Local"
$env:APPDATA = "$env:USERPROFILE\AppData\Roaming"
$env:TEMP = $env:TMP = "$env:LOCALAPPDATA\Temp"
New-Item -ItemType Directory -Force $env:TEMP | Out-Null
$app = "$env:LOCALAPPDATA\Programs\RouteDock setup check"

function Install {
    $p = Start-Process "$here\setup.exe" -Wait -PassThru -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER', "/DIR=`"$app`"", "/LOG=$here\setup.log"
    if ($p.ExitCode) { Get-Content "$here\setup.log" -Tail 60 -ErrorAction Ignore; throw "setup: $($p.ExitCode)" }
}

function Look {
    $shown = & "$here\look.exe" "$here\check.rdconf"
    $shown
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
if (Test-Path $app) { Get-ChildItem -Recurse $app; throw 'the program folder is still there' }
if (Test-Path 'HKCU:\Software\Classes\.rdconf') { throw 'the file type is still registered' }
'setup is fine'
