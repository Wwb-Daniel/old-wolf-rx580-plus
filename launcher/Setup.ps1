#Requires -Version 5.1
<#
  Old Wolf RX580+ - Asistente de Instalacion y Diagnostico (1 Clic)
  Configura la ruta de game_scarlett_master.exe, verifica requisitos de Windows/RAM/GPU,
  crea accesos directos en el Escritorio y ejecuta un DryRun real de validacion.
#>
[CmdletBinding()]
param(
    [string]$GameExe = '',
    [switch]$NonInteractive
)

$ErrorActionPreference = 'Stop'

$rootDir    = Split-Path -Parent $PSScriptRoot
$configFile = Join-Path $rootDir 'config.json'
$launcher   = Join-Path $PSScriptRoot 'Launch-OldWolf.ps1'

Write-Host ''
Write-Host '========================================================================' -ForegroundColor Cyan
Write-Host '   OLD WOLF RX580+  |  Configuracion Rapida para PC (Windows 10/11)     ' -ForegroundColor Cyan
Write-Host '   Frame Generation 2x/3x GRATIS + Parches MiniVI / Vesper / LITE       ' -ForegroundColor Cyan
Write-Host '========================================================================' -ForegroundColor Cyan
Write-Host ''

# 1. Diagnostico de PC
$os   = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction SilentlyContinue
$cs   = Get-CimInstance -ClassName Win32_ComputerSystem -ErrorAction SilentlyContinue
$cpu  = Get-CimInstance -ClassName Win32_Processor -ErrorAction SilentlyContinue | Select-Object -First 1
$gpus = @(Get-CimInstance -ClassName Win32_VideoController -ErrorAction SilentlyContinue |
          Where-Object { $_.Name -and $_.Name -notmatch 'Microsoft Basic|Parsec|Virtual|Meta|Oculus' })
$gpu  = $gpus | Sort-Object -Property AdapterRAM -Descending | Select-Object -First 1

$ramGb      = if ($cs -and $cs.TotalPhysicalMemory) { [math]::Round($cs.TotalPhysicalMemory / 1GB, 1) } else { 0 }
$pageTotal  = if ($os -and $os.TotalVirtualMemorySize) { [math]::Round(($os.TotalVirtualMemorySize - $os.TotalVisibleMemorySize) / 1MB, 1) } else { 0 }
$totalMem   = [math]::Round($ramGb + [math]::Max(0, $pageTotal), 1)
$cores      = [Environment]::ProcessorCount
$refreshHz  = if ($gpu -and $gpu.CurrentRefreshRate) { [int]$gpu.CurrentRefreshRate } else { 60 }

Write-Host '[1/4] Hardware detectado en esta PC:' -ForegroundColor Yellow
Write-Host "  SO      : $($os.Caption) (Build $($os.BuildNumber))"
Write-Host "  CPU     : $($cpu.Name) ($cores hilos)"
Write-Host "  GPU     : $(if ($gpu) { $gpu.Name } else { 'No detectada' }) | Monitor: $refreshHz Hz"
Write-Host "  RAM     : $ramGb GB fisicos + $([math]::Max(0, $pageTotal)) GB paginacion = $totalMem GB virtuales"
Write-Host ''

if ($ramGb -lt 15) {
    Write-Host '  [AVISO] Tienes menos de 16 GB de RAM. El juego puede cerrarse por falta de memoria.' -ForegroundColor Red
} elseif ($ramGb -lt 24) {
    Write-Host '  [INFO] 16 GB RAM detectados: el lanzador activara automaticamente el modo Anti-Thrash.' -ForegroundColor Cyan
    if ($totalMem -lt 36) {
        Write-Host '  [IMPORTANTE] Tu archivo de paginacion es pequeno para 16 GB RAM.' -ForegroundColor Yellow
        Write-Host '               Asegurate de tenerlo en "Administrado por el sistema" en un SSD (25+ GB libres).' -ForegroundColor Yellow
    }
} else {
    Write-Host '  [OK] 32 GB+ RAM detectados: el lanzador usara modo holgado (menos tirones al correr).' -ForegroundColor Green
}

# 2. Verificar binario
Write-Host ''
Write-Host '[2/4] Verificando binario Old Wolf RX580+...' -ForegroundColor Yellow
$candidates = @(
    (Join-Path $rootDir 'runtime\simo\victory.exe'),
    (Join-Path $rootDir 'simo\victory.exe'),
    (Join-Path $rootDir 'target\x86_64-pc-windows-gnu\release\victory.exe'),
    (Join-Path $rootDir 'target\release\victory.exe')
)
$runtime = $null
foreach ($c in $candidates) {
    if (Test-Path -LiteralPath $c -PathType Leaf) { $runtime = $c; break }
}
if (-not $runtime) {
    Write-Host '  [ERROR] No se encontro victory.exe en esta carpeta.' -ForegroundColor Red
    Write-Host '  Descarga el paquete ZIP listo para jugar desde GitHub Releases,' -ForegroundColor White
    Write-Host '  o compila el codigo fuente ejecutando: .\Build-Portable.ps1' -ForegroundColor White
    exit 1
}
Write-Host "  [OK] Binario encontrado: $runtime" -ForegroundColor Green
$d3d12 = Join-Path (Split-Path -Parent $runtime) 'D3D12\D3D12Core.dll'
if (Test-Path -LiteralPath $d3d12 -PathType Leaf) {
    Write-Host '  [OK] DirectX 12 Agility SDK (D3D12Core.dll) incluido.' -ForegroundColor Green
} else {
    Write-Host '  [AVISO] Falta D3D12\D3D12Core.dll junto a victory.exe.' -ForegroundColor Yellow
}

