# Run from PowerShell on x64 Windows with the MSVC Rust toolchain.
[CmdletBinding()]
param([switch]$Test)

$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'Run this script on Windows.' }
$target = 'x86_64-pc-windows-msvc'
function Invoke-Checked {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program exited with $LASTEXITCODE" }
}

Push-Location $PSScriptRoot
$previousSamples = $env:VITE_SAMPLES
try {
    $env:VITE_SAMPLES = $null
    # A cache may bring back those of an earlier version.
    if (Test-Path target\windows-assets) { Remove-Item target\windows-assets -Recurse -Force }
    Invoke-Checked npm.cmd @('--prefix','ui','ci')
    Invoke-Checked npm.cmd @('--prefix','ui','run','build')
    if ($Test) {
        Invoke-Checked npm.cmd @('--prefix','ui','test')
        Invoke-Checked cargo @('test','--locked','--target',$target,'-p','rift-core','--lib','--test','windows')
        Invoke-Checked cargo @('test','--locked','--target',$target,'-p','rift')
    }
    Invoke-Checked cargo @('build','--locked','--release','--target',$target,'-p','rift','--features','custom-protocol,self-update')
    Invoke-Checked python @('-X','utf8','licences.py',$target,'target/THIRD-PARTY-LICENCES.txt')
    Push-Location desktop
    try {
        Invoke-Checked '..\ui\node_modules\.bin\tauri.cmd' @('bundle','--target',$target,'--bundles','nsis','--no-sign','--config','windows-resources.json')
    } finally { Pop-Location }
    Invoke-Checked python @('windows_assets.py',$target)
} finally {
    $env:VITE_SAMPLES = $previousSamples
    Pop-Location
}
