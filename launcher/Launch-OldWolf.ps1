#Requires -Version 5.1
<#
  Old Wolf RX580+ - Lanzador Portable Multi-PC
  Motor: Old Wolf v0.2.9.1 + Parches PortWatch Lab (MiniVI #415/#414/#412, Vesper Pool 2 niveles,
         VIctory-LITE Skip, NameGate, Same-GPU Optical-Flow Frame Generation 2x/3x GRATIS).

  Perfiles disponibles (-Profile):
    - balanceado : 1280x720 | Escala 0.60 | Tex 1024 | Frame Gen 2x | Recomendado (RX 580 / 8GB VRAM)
    - calidad    : 1920x1080| Escala 0.67 | Tex 2048 | Frame Gen 3x | LOD 0.35 + Nubes/DOF + Fix Pelo Wave64
    - maxfps     : 1280x720 | Escala 0.50 | Tex 1024 | Frame Gen 2x | Maximo rendimiento en GPUs antiguas
    - igpu       : 1280x720 | Escala 0.50 | Tex 512  | FG OFF + L0  | Graficas integradas (5700G/5600G) y 2-4GB VRAM
    - nativo     : 1920x1080| Escala 0.67 | Tex 2048 | Frame Gen OFF| Benchmark / GPUs modernas (RX 6600+/RTX)

  Uso rapido:
    .\launcher\Launch-OldWolf.ps1 -Profile balanceado
    .\launcher\Launch-OldWolf.ps1 -Profile calidad -Output 1664x936
    .\launcher\Launch-OldWolf.ps1 -Prepare
    .\launcher\Launch-OldWolf.ps1 -DryRun
#>
[CmdletBinding()]
param(
    [ValidateSet('balanceado', 'calidad', 'maxfps', 'igpu', 'nativo')]
    [string]$Profile = 'balanceado',
    [string]$GameExe = '',
    [ValidateSet('', '1920x1080', '1664x936', '1280x720')]
    [string]$Output = '',
    [string]$RenderScale = '',
    [ValidateSet('', '0', '1', '2')]
    [string]$Relay = '',
    [int]$TexMax = 0,
    [int]$Aniso = 0,
    [string]$Sharpen = '',
    [ValidateSet('', '0', '2', '3')]
    [string]$Fg = '',
    [ValidateSet('6', '7')]
    [string]$Upscaler = '6',
    [switch]$WithClouds,
    [switch]$NoClouds,
    [switch]$Wave64Fix,
    [switch]$NoWave64Fix,
    [switch]$Mute,
    [switch]$SunShadow,
    [switch]$WithMenu,
    [switch]$NoHud,
    [switch]$Prepare,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'

# Directorio raiz del paquete (funciona tanto en Release Portable como en repo clonado)
$rootDir = Split-Path -Parent $PSScriptRoot
$configFile = Join-Path $rootDir 'config.json'

function Get-HardwareInfo {
    $os = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction SilentlyContinue
    $cs = Get-CimInstance -ClassName Win32_ComputerSystem -ErrorAction SilentlyContinue
    $cpu = Get-CimInstance -ClassName Win32_Processor -ErrorAction SilentlyContinue | Select-Object -First 1
    $gpus = @(Get-CimInstance -ClassName Win32_VideoController -ErrorAction SilentlyContinue |
              Where-Object { $_.Name -and $_.Name -notmatch 'Microsoft Basic|Parsec|Virtual|Meta|Oculus' })
    $primaryGpu = $gpus | Sort-Object -Property AdapterRAM -Descending | Select-Object -First 1
    if (-not $primaryGpu) {
        $primaryGpu = Get-CimInstance -ClassName Win32_VideoController -ErrorAction SilentlyContinue | Select-Object -First 1
    }

    $ramGb = if ($cs -and $cs.TotalPhysicalMemory) { [math]::Round($cs.TotalPhysicalMemory / 1GB, 1) } else { 16.0 }
    $freeRamGb = if ($os -and $os.FreePhysicalMemory) { [math]::Round($os.FreePhysicalMemory / 1MB, 1) } else { 8.0 }
    $pageTotalGb = if ($os -and $os.TotalVirtualMemorySize) { [math]::Round(($os.TotalVirtualMemorySize - $os.TotalVisibleMemorySize) / 1MB, 1) } else { 0.0 }
    $logicalCores = [int]([Environment]::ProcessorCount)
    if ($logicalCores -lt 2) { $logicalCores = 4 }

    $gpuName = if ($primaryGpu) { "$($primaryGpu.Name)".Trim() } else { 'GPU DirectX 12' }
    $refreshHz = if ($primaryGpu -and $primaryGpu.CurrentRefreshRate) { [int]$primaryGpu.CurrentRefreshRate } else { 60 }

    return [pscustomobject]@{
        CpuName      = if ($cpu) { "$($cpu.Name)".Trim() } else { 'CPU x64' }
        LogicalCores = $logicalCores
        RamGb        = $ramGb
        FreeRamGb    = $freeRamGb
        PageFileGb   = [math]::Max(0.0, $pageTotalGb)
        GpuName      = $gpuName
        IsAmd        = ($gpuName -match 'AMD|Radeon')
        IsNvidia     = ($gpuName -match 'NVIDIA|GeForce|RTX|GTX')
        RefreshHz    = $refreshHz
    }
}

function Resolve-VictoryBinary {
    param([string]$Root)
    $candidates = @(
        (Join-Path $Root 'runtime\simo\victory.exe'),
        (Join-Path $Root 'simo\victory.exe'),
        (Join-Path $Root 'target\x86_64-pc-windows-gnu\release\victory.exe'),
        (Join-Path $Root 'target\release\victory.exe')
    )
    foreach ($c in $candidates) {
        if (Test-Path -LiteralPath $c -PathType Leaf) { return $c }
    }
    return $null
}

function Select-GameExeDialog {
    try {
        Add-Type -AssemblyName System.Windows.Forms -ErrorAction Stop
        $dlg = New-Object System.Windows.Forms.OpenFileDialog
        $dlg.Title = 'Selecciona game_scarlett_master.exe de tu carpeta del juego'
        $dlg.Filter = 'Ejecutable del juego (game_scarlett_master.exe)|game_scarlett_master.exe|Ejecutables (*.exe)|*.exe'
        $dlg.CheckFileExists = $true
        $dlg.Multiselect = $false
        if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
            return $dlg.FileName
        }
    } catch {
        Write-Host '[AVISO] No se pudo abrir el selector grafico; escribe la ruta manualmente.' -ForegroundColor Yellow
    }
    $manual = Read-Host 'Pega la ruta completa a game_scarlett_master.exe'
    return $manual.Trim('"').Trim()
}

