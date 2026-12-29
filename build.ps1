#Requires -Version 7.0
[CmdletBinding()]
param([switch]$Test)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
Push-Location $PSScriptRoot
$original = [Environment]::GetEnvironmentVariables('Process')
try {
    $installer = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer'
    $env:Path = "$installer;$env:Path"
    $vs = & "$installer\vswhere.exe" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (!$vs) { throw 'Install Visual Studio Build Tools with the Windows SDK and x64 C++ tools.' }
    & "$vs\Common7\Tools\Launch-VsDevShell.ps1" -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Null
    $output = Join-Path $PSScriptRoot 'target'
    $buildArgs = @('--locked', '--offline', '--release', '--target-dir', $output)
    if ($Test) { $buildArgs += @('--features', 'regression') }
    cargo build @buildArgs
    if ($LASTEXITCODE) { throw 'Release build failed.' }
    if ($Test) {
        cargo test --release --locked --offline --lib --target-dir $output
        if ($LASTEXITCODE) { throw 'Rust unit tests failed.' }
        # Each suite uses its own folders and windows, so run them together.
        $work = Join-Path $output 'release'
        $suites = foreach ($name in 'house', 'shell') {
            $log = Join-Path $work "$($name)_tests.log"
            $run = Start-Process (Join-Path $work "$($name)_tests.exe") -WorkingDirectory $work -PassThru -NoNewWindow -RedirectStandardOutput $log -RedirectStandardError "$log.err"
            # Keep the handle so the exit code stays available.
            $null = $run.Handle
            [pscustomobject]@{ Name = $name; Run = $run; Log = $log }
        }
        $failed = foreach ($suite in $suites) {
            $suite.Run.WaitForExit()
            Get-Content -LiteralPath $suite.Log, "$($suite.Log).err" | Out-Host
            Remove-Item -LiteralPath $suite.Log, "$($suite.Log).err"
            if ($suite.Run.ExitCode) { "$($suite.Name) ($($suite.Run.ExitCode))" }
        }
        if ($failed) { throw "Regression suites failed: $($failed -join ', ')." }
    }
    Copy-Item -LiteralPath "$output\release\homecraft.exe" -Destination 'HomeCraft.exe' -Force
    Write-Output "Built $PSScriptRoot\HomeCraft.exe"
} finally {
    Pop-Location
    foreach ($item in [Environment]::GetEnvironmentVariables('Process').Keys) {
        if (!$original.Contains($item)) {
            [Environment]::SetEnvironmentVariable($item, $null, 'Process')
        }
    }
    foreach ($entry in $original.GetEnumerator()) {
        [Environment]::SetEnvironmentVariable($entry.Key, $entry.Value, 'Process')
    }
}
