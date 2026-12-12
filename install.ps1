# Lattice (lt) installer for Windows (PowerShell)
# Usage: irm https://raw.githubusercontent.com/Manojkumar132006/lattice/main/install.ps1 | iex

$ErrorActionPreference = "Stop"

$Repo = "Manojkumar132006/lattice"
$Target = "x86_64-pc-windows-msvc"
$InstallDir = Join-Path $env:LOCALAPPDATA "lattice\bin"

Write-Host "Fetching latest Lattice release from github.com/$Repo..." -ForegroundColor Cyan
$Release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers @{ "User-Agent" = "lattice-installer" }
$Tag = $Release.tag_name
$AssetName = "lattice-$Tag-$Target.zip"
$Asset = $Release.assets | Where-Object { $_.name -eq $AssetName } | Select-Object -First 1

if (-not $Asset) {
    throw "Could not find Windows prebuilt asset '$AssetName' in release $Tag."
}

$TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("lattice-install-" + [System.Guid]::NewGuid().ToString("N"))
$ZipPath = Join-Path $TempDir $AssetName

try {
    New-Item -ItemType Directory -Force -Path $TempDir | Out-Null
    Write-Host "Downloading $AssetName..." -ForegroundColor Cyan
    Invoke-WebRequest -Uri $Asset.browser_download_url -OutFile $ZipPath

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Expand-Archive -Path $ZipPath -DestinationPath $InstallDir -Force

    # Add to user PATH if not already present
    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $PathEntries = @()
    if ($UserPath) {
        $PathEntries = $UserPath -split ";" | Where-Object { $_ -ne "" }
    }
    if ($PathEntries -notcontains $InstallDir) {
        $NewPath = ($PathEntries + $InstallDir) -join ";"
        [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
        $env:Path = "$env:Path;$InstallDir"
        Write-Host "Added $InstallDir to your user PATH." -ForegroundColor Green
    }

    $LtExe = Join-Path $InstallDir "lt.exe"
    $Version = & $LtExe --version
    Write-Host "Installed $Version to $LtExe" -ForegroundColor Green
    Write-Host "Restart your terminal if 'lt' is not recognized yet." -ForegroundColor Yellow
}
finally {
    if (Test-Path $TempDir) {
        Remove-Item -Recurse -Force $TempDir
    }
}