function Resolve-GameExePath {
    param([string]$ExplicitPath, [string]$ConfigPath)

    if ($ExplicitPath -and (Test-Path -LiteralPath $ExplicitPath -PathType Leaf)) {
        return $ExplicitPath
    }
    if ($env:VICTORY_GAME_EXE -and (Test-Path -LiteralPath $env:VICTORY_GAME_EXE -PathType Leaf)) {
        return $env:VICTORY_GAME_EXE
    }
    if (Test-Path -LiteralPath $ConfigPath -PathType Leaf) {
        try {
            $cfg = Get-Content -LiteralPath $ConfigPath -Raw | ConvertFrom-Json
            if ($cfg.gameExe -and (Test-Path -LiteralPath $cfg.gameExe -PathType Leaf)) {
                return $cfg.gameExe
            }
        } catch {}
    }

    Write-Host ''
    Write-Host '[CONFIG] Aun no has seleccionado tu carpeta del juego.' -ForegroundColor Cyan
    Write-Host 'Selecciona el archivo "game_scarlett_master.exe" de tu copia local del juego.' -ForegroundColor Cyan
    $picked = Select-GameExeDialog
    if (-not $picked -or -not (Test-Path -LiteralPath $picked -PathType Leaf)) {
        throw "No se selecciono un archivo valido de game_scarlett_master.exe. Ejecuta 1_Configurar.cmd o pasa -GameExe."
    }

    $cfgObj = [ordered]@{
        gameExe   = $picked
        updatedAt = (Get-Date -Format 'yyyy-MM-dd HH:mm:ss')
    }
    $cfgObj | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath $ConfigPath -Encoding UTF8
    Write-Host "[OK] Ruta guardada en config.json: $picked" -ForegroundColor Green
    return $picked
}

# 1. Detectar hardware y rutas
$hw = Get-HardwareInfo
$runtime = Resolve-VictoryBinary -Root $rootDir
if (-not $runtime) {
    Write-Host ''
    Write-Host '[ERROR] No se encontro victory.exe.' -ForegroundColor Red
    Write-Host 'Si clonaste el codigo fuente, tienes dos opciones:' -ForegroundColor Yellow
    Write-Host '  1) Descarga el ZIP listo para jugar desde GitHub Releases (NO requiere Rust).' -ForegroundColor White
    Write-Host '  2) O compila localmente ejecutando: .\Build-Portable.ps1' -ForegroundColor White
    exit 1
}

