<#
.SYNOPSIS
    Installs a prebuilt seiri binary from GitHub Releases on Windows.

.DESCRIPTION
    Detects the Windows architecture, downloads the matching release archive,
    verifies its SHA-256 checksum, and installs seiri.exe. On Linux and macOS,
    use install.sh instead.

        irm https://raw.githubusercontent.com/tarolling/seiri/main/install.ps1 | iex

    To pass options:

        & ([scriptblock]::Create((irm https://raw.githubusercontent.com/tarolling/seiri/main/install.ps1))) -Version 0.4.3

.PARAMETER Version
    The release to install, such as 0.4.3. Defaults to $env:SEIRI_VERSION, or the latest release.

.PARAMETER InstallDir
    The directory to install into. Defaults to $env:SEIRI_INSTALL_DIR, or %LOCALAPPDATA%\Programs\seiri.

.PARAMETER NoModifyPath
    Do not add the install directory to the user PATH. Setting $env:SEIRI_NO_MODIFY_PATH does the same.
#>
param(
    [string]$Version = $(if ($env:SEIRI_VERSION) { $env:SEIRI_VERSION } else { 'latest' }),
    [string]$InstallDir = $(if ($env:SEIRI_INSTALL_DIR) { $env:SEIRI_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\seiri' }),
    [switch]$NoModifyPath
)

$SeiriRepoUrl = 'https://github.com/tarolling/seiri'

# Maps a Windows architecture name to a release target triple.
function Get-SeiriTarget {
    param([Parameter(Mandatory)][AllowEmptyString()][string]$Arch)

    switch ($Arch) {
        { $_ -in 'X64', 'AMD64' } { return 'x86_64-pc-windows-msvc' }
        'X86' { return 'i686-pc-windows-msvc' }
        'Arm64' { return 'aarch64-pc-windows-msvc' }
    }

    throw ("seiri-install: no prebuilt seiri release for Windows '$Arch'. " +
        'Supported: x86_64, i686 and aarch64. You can build from source instead: cargo install seiri-cli')
}

# Returns the operating system architecture, even from a 32-bit PowerShell.
function Get-SeiriHostArch {
    try {
        $arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture
        if ($arch) { return $arch.ToString() }
    } catch {
        Write-Verbose 'RuntimeInformation is unavailable, falling back to environment variables'
    }

    if ($env:PROCESSOR_ARCHITEW6432) { return $env:PROCESSOR_ARCHITEW6432 }
    return $env:PROCESSOR_ARCHITECTURE
}

# Returns the download URL of the release archive for a target and version.
function Get-SeiriAssetUrl {
    param(
        [Parameter(Mandatory)][string]$Target,
        [string]$Version = 'latest'
    )

    $asset = "seiri-$Target.zip"
    if (-not $Version -or $Version -eq 'latest') {
        return "$SeiriRepoUrl/releases/latest/download/$asset"
    }
    return "$SeiriRepoUrl/releases/download/v$($Version.TrimStart('v'))/$asset"
}

# Checks a file against the first field of a .sha256 file.
function Test-SeiriChecksum {
    param(
        [Parameter(Mandatory)][string]$Path,
        [Parameter(Mandatory)][string]$ChecksumPath
    )

    $expected = ((Get-Content -Raw -Path $ChecksumPath).Trim() -split '\s+')[0]
    $actual = (Get-FileHash -Algorithm SHA256 -Path $Path).Hash
    return $expected -eq $actual
}

# Returns PATH with Directory appended, or $null if it is already present.
function Get-SeiriUpdatedPath {
    param(
        [AllowEmptyString()][string]$CurrentPath,
        [Parameter(Mandatory)][string]$Directory
    )

    $entries = @($CurrentPath -split ';' | Where-Object { $_ })
    $target = $Directory.TrimEnd('\')
    foreach ($entry in $entries) {
        if ($entry.TrimEnd('\') -eq $target) { return $null }
    }
    return (@($entries) + $Directory) -join ';'
}

# Adds Directory to the user PATH, keeping the registry value expandable.
function Add-SeiriToUserPath {
    param([Parameter(Mandatory)][string]$Directory)

    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
    try {
        $current = $key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        $updated = Get-SeiriUpdatedPath -CurrentPath $current -Directory $Directory
        if ($null -eq $updated) { return $false }
        $key.SetValue('Path', $updated, [Microsoft.Win32.RegistryValueKind]::ExpandString)
    } finally {
        $key.Close()
    }

    # Setting a variable through .NET broadcasts WM_SETTINGCHANGE, so new shells see the new PATH.
    [Environment]::SetEnvironmentVariable('SEIRI_INSTALL_BROADCAST', '1', 'User')
    [Environment]::SetEnvironmentVariable('SEIRI_INSTALL_BROADCAST', $null, 'User')
    return $true
}

function Write-SeiriInfo {
    # Installer progress goes to the console, not the pipeline.
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSAvoidUsingWriteHost', '')]
    param([string]$Message)
    Write-Host "seiri-install: $Message"
}

function Install-Seiri {
    param(
        [string]$Version = 'latest',
        [Parameter(Mandatory)][string]$InstallDir,
        [switch]$NoModifyPath
    )

    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'

    if ($PSVersionTable.PSVersion.Major -ge 6 -and -not $IsWindows) {
        throw ('seiri-install: this script is for Windows; on Linux and macOS, run install.sh: ' +
            'curl -fsSL https://raw.githubusercontent.com/tarolling/seiri/main/install.sh | sh')
    }

    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $target = Get-SeiriTarget -Arch (Get-SeiriHostArch)
    $url = Get-SeiriAssetUrl -Target $target -Version $Version
    $archiveName = "seiri-$target.zip"

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("seiri-install-" + [guid]::NewGuid())
    New-Item -ItemType Directory -Path $tmp | Out-Null

    try {
        $archive = Join-Path $tmp $archiveName
        Write-SeiriInfo "downloading $url"
        try {
            Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $archive
        } catch {
            throw ("seiri-install: could not download $archiveName for release '$Version'. " +
                "The release may not include a build for $target, or the version may not exist. " +
                "See $SeiriRepoUrl/releases ($($_.Exception.Message))")
        }

        $checksum = "$archive.sha256"
        $haveChecksum = $true
        try {
            Invoke-WebRequest -UseBasicParsing -Uri "$url.sha256" -OutFile $checksum
        } catch {
            $haveChecksum = $false
            Write-SeiriInfo "warning: no checksum published for $archiveName, skipping verification"
        }
        if ($haveChecksum -and -not (Test-SeiriChecksum -Path $archive -ChecksumPath $checksum)) {
            throw "seiri-install: checksum mismatch for $archiveName"
        }

        $extracted = Join-Path $tmp 'extracted'
        Expand-Archive -Path $archive -DestinationPath $extracted
        New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
        $exe = Join-Path $InstallDir 'seiri.exe'
        Copy-Item -Path (Join-Path $extracted 'seiri.exe') -Destination $exe -Force
    } finally {
        Remove-Item -Recurse -Force -Path $tmp -ErrorAction SilentlyContinue
    }

    $installedVersion = & $exe --version 2>&1
    if ($LASTEXITCODE -ne 0) {
        throw "seiri-install: installed $exe, but it failed to run: $installedVersion"
    }
    Write-SeiriInfo "installed $installedVersion to $exe"

    if ($NoModifyPath) {
        return
    }
    if (Add-SeiriToUserPath -Directory $InstallDir) {
        $env:Path = "$env:Path;$InstallDir"
        Write-SeiriInfo "added $InstallDir to your user PATH; restart other open terminals to pick it up"
    }
}

if (-not $env:SEIRI_INSTALL_SOURCE_ONLY) {
    Install-Seiri -Version $Version -InstallDir $InstallDir -NoModifyPath:($NoModifyPath -or [bool]$env:SEIRI_NO_MODIFY_PATH)
}
