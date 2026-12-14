# Tests install.ps1 against stand-in releases in a temporary directory, the way a user runs it
# (`irm ... | iex`): the package's toolup.exe is a text file with its version. LOCALAPPDATA points
# into the temporary directory, and the Path of the account is the runner's own, which the test
# puts back when it ends. Runs in PowerShell 7 and in Windows PowerShell 5.1.
#
#   pwsh -NoProfile -File scripts/install-test.ps1
#   powershell -NoProfile -File scripts/install-test.ps1

$ErrorActionPreference = 'Stop'
$script = Join-Path $PSScriptRoot 'install.ps1'
$work = Join-Path ([IO.Path]::GetTempPath()) "toolup-install-test-$([Guid]::NewGuid().ToString('N'))"
New-Item -ItemType Directory -Path $work | Out-Null
$failed = $false

function Check([string] $what, [bool] $ok) {
    if ($ok) { Write-Host "ok: $what" } else { Write-Host "FAILED: $what"; $script:failed = $true }
}

# A release of version $version in $work\release-$version.
function New-Release([string] $version) {
    $dir = Join-Path $work "release-$version"
    New-Item -ItemType Directory -Path "$dir\build\Toolup\nsh" -Force | Out-Null
    [IO.File]::WriteAllText("$dir\build\Toolup\toolup.exe", $version)
    [IO.File]::WriteAllText("$dir\build\Toolup\nsh\app.json", '{}')
    Compress-Archive -Path "$dir\build\Toolup" -DestinationPath "$dir\toolup-tui-$version-windows-x86_64.zip"
    Compress-Archive -Path "$dir\build\Toolup\nsh" -DestinationPath "$dir\Toolup-$version-windows-x86_64.zip"
    $sums = Get-ChildItem "$dir\*.zip" | ForEach-Object {
        "$((Get-FileHash -Algorithm SHA256 $_.FullName).Hash.ToLowerInvariant())  $($_.Name)"
    }
    [IO.File]::WriteAllText("$dir\SHA256SUMS", (($sums -join "`n") + "`n"))
}

# Runs install.ps1 as `irm | iex` does, from release $version. Returns the error, or $null.
function Install([string] $version) {
    $env:TOOLUP_RELEASE_URL = Join-Path $work "release-$version"
    try {
        Get-Content -Raw -LiteralPath $script | Invoke-Expression
        return $null
    } catch {
        return $_.Exception.Message
    }
}

$environment = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
$hadPath = $environment.GetValueNames() -contains 'Path'
if ($hadPath) {
    $oldKind = $environment.GetValueKind('Path')
    $oldPath = $environment.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
}
$oldLocal = $env:LOCALAPPDATA
$oldSession = $env:Path
try {
    $env:LOCALAPPDATA = Join-Path $work 'Local'
    New-Item -ItemType Directory -Path $env:LOCALAPPDATA | Out-Null
    $self = Join-Path $env:LOCALAPPDATA 'toolup\self'
    # A Path with an entry Windows expands when a program starts.
    $environment.SetValue('Path', '%USERPROFILE%\bin;C:\Tools', [Microsoft.Win32.RegistryValueKind]::ExpandString)
    $exe = Join-Path $self 'toolup.exe'
    New-Release '1.0.0'
    New-Release '1.1.0'
    New-Release '1.2.0'

    $error1 = Install '1.0.0'
    Check "installs the terminal app ($error1)" ($null -eq $error1)
    Check 'into %LOCALAPPDATA%\toolup\self' ((Test-Path $exe) -and (Get-Content -Raw $exe) -eq '1.0.0')
    Check 'with the package''s other files' (Test-Path (Join-Path $self 'nsh\app.json'))
    $path = $environment.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    Check "puts the directory first in the Path of the account ($path)" ($path -eq "$self;%USERPROFILE%\bin;C:\Tools")
    Check 'and keeps the kind of value' ($environment.GetValueKind('Path') -eq [Microsoft.Win32.RegistryValueKind]::ExpandString)
    Check 'and the session finds it' (@($env:Path -split ';') -contains $self)

    $error2 = Install '1.1.0'
    Check "installs a newer version over the old one ($error2)" ($null -eq $error2 -and (Get-Content -Raw $exe) -eq '1.1.0')
    $path = $environment.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    Check "and adds the directory once ($path)" ($path -eq "$self;%USERPROFILE%\bin;C:\Tools")

    # A package that does not match its sum installs nothing.
    Add-Content -LiteralPath (Join-Path $work 'release-1.2.0\toolup-tui-1.2.0-windows-x86_64.zip') -Value 'changed'
    $error3 = Install '1.2.0'
    Check "refuses a package whose sum differs ($error3)" ($error3 -like '*Nothing was installed*')
    Check 'and keeps the installed version' ((Get-Content -Raw $exe) -eq '1.1.0')
} finally {
    if ($hadPath) { $environment.SetValue('Path', $oldPath, $oldKind) } else { $environment.DeleteValue('Path', $false) }
    $environment.Close()
    $env:LOCALAPPDATA = $oldLocal
    $env:Path = $oldSession
    Remove-Item Env:\TOOLUP_RELEASE_URL -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
if ($failed) { exit 1 }