$d3d12Core = Join-Path (Split-Path -Parent $runtime) 'D3D12\D3D12Core.dll'
if (-not (Test-Path -LiteralPath $d3d12Core -PathType Leaf)) {
    Write-Host "[AVISO] No se encontro D3D12\D3D12Core.dll junto a victory.exe ($d3d12Core)." -ForegroundColor Yellow
    Write-Host "        Windows usara el D3D12 del sistema; si falla, usa el ZIP de GitHub Releases." -ForegroundColor Yellow
}

$resolvedGameExe = Resolve-GameExePath -ExplicitPath $GameExe -ConfigPath $configFile
$gameDir = Split-Path -Parent $resolvedGameExe

# Rutas de soporte (skip lists, write-sites, modmenu, fidelityfx)
$skipDir = Join-Path $rootDir 'runtime\rx580\skip'
if (-not (Test-Path -LiteralPath $skipDir)) { $skipDir = Join-Path $rootDir 'rx580\skip' }

$writeSitesSrc = Join-Path $rootDir 'runtime\rx580\write-sites.txt'
if (-not (Test-Path -LiteralPath $writeSitesSrc)) { $writeSitesSrc = Join-Path $rootDir 'rx580\write-sites.txt' }

$menuExe = Join-Path $rootDir 'runtime\modmenu\modmenu.exe'
$ffxDir  = Join-Path $rootDir 'runtime\fidelityfx'

# Directorio local del usuario (cache, guardados, logs)
$localBase = Join-Path $env:LOCALAPPDATA 'OldWolf-RX580-Plus'
$cacheDir  = Join-Path $localBase 'cache'
$dataDir   = Join-Path $localBase 'data'
$stateDir  = Join-Path $localBase ("state-$Profile")
$runDir    = Join-Path $localBase ("run-$Profile-" + (Get-Date -Format 'yyyyMMdd-HHmmss'))

New-Item -ItemType Directory -Force -Path $cacheDir, $dataDir, $stateDir | Out-Null

# 2. Defaults segun perfil
switch ($Profile) {
    'balanceado' {
        $pOutput      = '1280x720'
        $pScale       = '0.60'
        $pTexMax      = 1024
        $pAniso       = 8
        $pSharpen     = '0.75'
        $pFg          = '2'
        $pAmbient     = '0.10'
        $pClouds      = $false
        $pHighLod     = $false
        $pWave64      = $false
        $pDofOff      = $true
        $pKeepAlphaSh = $false
        $pLabel       = 'BALANCEADO + FRAME GEN 2x (Recomendado)'
    }
    'calidad' {
        $pOutput      = '1920x1080'
        $pScale       = '0.67'
        $pTexMax      = 2048
        $pAniso       = 8
        $pSharpen     = '0.40'
        $pFg          = '3'
        $pAmbient     = '0.06'
        $pClouds      = $true
        $pHighLod     = $true
        $pWave64      = $hw.IsAmd
        $pDofOff      = $false
        $pKeepAlphaSh = $true
        $pLabel       = 'CALIDAD ALTA 1080p + FRAME GEN 3x + FIX PELO'
    }
    'maxfps' {
        $pOutput      = '1280x720'
        $pScale       = '0.50'
        $pTexMax      = 1024
        $pAniso       = 4
        $pSharpen     = '0.80'
        $pFg          = '2'
        $pAmbient     = '0.12'
        $pClouds      = $false
        $pHighLod     = $false
        $pWave64      = $false
        $pDofOff      = $true
        $pKeepAlphaSh = $false
        $pLowVram     = $false
        $pLabel       = 'MAX FPS + FRAME GEN 2x (GPUs antiguas)'
    }
    'igpu' {
        $pOutput      = '1280x720'
        $pScale       = '0.50'
        $pTexMax      = 512
        $pAniso       = 4
        $pSharpen     = '0.70'
        $pFg          = '0'
        $pAmbient     = '0.12'
        $pClouds      = $false
        $pHighLod     = $false
        $pWave64      = $false
        $pDofOff      = $true
        $pKeepAlphaSh = $false
        $pLowVram     = $true
        $pLabel       = 'MODO INTEGRADA / 2-4GB VRAM (Vega 8 / APU / L0 Spill)'
    }
    'nativo' {
        $pOutput      = '1920x1080'
        $pScale       = '0.67'
        $pTexMax      = 2048
        $pAniso       = 8
        $pSharpen     = '0.50'
        $pFg          = '0'
        $pAmbient     = '0.06'
        $pClouds      = $true
        $pHighLod     = $true
        $pWave64      = $hw.IsAmd
        $pDofOff      = $false
        $pKeepAlphaSh = $true
        $pLabel       = 'NATIVO SIN FRAME GEN (Benchmark / GPU moderna)'
    }
}

