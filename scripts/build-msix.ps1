[CmdletBinding()]
param(
    [switch]$SelfSign,
    [switch]$SkipBuild,
    [string]$PackageName,
    [string]$Publisher
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$tauriConfPath = Join-Path $repoRoot "src-tauri\tauri.conf.json"
$identityPath = Join-Path $repoRoot "src-tauri\msix\store-identity.json"
$manifestTemplatePath = Join-Path $repoRoot "src-tauri\msix\AppxManifest.xml.template"
$iconsDir = Join-Path $repoRoot "src-tauri\icons"
$exePath = Join-Path $repoRoot "src-tauri\target\release\checkhash.exe"
$distDir = Join-Path $repoRoot "dist-msix"
$stagingDir = Join-Path $distDir "staging"
$assetsDir = Join-Path $stagingDir "Assets"

function Convert-ToFourPartVersion {
    param([Parameter(Mandatory = $true)][string]$SemVer)

    $core = ($SemVer -split "[-+]")[0]
    $parts = $core.Split(".")
    if ($parts.Count -eq 3) {
        return "$($parts[0]).$($parts[1]).$($parts[2]).0"
    }
    if ($parts.Count -eq 4) {
        return $core
    }
    throw "Unsupported version format in tauri.conf.json: '$SemVer'"
}

function Find-WindowsSdkTool {
    param([Parameter(Mandatory = $true)][string]$ToolName)

    $kitsRoot = "C:\Program Files (x86)\Windows Kits\10\bin"
    if (-not (Test-Path $kitsRoot)) {
        throw "Windows 10/11 SDK not found at '$kitsRoot'. Install the Windows SDK to package MSIX."
    }

    $candidates = Get-ChildItem -Path $kitsRoot -Directory |
        Where-Object { $_.Name -match '^\d+\.\d+\.\d+\.\d+$' } |
        Sort-Object { [version]$_.Name } -Descending |
        ForEach-Object { Join-Path $_.FullName "x64\$ToolName" } |
        Where-Object { Test-Path $_ }

    $tool = $candidates | Select-Object -First 1
    if (-not $tool) {
        throw "$ToolName was not found under '$kitsRoot\*\x64\'."
    }
    return $tool
}

function New-ResizedPngAsset {
    param(
        [Parameter(Mandatory = $true)][string]$SourcePath,
        [Parameter(Mandatory = $true)][string]$DestinationPath,
        [Parameter(Mandatory = $true)][int]$Width,
        [Parameter(Mandatory = $true)][int]$Height
    )

    $srcImage = [System.Drawing.Image]::FromFile($SourcePath)
    try {
        $bitmap = New-Object System.Drawing.Bitmap($Width, $Height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        try {
            $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
            try {
                $graphics.Clear([System.Drawing.Color]::Transparent)
                $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
                $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
                $graphics.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality

                $scale = [Math]::Min($Width / $srcImage.Width, $Height / $srcImage.Height)
                $drawWidth = [int][Math]::Round($srcImage.Width * $scale)
                $drawHeight = [int][Math]::Round($srcImage.Height * $scale)
                $offsetX = [int][Math]::Floor(($Width - $drawWidth) / 2)
                $offsetY = [int][Math]::Floor(($Height - $drawHeight) / 2)

                $graphics.DrawImage($srcImage, $offsetX, $offsetY, $drawWidth, $drawHeight)
            }
            finally {
                $graphics.Dispose()
            }
            $bitmap.Save($DestinationPath, [System.Drawing.Imaging.ImageFormat]::Png)
        }
        finally {
            $bitmap.Dispose()
        }
    }
    finally {
        $srcImage.Dispose()
    }
}

# 1. Load metadata
$tauriConf = Get-Content -Path $tauriConfPath -Raw | ConvertFrom-Json
$identity = Get-Content -Path $identityPath -Raw | ConvertFrom-Json

$rawVersion = $tauriConf.version
$msixVersion = Convert-ToFourPartVersion -SemVer $rawVersion

$resolvedPackageName = if ($PackageName) { $PackageName } elseif ($env:MSIX_PACKAGE_NAME) { $env:MSIX_PACKAGE_NAME } else { $identity.packageName }
$resolvedPublisher = if ($Publisher) { $Publisher } elseif ($env:MSIX_PUBLISHER) { $env:MSIX_PUBLISHER } else { $identity.publisher }
$resolvedPublisherDisplayName = $identity.publisherDisplayName
$resolvedDisplayName = $identity.displayName
$resolvedDescription = $identity.description

Write-Host "Packaging CheckHash MSIX v$msixVersion ($resolvedPackageName)..." -ForegroundColor Cyan

# 2. Build Tauri release binary (without NSIS/MSI installers)
if (-not $SkipBuild) {
    Push-Location $repoRoot
    try {
        Write-Host "Building Tauri release binary (--no-bundle)..."
        & npm run tauri -- build --no-bundle
        if ($LASTEXITCODE -ne 0) {
            throw "Tauri build failed with exit code $LASTEXITCODE."
        }
    }
    finally {
        Pop-Location
    }
}

if (-not (Test-Path $exePath)) {
    throw "Compiled executable not found at '$exePath'."
}

# 3. Prepare clean staging directory
if (Test-Path $stagingDir) {
    Remove-Item -Path $stagingDir -Recurse -Force
}
New-Item -ItemType Directory -Path $assetsDir -Force | Out-Null

# 4. Copy release executable
Copy-Item -Path $exePath -Destination (Join-Path $stagingDir "checkhash.exe") -Force

# 5. Render AppxManifest.xml
$manifestContent = Get-Content -Path $manifestTemplatePath -Raw
$replacements = @{
    "{{PACKAGE_NAME}}"           = [System.Security.SecurityElement]::Escape($resolvedPackageName)
    "{{PUBLISHER}}"              = [System.Security.SecurityElement]::Escape($resolvedPublisher)
    "{{VERSION}}"                = [System.Security.SecurityElement]::Escape($msixVersion)
    "{{DISPLAY_NAME}}"           = [System.Security.SecurityElement]::Escape($resolvedDisplayName)
    "{{PUBLISHER_DISPLAY_NAME}}" = [System.Security.SecurityElement]::Escape($resolvedPublisherDisplayName)
    "{{DESCRIPTION}}"            = [System.Security.SecurityElement]::Escape($resolvedDescription)
}

foreach ($key in $replacements.Keys) {
    $manifestContent = $manifestContent.Replace($key, $replacements[$key])
}

$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText((Join-Path $stagingDir "AppxManifest.xml"), $manifestContent, $utf8NoBom)

# 6. Prepare visual assets
Add-Type -AssemblyName System.Drawing

$sourceIconCandidates = @(
    (Join-Path $iconsDir "128x128@2x.png"),
    (Join-Path $iconsDir "128x128.png")
)
$sourceIcon = $sourceIconCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $sourceIcon) {
    throw "No source PNG icon found in '$iconsDir'."
}

$requiredAssets = @(
    @{ Name = "StoreLogo.png";        Width = 50;  Height = 50  },
    @{ Name = "Square44x44Logo.png";  Width = 44;  Height = 44  },
    @{ Name = "Square71x71Logo.png";  Width = 71;  Height = 71  },
    @{ Name = "Square150x150Logo.png"; Width = 150; Height = 150 },
    @{ Name = "Square310x310Logo.png"; Width = 310; Height = 310 },
    @{ Name = "Wide310x150Logo.png";  Width = 310; Height = 150 }
)

foreach ($asset in $requiredAssets) {
    $existingPath = Join-Path $iconsDir $asset.Name
    $destPath = Join-Path $assetsDir $asset.Name
    $copiedExact = $false

    if (Test-Path $existingPath) {
        $img = [System.Drawing.Image]::FromFile($existingPath)
        try {
            if ($img.Width -eq $asset.Width -and $img.Height -eq $asset.Height) {
                Copy-Item -Path $existingPath -Destination $destPath -Force
                $copiedExact = $true
            }
        }
        finally {
            $img.Dispose()
        }
    }

    if (-not $copiedExact) {
        New-ResizedPngAsset -SourcePath $sourceIcon -DestinationPath $destPath -Width $asset.Width -Height $asset.Height
    }
}

# 7. Pack MSIX using MakeAppx.exe
$makeAppx = Find-WindowsSdkTool -ToolName "MakeAppx.exe"
$outputMsix = Join-Path $distDir "CheckHash-$rawVersion-win-x64.msix"

Write-Host "Running MakeAppx: $makeAppx"
& $makeAppx pack /d $stagingDir /p $outputMsix /nv /o
if ($LASTEXITCODE -ne 0) {
    throw "MakeAppx.exe failed with exit code $LASTEXITCODE."
}

# 8. Optional self-signing for local sideload testing only
if ($SelfSign) {
    Write-Warning "Self-signing MSIX for local sideload testing only. Do NOT upload a self-signed MSIX to Microsoft Partner Center."
    $signTool = Find-WindowsSdkTool -ToolName "signtool.exe"

    $cert = Get-ChildItem -Path "Cert:\CurrentUser\My" |
        Where-Object { $_.Subject -eq $resolvedPublisher -and $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date) } |
        Sort-Object NotAfter -Descending |
        Select-Object -First 1

    if (-not $cert) {
        Write-Host "Creating self-signed test certificate for '$resolvedPublisher'..."
        $cert = New-SelfSignedCertificate `
            -Type Custom `
            -Subject $resolvedPublisher `
            -KeyUsage DigitalSignature `
            -FriendlyName "CheckHash Local MSIX Test" `
            -CertStoreLocation "Cert:\CurrentUser\My" `
            -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
    }

    & $signTool sign /fd SHA256 /sha1 $cert.Thumbprint $outputMsix
    if ($LASTEXITCODE -ne 0) {
        throw "signtool.exe failed with exit code $LASTEXITCODE."
    }
    Write-Host "Signed MSIX created: $outputMsix" -ForegroundColor Green
}
else {
    Write-Host "Unsigned MSIX created (ready for Microsoft Partner Center): $outputMsix" -ForegroundColor Green
}
