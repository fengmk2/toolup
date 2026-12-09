# Starts the packaged terminal app in a console of its own and checks that it stays up.
# A CI step has no console to read a screen from, so this only shows that the app starts on a
# Windows console and keeps running; `nsh test --target tui` covers what it draws.
#
#   pwsh -File ci-run.ps1 ".nsh\out\Toolup Proto\toolupproto.exe"
param([Parameter(Mandatory = $true)][string] $Exe)

$process = Start-Process -FilePath $Exe -PassThru
Start-Sleep -Seconds 8
$process.Refresh()

Get-ChildItem ([System.IO.Path]::GetTempPath()) -Filter 'nsh-tui-host-*.log' -ErrorAction SilentlyContinue |
    ForEach-Object {
        Write-Host "--- $($_.Name) ($($_.Length) bytes)"
        Get-Content $_.FullName -TotalCount 40
    }

if ($process.HasExited) {
    Write-Host "FAILED: the app exited within 8 seconds, exit code $($process.ExitCode)"
    exit 1
}
Write-Host "the app is still running after 8 seconds (pid $($process.Id))"
Stop-Process -Id $process.Id -Force
Write-Host 'ok'