# Aplicar overrides del usuario
if ($Output)      { $pOutput  = $Output }
if ($RenderScale) { $pScale   = $RenderScale }
if ($TexMax -gt 0){ $pTexMax  = $TexMax }
if ($Aniso -gt 0) { $pAniso   = $Aniso }
if ($Sharpen)     { $pSharpen = $Sharpen }
if ($Fg -ne '')   { $pFg      = $Fg }
if ($WithClouds)  { $pClouds  = $true }
if ($NoClouds)    { $pClouds  = $false }
if ($Wave64Fix)   { $pWave64  = $true }
if ($NoWave64Fix) { $pWave64  = $false }

# 3. Auto-tuning segun RAM, VRAM y CPU del equipo
$isHighRam = ($hw.RamGb -ge 24.0)
$isLowVram = ($Profile -eq 'igpu')
$l0MaxMb = if ($isLowVram) {
    if ($isHighRam) { '5120' } else { '3584' }
} elseif ($isHighRam) {
    '4096'
} elseif ($pTexMax -ge 2048) {
    '2560'
} else {
    '2048'
}
$poolBlockMb = if ($isLowVram) { '8' } else { '16' }
$poolSpare   = if ($isLowVram) { '1' } elseif ($isHighRam) { '4' } else { '2' }
$poolStaging = if ($isLowVram) { '1' } elseif ($isHighRam) { '2' } else { '1' }
$ripeBlocks  = if ($isLowVram) { '1' } else { '2' }
$vramMargin  = if ($isLowVram) { '128' } else { '512' }
$cardTargets = if ($isLowVram) { '128' } elseif ($pTexMax -ge 2048) { '512' } else { '256' }
$meshBatch   = if ($isLowVram) { '1' } else { '8' }
$meshSlotMb  = if ($isLowVram) { '16' } else { '32' }
$relayVal    = if ($Relay -ne '') { $Relay } elseif ($isLowVram) { '0' } else { '2' }
$joinParts   = if ($isLowVram) { '1' } else { '16' }
$cardSteps   = if ($isLowVram) { '1' } else { '2' }
$indBatch    = if ($isLowVram) { '0' } else { '2' }
$lateWait    = if ($isLowVram) { '16' } else { '192' }
$safeFlag    = if ($isLowVram) { '0' } else { '1' }
$tearingVal  = if ($isLowVram) { '0' } else { '1' }
$procPrio    = if ($isHighRam) { 'above_normal' } else { 'normal' }

$thinThreads = [math]::Max(2, [math]::Min(6, [math]::Floor($hw.LogicalCores / 3)))
$landThreads = [math]::Max(1, [math]::Min(4, [math]::Floor($hw.LogicalCores / 6)))

# Limpia variables VICTORY_* heredadas
Get-ChildItem Env:VICTORY_* -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item "Env:$($_.Name)" }

# 4. Modo -Prepare (Pre-traduccion de shaders una sola vez por PC)
if ($Prepare) {
    $env:VICTORY_CACHE_DIR = $cacheDir
    $env:VICTORY_DATA_DIR  = $dataDir
    $env:VICTORY_SDK_DIR   = (Join-Path $env:USERPROFILE '.victory-sdk')
    if ($pWave64) {
        $env:VICTORY_KILL_CONTINUE   = '1'
        $env:VICTORY_WAVE64_LANE_FIX = '1'
    }
    $jobs = [math]::Max(2, [math]::Min(12, $hw.LogicalCores - 2))
    Write-Host '========================================================================' -ForegroundColor Cyan
    Write-Host ' Old Wolf RX580+ - PREPARACION DE SHADERS (Primera vez en esta PC)' -ForegroundColor Cyan
    Write-Host " CPU: $($hw.CpuName) ($($hw.LogicalCores) hilos -> usando $jobs)" -ForegroundColor Cyan
    Write-Host " Wave64Fix: $(if ($pWave64) {'ON'} else {'OFF'}) | Cache: $cacheDir" -ForegroundColor Cyan
    Write-Host " Carpeta del juego: $gameDir" -ForegroundColor Cyan
    Write-Host ' Esto toma unos 3-8 minutos una sola vez y evita tirones al jugar.' -ForegroundColor Yellow
    Write-Host '========================================================================' -ForegroundColor Cyan
    Push-Location (Split-Path -Parent $runtime)
    try {
        & $runtime shaders --jobs $jobs $gameDir
        $code = $LASTEXITCODE
    } finally {
        Pop-Location
    }
    exit $code
}

