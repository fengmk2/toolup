# Installs Toolup's terminal app for the current user, on Windows:
#
#   irm https://github.com/fengmk2/toolup/releases/latest/download/install.ps1 | iex
#
# It downloads the package from a release, checks it against the release's SHA256SUMS, unpacks it
# into %LOCALAPPDATA%\toolup\self and puts that directory first in the Path of the user's account,
# so a new terminal finds `toolup`. Running it again installs the latest version over the one in
# place: the terminal app does not update itself. The desktop app installs from the release's
# -setup.exe.
#
#   $env:TOOLUP_VERSION = '0.6.0'   install that version, not the latest
#   $env:TOOLUP_RELEASE_URL         the address of a directory with a release's files, in place of
#                                   GitHub's, or the path of one on this machine
#
# It needs no administrator rights. Under `iex` it runs in the user's own session, so it keeps its
# variables in a script block and stops with `throw`, which leaves the window open.

& {
    $ErrorActionPreference = 'Stop'
    # Invoke-WebRequest of Windows PowerShell 5.1 draws its progress slowly, and asks for TLS 1.2.
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $repo = 'fengmk2/toolup'
    # .NET Framework before 4.7.1 has no OSArchitecture: a 32-bit PowerShell sees the system's
    # processor in PROCESSOR_ARCHITEW6432.
    try { $arch = [string] [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture } catch { $arch = '' }
    if (-not $arch) {
        $arch = @{ AMD64 = 'X64'; ARM64 = 'Arm64' }[[string] $(if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE })]
    }
    if ($arch -eq 'Arm64') {
        Write-Host 'Toolup has no build for Windows on Arm yet: Windows runs the x86_64 build under emulation.'
    } elseif ($arch -ne 'X64') {
        throw "Toolup has no build for the processor $arch"
    }

    if ($env:TOOLUP_RELEASE_URL) {
        $base = $env:TOOLUP_RELEASE_URL.TrimEnd('/', '\')
    } elseif ($env:TOOLUP_VERSION) {
        $base = "https://github.com/$repo/releases/download/v$($env:TOOLUP_VERSION.TrimStart('v'))"
    } else {
        $base = "https://github.com/$repo/releases/latest/download"
    }

    function Get-ReleaseFile([string] $name, [string] $to) {
        $from = "$base/$name"
        try {
            if ($base -match '^https?://') {
                Invoke-WebRequest -UseBasicParsing -Uri $from -OutFile $to
            } else {
                Copy-Item -LiteralPath (Join-Path $base $name) -Destination $to
            }
        } catch {
            throw "Could not download ${from}: $($_.Exception.Message)"
        }
    }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) "toolup-install-$([Guid]::NewGuid().ToString('N'))"
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        Get-ReleaseFile 'SHA256SUMS' "$tmp\SHA256SUMS"
        # A version starts with a digit, which leaves out other packages of the same system.
        $found = Get-Content "$tmp\SHA256SUMS" | Where-Object { $_.Trim() } | ForEach-Object {
            $hash, $name = $_.Trim() -split '\s+', 2
            $name = $name.TrimStart('*')
            if ($name -match '^toolup-tui-[0-9]\S*-windows-x86_64\.zip$') { [pscustomobject]@{ Name = $name; Hash = $hash } }
        } | Select-Object -First 1
        if (-not $found) { throw 'This release has no terminal app for Windows x86_64' }
        $version = $found.Name -replace '^toolup-tui-', '' -replace '-windows-x86_64\.zip$', ''
        Write-Host "Installing Toolup $version for Windows x86_64"

        $zip = Join-Path $tmp $found.Name
        Get-ReleaseFile $found.Name $zip
        $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash.ToLowerInvariant()
        if ($actual -ne $found.Hash.ToLowerInvariant()) {
            throw "The SHA-256 of $($found.Name) is $actual, but SHA256SUMS says $($found.Hash). Nothing was installed."
        }

        $data = Join-Path $env:LOCALAPPDATA 'toolup'
        $self = Join-Path $data 'self'
        # Windows keeps a running program's file, so its directory cannot go.
        $running = Get-Process -Name toolup -ErrorAction SilentlyContinue |
            Where-Object { $_.Path -and $_.Path.StartsWith("$self\", [StringComparison]::OrdinalIgnoreCase) }
        if ($running) { throw "Toolup is running from $self. Quit it, then run the script again." }

        $fresh = Join-Path $data '.self.new'
        if (Test-Path -LiteralPath $fresh) { Remove-Item -LiteralPath $fresh -Recurse -Force }
        New-Item -ItemType Directory -Path $fresh -Force | Out-Null
        Expand-Archive -LiteralPath $zip -DestinationPath $fresh
        if (-not (Test-Path -LiteralPath "$fresh\Toolup\toolup.exe")) {
            Remove-Item -LiteralPath $fresh -Recurse -Force
            throw "$($found.Name) has no Toolup\toolup.exe. Nothing was installed."
        }
        if (Test-Path -LiteralPath $self) { Remove-Item -LiteralPath $self -Recurse -Force }
        Move-Item -LiteralPath "$fresh\Toolup" -Destination $self
        Remove-Item -LiteralPath $fresh -Recurse -Force
        Write-Host "Put the terminal app in $self."

        # The Path of the account, read without expanding %NAME% and written back as the same
        # kind of value: Windows expands an ExpandString when a program starts.
        $environment = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
        $kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
        if ($environment.GetValueNames() -contains 'Path') { $kind = $environment.GetValueKind('Path') }
        $value = [string] $environment.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
        $entries = @($value -split ';' | Where-Object { $_ })
        $same = { param($entry) [Environment]::ExpandEnvironmentVariables($entry).TrimEnd('\') -eq $self.TrimEnd('\') }
        if (@($entries | Where-Object { & $same $_ }).Count -eq 0) {
            $environment.SetValue('Path', (@($self) + $entries) -join ';', $kind)
            # Setting a variable of the account tells running programs, Explorer among them, that
            # the environment changed: a terminal started from then on has the new Path.
            [Environment]::SetEnvironmentVariable('TOOLUP_INSTALL', '1', 'User')
            [Environment]::SetEnvironmentVariable('TOOLUP_INSTALL', $null, 'User')
            Write-Host "Put $self first in the Path of your account (HKEY_CURRENT_USER\Environment)."
        }
        $environment.Close()
        if (@($env:Path -split ';' | Where-Object { & $same $_ }).Count -eq 0) {
            $env:Path = "$self;$env:Path"
        }
        Write-Host 'Run toolup to start it, here or in a new terminal.'
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
}