# 3. Configurar game_scarlett_master.exe
Write-Host ''
Write-Host '[3/4] Carpeta del juego (game_scarlett_master.exe):' -ForegroundColor Yellow
$existingExe = ''
if (Test-Path -LiteralPath $configFile -PathType Leaf) {
    try {
        $cfg = Get-Content -LiteralPath $configFile -Raw | ConvertFrom-Json
        if ($cfg.gameExe -and (Test-Path -LiteralPath $cfg.gameExe -PathType Leaf)) {
            $existingExe = $cfg.gameExe
        }
    } catch {}
}

$selectedExe = ''
if ($GameExe -and (Test-Path -LiteralPath $GameExe -PathType Leaf)) {
    $selectedExe = $GameExe
} elseif ($existingExe -and $NonInteractive) {
    $selectedExe = $existingExe
} else {
    if ($existingExe) {
        Write-Host "  Ruta actual guardada: $existingExe" -ForegroundColor Cyan
        $ans = Read-Host '  Quieres conservar esta ruta? [S/n]'
        if (-not $ans -or $ans -match '^[sSyY]') {
            $selectedExe = $existingExe
        }
    }
    if (-not $selectedExe) {
        Write-Host '  Se abrira una ventana para seleccionar tu archivo "game_scarlett_master.exe"...' -ForegroundColor Cyan
        try {
            Add-Type -AssemblyName System.Windows.Forms -ErrorAction Stop
            $dlg = New-Object System.Windows.Forms.OpenFileDialog
            $dlg.Title = 'Selecciona game_scarlett_master.exe'
            $dlg.Filter = 'game_scarlett_master.exe|game_scarlett_master.exe|Ejecutables (*.exe)|*.exe'
            $dlg.CheckFileExists = $true
            if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
                $selectedExe = $dlg.FileName
            }
        } catch {}
        if (-not $selectedExe) {
            $selectedExe = (Read-Host '  Pega la ruta completa a game_scarlett_master.exe').Trim('"').Trim()
        }
    }
}

if (-not $selectedExe -or -not (Test-Path -LiteralPath $selectedExe -PathType Leaf)) {
    Write-Host '  [ERROR] No se selecciono un archivo game_scarlett_master.exe valido.' -ForegroundColor Red
    exit 1
}

$cfgObj = [ordered]@{
    gameExe   = $selectedExe
    updatedAt = (Get-Date -Format 'yyyy-MM-dd HH:mm:ss')
}
$cfgObj | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath $configFile -Encoding UTF8
Write-Host "  [OK] Guardado en config.json: $selectedExe" -ForegroundColor Green

# 4. Verificacion DryRun + Accesos directos
Write-Host ''
Write-Host '[4/4] Verificando compatibilidad con tu copia del juego (-DryRun)...' -ForegroundColor Yellow
& $launcher -Profile balanceado -GameExe $selectedExe -DryRun
$dryCode = $LASTEXITCODE
if ($dryCode -ne 0) {
    Write-Host "[AVISO] DryRun devolvio codigo $dryCode. Revisa si seleccionaste el ejecutable correcto." -ForegroundColor Yellow
}

if (-not $NonInteractive) {
    Write-Host ''
    $mkLinks = Read-Host 'Crear accesos directos en tu Escritorio? [S/n]'
    if (-not $mkLinks -or $mkLinks -match '^[sSyY]') {
        $desktop = [Environment]::GetFolderPath('Desktop')
        $wsh = New-Object -ComObject WScript.Shell
        $shortcuts = @(
            @{ Name = 'Old Wolf Plus - Balanceado (FG 2x).lnk';   Target = 'Jugar-Balanceado-FG2x.cmd'; Desc = '720p + Frame Gen 2x (Recomendado)' },
            @{ Name = 'Old Wolf Plus - Calidad 1080p (FG 3x).lnk'; Target = 'Jugar-Calidad-FG3x.cmd';    Desc = '1080p + Texturas 2048 + Fix Pelo + Frame Gen 3x' },
            @{ Name = 'Old Wolf Plus - Max FPS (FG 2x).lnk';       Target = 'Jugar-MaxFPS-FG2x.cmd';     Desc = 'Maximo rendimiento + Frame Gen 2x' }
        )
        foreach ($sc in $shortcuts) {
            $cmdPath = Join-Path $rootDir $sc.Target
            if (Test-Path -LiteralPath $cmdPath -PathType Leaf) {
                $lnk = $wsh.CreateShortcut((Join-Path $desktop $sc.Name))
                $lnk.TargetPath = $cmdPath
                $lnk.WorkingDirectory = $rootDir
                $lnk.Description = $sc.Desc
                $lnk.Save()
                Write-Host "  [OK] Acceso directo creado: $($sc.Name)" -ForegroundColor Green
            }
        }
    }
}

Write-Host ''
Write-Host '========================================================================' -ForegroundColor Green
Write-Host ' LISTO PARA PROBAR!' -ForegroundColor Green
Write-Host ' - Paso opcional (recomendado 1ra vez): ejecuta 2_Preparar-Shaders.cmd' -ForegroundColor White
Write-Host ' - Para jugar ahora: abre Jugar-Balanceado-FG2x.cmd o Jugar-Calidad-FG3x.cmd' -ForegroundColor White
Write-Host ' - Dentro del juego: pulsa F3 para ver FPS y uso de VRAM/GPU.' -ForegroundColor White
Write-Host '========================================================================' -ForegroundColor Green
exit $dryCode