# Verificar que no haya otra instancia corriendo
if (-not $DryRun) {
    $running = Get-Process -Name 'victory' -ErrorAction SilentlyContinue
    if ($running) {
        Write-Host "[AVISO] Ya hay una instancia de victory.exe abierta (PID: $(($running.Id) -join ', '))." -ForegroundColor Yellow
        Write-Host 'Cierrala primero antes de abrir otra para no llenar la RAM.' -ForegroundColor Yellow
        exit 1
    }
    Get-Process -Name 'modmenu' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force -Path $runDir | Out-Null
}

$writeSitesFile = Join-Path $stateDir 'write-sites.txt'
if ((Test-Path -LiteralPath $writeSitesSrc -PathType Leaf) -and (-not (Test-Path -LiteralPath $writeSitesFile -PathType Leaf))) {
    Copy-Item -LiteralPath $writeSitesSrc -Destination $writeSitesFile -Force
}

$settings = @{
    CACHE_DIR                = $cacheDir
    DATA_DIR                 = $dataDir
    SDK_DIR                  = (Join-Path $env:USERPROFILE '.victory-sdk')
    OUTPUT                   = $pOutput
    RENDER_SCALE             = $pScale
    UPSCALER                 = $Upscaler
    SHARPEN                  = $pSharpen
    ANISO                    = "$pAniso"
    PANEL                    = $(if ($NoHud) { '0' } else { '1' })
    AMBIENT                  = '1'
    AMBIENT_FLOOR            = $pAmbient
    SKIP_CLEAR               = '1'
    SKIP_MOVIES              = '1'
    PROCESS_PRIORITY         = $procPrio
    # Parches PortWatch Lab activos (desactivados en modo iGPU anti-TDR para evitar 0x887A0006)
    JOIN_BARRIERS            = $safeFlag
    JOIN_BARRIERS_MORE       = $safeFlag
    SWAPCHAIN_BUFFERS        = '2'
    TEARING                  = $tearingVal
    # Anti-thrash memoria (sin eviccion agresiva de ventanas)
    STAGING_LIMITS           = '1'
    WINDOW_REUSE             = '1'
    # FPS Wave v0.2.9.1 seguro para drivers AMD/NVIDIA
    FPS_WAVE                 = $safeFlag
    VIEWS_FAST_KEY           = '0'
    DESC_COPY_BATCH          = '0'
    # Barreras anti-hang/corrupcion (esenciales en AMD Polaris/Vega, seguras en otras GPUs)
    COPY_DEST_FIX            = '1'
    CARD_STEPS_SRV           = '1'
    MESH_BATCH_SYNC          = '1'
    LATE_WAIT_LISTS          = $lateWait
    # Pool de texturas 2 niveles de Vesper (adaptado a 8GB o 2-4GB/iGPU)
    RESIDENCY                = '1'
    RESIDENCY_LIMITED        = '1'
    LEVELS_ON_DEMAND         = '0'
    TEXTURE_POOL             = '1'
    POOL_BLOCK_MB            = $poolBlockMb
    POOL_SPARE_BLOCKS        = $poolSpare
    POOL_STAGING_BLOCKS      = $poolStaging
    RIPE_BLOCKS              = $ripeBlocks
    TEXTURE_KEEP             = '2'
    TEXTURE_OVERFLOW_L0      = '1'
    L0_MAX_MB                = $l0MaxMb
    VRAM_MARGIN_MB           = $vramMargin
    CARD_ROOM_FOR_TARGETS_MB = $cardTargets
    CARD_ROOM_FOR_BUFFERS    = '0'
    CARD_BUFFERS_MIN_MB      = '1'
    BAKE_TEXTURES_MS         = '8000'
    TEXTURE_NO_WAIT          = '1'
    ALLOCATOR_POOL           = '1'
    # Submission (modo sincrono anti-TDR en iGPU, turbo en GPU dedicada)
    RELAY                    = $relayVal
    CARD_STEPS               = $cardSteps
    FILL_TITLE               = $safeFlag
    WIDE_BACK                = $safeFlag
    CARD_REHASH_RUNS         = $safeFlag
    JOIN_COPIES              = $safeFlag
    INDIRECT_WINDOW          = $safeFlag
    RELAY_COPY               = $safeFlag
    PLACED_ORDER             = $safeFlag
    INDIRECT_BATCH           = $indBatch
    MESH_BATCH               = $meshBatch
    MESH_SLOT_MB             = $meshSlotMb
    JOIN_PARTS               = $joinParts
    CARD_AWAKE               = '0'
    # Hilos adaptados al CPU del usuario
    MAP_THREADS              = '1'
    TITLE_HIGHEST            = '-1'
    THIN                     = '1'
    THIN_THREADS             = "$thinThreads"
    LAND_THREADS             = "$landThreads"
    PIPELINE_BOOK            = '1'
}

