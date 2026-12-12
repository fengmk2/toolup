# Starts the packaged terminal app in a Windows console and waits for its first screen, then
# presses Ctrl+C and expects exit code 0: the Windows counterpart of tui-first-screen.rb. The work
# happens in tui-first-screen.cs, which the C# compiler of .NET Framework builds here: every
# Windows has that compiler, so the check needs nothing installed. The terminal host's log files
# follow the report.
#
#   pwsh -File tui-first-screen.ps1 out\Toolup\toolup.exe [seconds]
param(
    [Parameter(Mandatory = $true)][string] $Exe,
    [int] $Seconds = 120
)
$ErrorActionPreference = 'Stop'

$temp = [System.IO.Path]::GetTempPath()
$csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$checker = Join-Path $temp 'tui-first-screen.exe'
& $csc /nologo /optimize "/out:$checker" (Join-Path $PSScriptRoot 'tui-first-screen.cs')
if ($LASTEXITCODE -ne 0) { throw 'csc could not compile tui-first-screen.cs' }

$report = Join-Path $temp 'tui-first-screen.txt'
& $checker (Resolve-Path $Exe).Path $Seconds $report
$code = $LASTEXITCODE
if (Test-Path $report) {
    Get-Content $report -Encoding utf8 | ForEach-Object { Write-Host $_ }
}
else {
    Write-Host "The check wrote no report"
}

Get-ChildItem $temp -Filter 'nsh-tui-host-*.log' -ErrorAction SilentlyContinue |
    ForEach-Object {
        Write-Host "--- $($_.Name) ($($_.Length) bytes)"
        Get-Content $_.FullName -TotalCount 40
    }

exit $code
