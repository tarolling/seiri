# Unit tests for install.ps1. Run with: Invoke-Pester tests/install

BeforeAll {
    $env:SEIRI_INSTALL_SOURCE_ONLY = '1'
    . (Join-Path $PSScriptRoot '..\..\install.ps1')
}

AfterAll {
    Remove-Item Env:\SEIRI_INSTALL_SOURCE_ONLY -ErrorAction SilentlyContinue
}

Describe 'Get-SeiriTarget' {
    It 'maps <Arch> to <Expected>' -TestCases @(
        @{ Arch = 'X64'; Expected = 'x86_64-pc-windows-msvc' }
        @{ Arch = 'AMD64'; Expected = 'x86_64-pc-windows-msvc' }
        @{ Arch = 'X86'; Expected = 'i686-pc-windows-msvc' }
        @{ Arch = 'Arm64'; Expected = 'aarch64-pc-windows-msvc' }
        @{ Arch = 'ARM64'; Expected = 'aarch64-pc-windows-msvc' }
    ) {
        Get-SeiriTarget -Arch $Arch | Should -Be $Expected
    }

    It 'rejects unsupported architecture <Arch>' -TestCases @(
        @{ Arch = 'Arm' }
        @{ Arch = 'IA64' }
        @{ Arch = '' }
    ) {
        { Get-SeiriTarget -Arch $Arch } | Should -Throw '*no prebuilt seiri release*'
    }
}

Describe 'Get-SeiriAssetUrl' {
    BeforeAll {
        $base = 'https://github.com/tarolling/seiri/releases'
    }

    It 'uses the latest release by default' {
        Get-SeiriAssetUrl -Target 'x86_64-pc-windows-msvc' -Version 'latest' |
            Should -Be "$base/latest/download/seiri-x86_64-pc-windows-msvc.zip"
    }

    It 'pins version <Version>' -TestCases @(
        @{ Version = '0.4.3' }
        @{ Version = 'v0.4.3' }
    ) {
        Get-SeiriAssetUrl -Target 'i686-pc-windows-msvc' -Version $Version |
            Should -Be "$base/download/v0.4.3/seiri-i686-pc-windows-msvc.zip"
    }
}

Describe 'Test-SeiriChecksum' {
    BeforeAll {
        $archive = Join-Path $TestDrive 'archive.zip'
        [IO.File]::WriteAllText($archive, "hello`n")
        # SHA-256 of "hello\n"
        $good = '5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03'
    }

    It 'accepts a matching digest' {
        $sha = Join-Path $TestDrive 'good.sha256'
        Set-Content -Path $sha -Value "$good *archive.zip"
        Test-SeiriChecksum -Path $archive -ChecksumPath $sha | Should -BeTrue
    }

    It 'accepts an uppercase digest' {
        $sha = Join-Path $TestDrive 'upper.sha256'
        Set-Content -Path $sha -Value "$($good.ToUpperInvariant())  archive.zip"
        Test-SeiriChecksum -Path $archive -ChecksumPath $sha | Should -BeTrue
    }

    It 'rejects a mismatched digest' {
        $sha = Join-Path $TestDrive 'bad.sha256'
        Set-Content -Path $sha -Value "$('0' * 64)  archive.zip"
        Test-SeiriChecksum -Path $archive -ChecksumPath $sha | Should -BeFalse
    }
}

Describe 'Get-SeiriUpdatedPath' {
    It 'appends the directory when it is missing' {
        Get-SeiriUpdatedPath -CurrentPath 'C:\a;C:\b' -Directory 'C:\seiri' |
            Should -Be 'C:\a;C:\b;C:\seiri'
    }

    It 'handles an empty PATH' {
        Get-SeiriUpdatedPath -CurrentPath '' -Directory 'C:\seiri' | Should -Be 'C:\seiri'
    }

    It 'does not leave a double separator' {
        Get-SeiriUpdatedPath -CurrentPath 'C:\a;' -Directory 'C:\seiri' |
            Should -Be 'C:\a;C:\seiri'
    }

    It 'returns null when <Existing> is already present' -TestCases @(
        @{ Existing = 'C:\a;C:\seiri;C:\b' }
        @{ Existing = 'C:\a;c:\SEIRI' }
        @{ Existing = 'C:\a;C:\seiri\' }
    ) {
        Get-SeiriUpdatedPath -CurrentPath $Existing -Directory 'C:\seiri' | Should -BeNullOrEmpty
    }
}