if ($isLowVram) {
    $settings['SAFE_TEXTURE_SHOW'] = '1'
}
if ($pTexMax -gt 1) {
    $settings['TEXTURE_MAX'] = "$pTexMax"
}
if ($pFg -ne '0') {
    $settings['IGPU_FG']          = $pFg
    $settings['IGPU_FG_SAME_GPU'] = '1'
}
if ($pWave64) {
    $settings['KILL_CONTINUE']   = '1'
    $settings['WAVE64_LANE_FIX'] = '1'
}

foreach ($k in $settings.Keys) {
    Set-Item -Path "Env:VICTORY_$k" -Value $settings[$k]
}

if ($Mute) { $env:VICTORY_AUDIO = 'off' }
if (Test-Path -LiteralPath $writeSitesFile -PathType Leaf) { $env:VICTORY_WRITE_SITES = $writeSitesFile }
if (Test-Path -LiteralPath $ffxDir) { $env:VICTORY_FIDELITYFX_DIR = $ffxDir }

# Parches en memoria (nunca modifican el ejecutable en disco)
if ($pHighLod) {
    # LOD 0.35, small cull 2.0, vehicle bias 0.5 (Calidad Alta)
    $patch = @(
        '0x28d0d60=31c0c3:ffc9f7c1f7ffffff0f94c0c3',
        '0x1c9bea0=31c085c9b980000000c605c48b8b0601909090c4e279f7c9890582578b0683c007890d61578b0689055f578b06c3:31c085c9b980000000c605c48b8b06010f9fc0c4e279f7c9890582578b0683c007890d61578b0689055f578b06c3',
        '0x224360a=b83333b33e8905ebabf107c5f96ec090:c5fa1086d4000000c5fa1105e6abf107',
        '0x2243651=c705f161600400000040909090909090:c5fa10860c010000c5fa1105eb616004',
        '0x2243720=c70526d1d9060000003f909090:c5fa108684010000e813bcca03',
        '0x1df504d=c5f81105af913608:c5f81105ab913608'
    )
} else {
    # LOD 0.05, small cull 3.5, vehicle bias 1.5 (Balanceado / MaxFPS)
    $patch = @(
        '0x28d0d60=31c0c3:ffc9f7c1f7ffffff0f94c0c3',
        '0x1c9bea0=31c085c9b980000000c605c48b8b0601909090c4e279f7c9890582578b0683c007890d61578b0689055f578b06c3:31c085c9b980000000c605c48b8b06010f9fc0c4e279f7c9890582578b0683c007890d61578b0689055f578b06c3',
        '0x224360a=b8cdcc4c3d8905ebabf107c5f96ec090:c5fa1086d4000000c5fa1105e6abf107',
        '0x2243651=c705f161600400006040909090909090:c5fa10860c010000c5fa1105eb616004',
        '0x2243720=c70526d1d9060000c03f909090:c5fa108684010000e813bcca03',
        '0x1df504d=c5f81105af913608:c5f81105ab913608'
    )
}

$patch += @(
    '0x22436ff=31c990909090:8b8e78010000',
    '0x2243715=31c990909090:8b8e78010000',
    '0x22436e9=31c990909090:8a8e7c010000',
    '0x224370a=31c990909090:8b8e80010000',
    '0x2243738=31c931d29090909090909090:8b8e800000008b96b8000000',
    '0x224375c=31c990909090:8b8e6c010000',
    '0x2243751=31c990909090:8b8ea8000000',
    '0x22436c7=31c990909090:8b8e94010000',
    '0x22436d5=31c990909090:8b8e90010000',
    '0x2243602=31c990:8b4e74',
    '0x5702764=39c09090:83797400',
    '0x5b830cf=b80001000090894604b89000000090894608:8b87a00100008946048b87a4010000894608',
    '0x5b83101=31c990909090:8b8fbc010000',
    '0x2243767=31c931d29090909090:8b4e608b96d0000000',
    '0x224361f=31c931d29090909090:8b4e708b9628010000',
    '0x2243639=31c090909090:8b86b0000000',
    '0x1a66060=41b90100000090:448b8f8c010000',
    '0x45f48b=9090909090909090:c5fa5f05457ab605'
)

