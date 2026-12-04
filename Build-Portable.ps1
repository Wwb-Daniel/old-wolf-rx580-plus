#Requires -Version 5.1
<#
  Empaqueta Old Wolf RX580+ en un ZIP portable listo para compartir (sin requerir Rust).
  Uso:
    .\Build-Portable.ps1                          # Compila --release y empaqueta dist\OldWolf-RX580-Plus-Portable.zip
    .\Build-Portable.ps1 -SkipBuild               # Usa el binario ya compilado en target\...\release\victory.exe
    .\Build-Portable.ps1 -AssetsFrom "C:\ruta\app"
#>
[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [string]$AssetsFrom = '',
    [string]$Version = 'v0.2.9.1-rx580plus'
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot

if (-not $SkipBuild) {
    Write-Host '[1/3] Compilando victory.exe (--release)...' -ForegroundColor Cyan
    Push-Location $root
    try {
        cargo build --release --locked -p victory
        if ($LASTEXITCODE -ne 0) { throw "cargo build fallo con codigo $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

$exeCandidates = @(
    (Join-Path $root 'target\x86_64-pc-windows-gnu\release\victory.exe'),
    (Join-Path $root 'target\release\victory.exe')
)
$victoryExe = $null
foreach ($c in $exeCandidates) {
    if (Test-Path -LiteralPath $c -PathType Leaf) { $victoryExe = $c; break }
}
if (-not $victoryExe) {
    throw 'No se encontro victory.exe compilado. Ejecuta sin -SkipBuild.'
}

$stageDir = Join-Path $root 'dist\OldWolf-RX580-Plus-Portable'
$zipPath  = Join-Path $root ("dist\OldWolf-RX580-Plus-Portable-$Version.zip")

if (Test-Path -LiteralPath $stageDir) { Remove-Item -LiteralPath $stageDir -Recurse -Force }
if (Test-Path -LiteralPath $zipPath)  { Remove-Item -LiteralPath $zipPath -Force }

Write-Host '[2/3] Copiando binario, launchers y archivos de soporte...' -ForegroundColor Cyan
New-Item -ItemType Directory -Force -Path `
    (Join-Path $stageDir 'runtime\simo\D3D12'), `
    (Join-Path $stageDir 'runtime\rx580\skip'), `
    (Join-Path $stageDir 'launcher') | Out-Null

# Binario compilado
Copy-Item -LiteralPath $victoryExe -Destination (Join-Path $stageDir 'runtime\simo\victory.exe') -Force

# Skip lists y write-sites
Copy-Item -Path (Join-Path $root 'rx580\skip\*.txt') -Destination (Join-Path $stageDir 'runtime\rx580\skip\') -Force
if (Test-Path -LiteralPath (Join-Path $root 'rx580\write-sites.txt')) {
    Copy-Item -LiteralPath (Join-Path $root 'rx580\write-sites.txt') -Destination (Join-Path $stageDir 'runtime\rx580\write-sites.txt') -Force
}

# Launchers y wrappers .cmd
Copy-Item -Path (Join-Path $root 'launcher\*.ps1') -Destination (Join-Path $stageDir 'launcher\') -Force
$rootFiles = @(
    '1_Configurar.cmd',
    '2_Preparar-Shaders.cmd',
    'Jugar-Balanceado-FG2x.cmd',
    'Jugar-Calidad-FG3x.cmd',
    'Jugar-MaxFPS-FG2x.cmd',
    'Jugar-iGPU-2GB.cmd',
    'Jugar-Nativo-SinFG.cmd',
    'Verificar-PC.cmd',
    'README.md',
    'LICENSE',
    'THIRD_PARTY_NOTICES.txt'
)
foreach ($rf in $rootFiles) {
    $src = Join-Path $root $rf
    if (Test-Path -LiteralPath $src -PathType Leaf) {
        Copy-Item -LiteralPath $src -Destination (Join-Path $stageDir $rf) -Force
    }
}

# Assets externos redistribuibles (D3D12Core.dll, fidelityfx, modmenu)
if ($AssetsFrom -and (Test-Path -LiteralPath $AssetsFrom)) {
    $d3d = Join-Path $AssetsFrom 'simo\D3D12\D3D12Core.dll'
    if (Test-Path -LiteralPath $d3d -PathType Leaf) {
        Copy-Item -LiteralPath $d3d -Destination (Join-Path $stageDir 'runtime\simo\D3D12\D3D12Core.dll') -Force
    }
    $ffx = Join-Path $AssetsFrom 'fidelityfx'
    if (Test-Path -LiteralPath $ffx -PathType Container) {
        Copy-Item -LiteralPath $ffx -Destination (Join-Path $stageDir 'runtime\fidelityfx') -Recurse -Force
    }
    $mm = Join-Path $AssetsFrom 'modmenu'
    if (Test-Path -LiteralPath $mm -PathType Container) {
        Copy-Item -LiteralPath $mm -Destination (Join-Path $stageDir 'runtime\modmenu') -Recurse -Force
    }
}

Write-Host "[3/3] Generando archivo ZIP: $zipPath ..." -ForegroundColor Cyan
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory($stageDir, $zipPath, [System.IO.Compression.CompressionLevel]::Optimal, $false)

$sizeMb = [math]::Round((Get-Item -LiteralPath $zipPath).Length / 1MB, 2)
Write-Host "[OK] Paquete portable listo: $zipPath ($sizeMb MB)" -ForegroundColor Green
