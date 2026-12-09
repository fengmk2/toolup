# Probes the ways Toolup could read installed packages from WinGet.
#
# Read-only: it installs nothing, accepts no agreement and changes no setting. It runs
# `winget list`, `winget export` (to a temporary file) and, when the module is already
# installed, `Get-WinGetPackage`.
#
# Run it in both shells, since the PowerShell module may behave differently in each:
#   powershell -NoProfile -ExecutionPolicy Bypass -File probe.ps1     (Windows PowerShell 5.1)
#   pwsh -NoProfile -File probe.ps1                                   (PowerShell 7)
#
# Each run writes winget-probe-<edition>.json next to this script. The report holds up to
# five package names per method as samples: read it before you share it.

$ErrorActionPreference = 'Continue'
$previousEncoding = [Console]::OutputEncoding
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

function Invoke-Step {
    param([string] $Name, [scriptblock] $Body)
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $result = [ordered]@{ ok = $false }
    try {
        $value = & $Body
        if ($value -is [System.Collections.IDictionary]) {
            foreach ($key in $value.Keys) { $result[$key] = $value[$key] }
        }
        $result.ok = $true
    } catch {
        $result.error = $_.Exception.Message
    }
    $result.ms = [int] $watch.ElapsedMilliseconds
    Write-Host ("{0,-22} ok={1} {2} ms" -f $Name, $result.ok, $result.ms)
    return $result
}

$consoleWidth = $null
try { $consoleWidth = $Host.UI.RawUI.WindowSize.Width } catch { }

$report = [ordered]@{
    when         = (Get-Date).ToString('o')
    os           = [System.Environment]::OSVersion.VersionString
    arch         = $env:PROCESSOR_ARCHITECTURE
    psVersion    = $PSVersionTable.PSVersion.ToString()
    psEdition    = [string] $PSVersionTable.PSEdition
    uiCulture    = (Get-UICulture).Name
    consoleWidth = $consoleWidth
}

# 1. Is winget there, and which version?
$report.winget = Invoke-Step 'winget --version' {
    $command = Get-Command winget -ErrorAction Stop
    $version = (& winget --version) -join ''
    @{ path = $command.Source; version = $version; exitCode = $LASTEXITCODE }
}

# 2. The table `winget list` prints: is its header localized, are cells cut short?
$report.listTable = Invoke-Step 'winget list' {
    $lines = @(& winget list --disable-interactivity 2>&1 | ForEach-Object { [string] $_ })
    $exit = $LASTEXITCODE
    $rows = @($lines | Where-Object { $_ -match '\S' })
    $header = $rows | Where-Object { $_ -match '^\S.*\s{2,}\S' } | Select-Object -First 1
    @{
        exitCode       = $exit
        lineCount      = $rows.Count
        header         = $header
        headerIsAscii  = ($header -notmatch '[^\x00-\x7F]')
        truncatedCells = @($rows | Where-Object { $_ -match ([char] 0x2026) }).Count
        sample         = @($rows | Select-Object -First 6)
    }
}

# 3. Does `winget list` take an output format? (Not documented as of this script.)
$report.listJson = Invoke-Step 'winget list --output' {
    $lines = @(& winget list --output json --disable-interactivity 2>&1 | ForEach-Object { [string] $_ })
    $exit = $LASTEXITCODE
    $text = ($lines -join "`n")
    $isJson = $false
    try { $null = $text | ConvertFrom-Json -ErrorAction Stop; $isJson = $true } catch { }
    @{ exitCode = $exit; isJson = $isJson; head = $text.Substring(0, [Math]::Min(300, $text.Length)) }
}

# 4. `winget export`: documented JSON, but only packages a source knows.
$report.export = Invoke-Step 'winget export' {
    $file = Join-Path ([System.IO.Path]::GetTempPath()) ("toolup-winget-export-{0}.json" -f $PID)
    $lines = @(& winget export -o $file --include-versions --disable-interactivity 2>&1 | ForEach-Object { [string] $_ })
    $exit = $LASTEXITCODE
    $sources = @()
    $sample = @()
    $count = 0
    if (Test-Path $file) {
        $json = Get-Content $file -Raw | ConvertFrom-Json
        foreach ($source in $json.Sources) {
            $packages = @($source.Packages)
            $count += $packages.Count
            $sources += [ordered]@{ name = $source.SourceDetails.Name; packages = $packages.Count }
            $sample += @($packages | Select-Object -First 3 | ForEach-Object { "$($_.PackageIdentifier) $($_.Version)" })
        }
        Remove-Item $file -ErrorAction SilentlyContinue
    }
    @{
        exitCode         = $exit
        packageCount     = $count
        sources          = $sources
        # Lines winget prints for installed programs no source knows: export leaves them out.
        notInAnySource   = @($lines | Where-Object { $_ -match '\S' }).Count
        sample           = @($sample | Select-Object -First 5)
    }
}

# 5. The PowerShell module, if someone already installed it.
$report.module = Invoke-Step 'Microsoft.WinGet.Client' {
    $module = Get-Module -ListAvailable Microsoft.WinGet.Client | Sort-Object Version -Descending | Select-Object -First 1
    if (-not $module) {
        return @{
            installed   = $false
            installHint = 'Install-Module Microsoft.WinGet.Client -Scope CurrentUser'
        }
    }
    Import-Module Microsoft.WinGet.Client -ErrorAction Stop
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $packages = @(Get-WinGetPackage)
    $listMs = [int] $watch.ElapsedMilliseconds
    @{
        installed        = $true
        version          = $module.Version.ToString()
        listMs           = $listMs
        packageCount     = $packages.Count
        withSource       = @($packages | Where-Object { $_.Source }).Count
        updateAvailable  = @($packages | Where-Object { $_.IsUpdateAvailable }).Count
        properties       = @($packages | Select-Object -First 1 | ForEach-Object { $_.PSObject.Properties.Name })
        sample           = @($packages | Select-Object -First 5 | ForEach-Object {
                [ordered]@{
                    id               = $_.Id
                    name             = $_.Name
                    installedVersion = [string] $_.InstalledVersion
                    source           = $_.Source
                    updateAvailable  = [bool] $_.IsUpdateAvailable
                    newest           = [string] (@($_.AvailableVersions) | Select-Object -First 1)
                }
            })
    }
}

# 6. Can an unpackaged process activate WinGet's COM API? The class id is the documented
#    out-of-process PackageManager one, written here from memory: a failure may mean the id
#    is wrong, so treat this step as a hint.
$report.com = Invoke-Step 'COM PackageManager' {
    $type = [Type]::GetTypeFromCLSID([Guid] 'C53A4F16-787E-42A4-B304-29EFFB4BF597')
    $instance = [Activator]::CreateInstance($type)
    @{ activated = ($null -ne $instance); typeName = $instance.GetType().FullName }
}

$out = Join-Path $PSScriptRoot ("winget-probe-{0}.json" -f $report.psEdition)
$report | ConvertTo-Json -Depth 8 | Set-Content -Path $out -Encoding UTF8
[Console]::OutputEncoding = $previousEncoding
Write-Host "report: $out"