if (-not $SunShadow) {
    $sunPatches = @(
        '0x5705b63=c705cb72dd0200000000:c705cb72dd0204000000',
        '0x97dc50=b90000000083f800:b90400000083f804',
        '0xcc146b=c70000004842:c7003d8d3043',
        '0x1ce8bb7=be0002000083fa03eb0d:be0004000083fa03770d',
        '0x5ad0b19=31c090909090:8b805c010000',
        '0x22436f4=31c990909090:8b8e54010000',
        '0x5ad0a87=31c990909090:8a8659010000',
        '0x5ad0a66=c5f857c090909090:c5fa1086bc000000',
        '0x5ad09fd=c5f857c090909090:c5fa1086c4010000',
        '0xcc1a8c=31c990:8b4868',
        '0x2243775=31c99090909090:837e68030f9dc1'
    )
    if (-not $pKeepAlphaSh) {
        $sunPatches += '0x5ad0a73=31c990909090:8a8e50010000'
    }
    $patch += $sunPatches
}
$env:VICTORY_PATCH = $patch -join ','

# Skip list + VIctory-LITE (evita compilar PSOs de RT/BVH/screen-probes en RAM/VRAM)
$permanentGroups = @('bvhskin', 'rt', 'farshadow', 'sptrace', 'sprays', 'spfilter', 'spinject')
if ($pDofOff) { $permanentGroups += 'dof' }

$offGroups = $permanentGroups + @('probegather', 'killfx', 'bloodcut', 'blooddecal', 'ptfxhit')
if (-not $pClouds) {
    $offGroups += @('fog', 'fogvol', 'cloudbake')
}

$skipFile = Join-Path $stateDir 'skip.txt'
if ((-not $WithMenu) -or (-not (Test-Path -LiteralPath $skipFile))) {
    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add("# Old Wolf RX580+ ($Profile) skip list")
    foreach ($g in $offGroups) {
        $f = Join-Path $skipDir "skip_$g.txt"
        if (Test-Path -LiteralPath $f) {
            $lines.Add('%0')
            foreach ($l in (Get-Content -LiteralPath $f)) {
                if ($l -and -not $l.TrimStart().StartsWith('#')) {
                    $lines.Add($l)
                }
            }
        }
    }
    $lines.Add("@fps_wave=$safeFlag")
    $lines.Add('@views_fast_key=0')
    $lines.Add('@desc_copy_batch=0')
    $lines.Add($(if ($Mute) { '@audio=0' } else { '@audio=1' }))
    if ($pTexMax -gt 1) { $lines.Add("@texmax=$pTexMax") }
    if ($pSharpen) { $lines.Add("@sharpen=$pSharpen") }
    Set-Content -LiteralPath $skipFile -Value $lines -Encoding ASCII
}

if (-not $WithMenu) {
    $fixedHashes = New-Object System.Collections.Generic.HashSet[string]
    foreach ($g in $permanentGroups) {
        $f = Join-Path $skipDir "skip_$g.txt"
        if (Test-Path -LiteralPath $f) {
            foreach ($l in (Get-Content -LiteralPath $f)) {
                $t = $l.Trim()
                if ($t -and -not $t.StartsWith('#') -and -not $t.StartsWith('%') -and -not $t.StartsWith('@')) {
                    $tok = ($t -split '\s+')[0]
                    if ($tok.Length -ge 8) { [void]$fixedHashes.Add($tok) }
                }
            }
        }
    }
    if ($fixedHashes.Count -gt 0) {
        $env:VICTORY_SKIP_PIPELINES = ($fixedHashes -join ',')
    }
}

$env:VICTORY_SKIP_FILE = $skipFile
$env:RUST_LOG = 'victory_gpu::igpu_fg=info,victory_gpu=warn,victory_hle=warn,victory_loader=warn'

if ($DryRun) {
    Write-Host '========================================================================' -ForegroundColor Cyan
    Write-Host " VERIFICACION (DryRun) - Old Wolf RX580+ [$Profile]" -ForegroundColor Cyan
    Write-Host " PC: $($hw.CpuName) ($($hw.LogicalCores)T) | RAM: $($hw.RamGb) GB (+ $($hw.PageFileGb) GB pagefile)" -ForegroundColor Cyan
    Write-Host " GPU: $($hw.GpuName) | Monitor: $($hw.RefreshHz) Hz" -ForegroundColor Cyan
    Write-Host " Binario: $runtime" -ForegroundColor Cyan
    Write-Host " Juego  : $resolvedGameExe" -ForegroundColor Cyan
    Write-Host '========================================================================' -ForegroundColor Cyan
    Push-Location (Split-Path -Parent $runtime)
    try {
        & $runtime run --console series-s --unimplemented zero $resolvedGameExe
        $code = $LASTEXITCODE
    } finally {
        Pop-Location
    }
    if ($code -eq 0) {
        Write-Host '[OK] Verificacion superada: binario + parches en memoria listos para jugar.' -ForegroundColor Green
    } else {
        Write-Host "[ERROR] DryRun termino con codigo $code." -ForegroundColor Red
    }
    exit $code
}

# Aviso util si RAM + pagefile es bajo
if (($hw.RamGb + $hw.PageFileGb) -lt 34.0) {
    Write-Host "[AVISO RAM] Detectado $($hw.RamGb) GB RAM + $($hw.PageFileGb) GB archivo de paginacion." -ForegroundColor Yellow
    Write-Host '            El juego reserva ~27-32 GB. Si se cierra al cargar, deja el archivo de paginacion' -ForegroundColor Yellow
    Write-Host '            de Windows en "Administrado por el sistema" en un SSD con al menos 25 GB libres.' -ForegroundColor Yellow
}

$logFile = Join-Path $runDir 'stderr.log'
$outFile = Join-Path $runDir 'stdout.log'

$menuProc = $null
if ($WithMenu -and (Test-Path -LiteralPath $menuExe -PathType Leaf)) {
    $menuArgs = @(
        '--groups',  $skipDir,
        '--skip',    $skipFile,
        '--process', 'victory',
        '--log',     $logFile,
        '--cache',   $cacheDir
    )
    try {
        $menuProc = Start-Process -FilePath $menuExe -WorkingDirectory (Split-Path -Parent $menuExe) -ArgumentList $menuArgs -PassThru
        Write-Host "[ModMenu] Iniciado (PID $($menuProc.Id)). Pulsa F8, 0 o Numpad 0 para mostrar/ocultar." -ForegroundColor Green
    } catch {
        Write-Host '[AVISO] No se pudo iniciar ModMenu (requiere .NET 8 Desktop Runtime). El juego arrancara igual.' -ForegroundColor Yellow
    }
}

$fgLabel     = if ($pFg -ne '0') { "${pFg}x Same-GPU Optical-Flow (GRATIS)" } else { 'OFF (Nativo)' }
$cloudsLabel = if ($pClouds) { 'ON' } else { 'OFF' }
$w64Label    = if ($pWave64) { 'ON (MiniVI #412)' } else { 'OFF' }
$audioLabel  = if ($Mute) { 'OFF' } else { 'ON' }
$ramMode     = if ($isHighRam) { '32GB+ (Holgado)' } else { '16GB (Anti-Thrash)' }

Write-Host '========================================================================' -ForegroundColor Green
Write-Host " Old Wolf RX580+ - $pLabel" -ForegroundColor Green
Write-Host " Equipo : $($hw.GpuName) | $($hw.RamGb) GB RAM [$ramMode] | $($hw.LogicalCores) hilos | $($hw.RefreshHz) Hz" -ForegroundColor Green
Write-Host " Video  : $pOutput | Escala: $pScale | TexMax: $pTexMax | Aniso: ${pAniso}x | CAS: $pSharpen" -ForegroundColor Green
Write-Host " Motor  : Frame Gen: $fgLabel | Barreras Fold ON | Pool 4M+16M | Tearing ON" -ForegroundColor Green
Write-Host " Extras : Nubes: $cloudsLabel | Wave64Fix: $w64Label | Sonido: $audioLabel | HUD (F3): $(if ($NoHud) {'OFF'} else {'ON'})" -ForegroundColor Green
Write-Host " Log    : $logFile" -ForegroundColor Green
Write-Host '========================================================================' -ForegroundColor Green
Write-Host 'Tip: La primera vez tarda unos minutos compilando shaders/PSOs. Pulsa F3 para ver los FPS.' -ForegroundColor Cyan

$titleArgs = 'run --console series-s --unimplemented zero --execute "' + $resolvedGameExe + '"'
$proc = Start-Process -FilePath $runtime -WorkingDirectory (Split-Path -Parent $runtime) -ArgumentList $titleArgs -PassThru `
    -RedirectStandardOutput $outFile -RedirectStandardError $logFile

Write-Host "[OK] Juego iniciado (PID $($proc.Id)). Esperando cierre..." -ForegroundColor Green
$proc.WaitForExit()
Write-Host "[FIN] victory.exe salio con codigo $($proc.ExitCode)" -ForegroundColor Yellow
if ($proc.ExitCode -ne 0) {
    Write-Host "Si hubo un error, revisa las ultimas lineas del log: $logFile" -ForegroundColor Yellow
}

if ($menuProc -and -not $menuProc.HasExited) {
    Stop-Process -Id $menuProc.Id -Force -ErrorAction SilentlyContinue
}
exit $proc.ExitCode
