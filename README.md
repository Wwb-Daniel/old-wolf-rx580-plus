# Old Wolf RX580+ (Same-GPU Frame Gen 2×/3× + Parches PortWatch Lab)

Build optimizado y portable de **Old Wolf (`v0.2.9.1`)** sobre [VIctory](https://github.com/Marvisak/VIctory), con **8 mejoras portadas** desde los proyectos más activos de PortWatch Lab y **Frame Generation 2× / 3× por Optical Flow desbloqueado GRATIS en la misma GPU** (sin necesitar iGPU Intel ni programas de pago como Lossless Scaling).

Diseñado y probado en un equipo real (**AMD Radeon RX 580 8 GB + Ryzen 5 5500 + 16 GB RAM + monitor 100 Hz**), y preparado con **detección automática de hardware** para que cualquier amigo con PC Windows 10/11 (AMD, NVIDIA o Intel, 16 GB o 32+ GB RAM) lo pueda descargar y probar en 2 minutos.

> [!IMPORTANT]
> **No se incluye ningún archivo del juego.** Necesitas tu propia copia legal de los archivos de Xbox Series que contenga `game_scarlett_master.exe`.

---

## Instalación rápida para probar en tu PC (Sin instalar Rust ni compilar)

### Paso 1 — Descargar el paquete listo para jugar
Ve a **[Releases](https://github.com/Wwb-Daniel/old-wolf-rx580-plus/releases/latest)** y descarga el archivo:
- **`OldWolf-RX580-Plus-Portable-v0.2.9.1-rx580plus.zip`**

Descomprímelo en una carpeta normal (por ejemplo `C:\Games\OldWolf-Plus`).
> No lo ejecutes desde dentro del ZIP ni dentro de `Program Files`.

### Paso 2 — Configurar tu carpeta del juego (1 clic)
Haz doble clic en **`1_Configurar.cmd`**:
- Si Windows muestra *"Windows protegió su PC"*, pulsa **Más información → Ejecutar de todas formas** (el binario no tiene firma comercial).
- Se abrirá una ventana para seleccionar tu archivo **`game_scarlett_master.exe`**.
- El asistente detectará tu **CPU, GPU, RAM y archivo de paginación**, verificará que todos los parches en memoria apliquen correctamente (`-DryRun`) y te ofrecerá crear **accesos directos en el Escritorio**.

### Paso 3 — *(Opcional recomendado la 1.ª vez)* Preparar shaders
Haz doble clic en **`2_Preparar-Shaders.cmd`**.
- Traduce los shaders del juego para tu PC una sola vez (tarda ~3 a 8 minutos según tu CPU) y evita la mayoría de los tirones de los primeros minutos.
- Si prefieres entrar directo sin esperar, puedes saltar este paso (los primeros minutos irán más lentos mientras compila shaders/PSOs en segundo plano y luego se estabiliza).

### Paso 4 — ¡Jugar!
Elige el perfil que quieras probar haciendo doble clic:

| Archivo `.cmd` | Resolución / Escala | Texturas / LOD | Frame Gen | Ideal para |
|---|---|---|---|---|
| **`Jugar-Balanceado-FG2x.cmd`** *(Recomendado)* | `1280×720` (`0.60` = `768×432`) | `1024 px` / `ANISO 8×` / `LOD 0.05` | **2× GRATIS** | **RX 580 / GPUs 8 GB VRAM / 16 GB RAM** (mejor balance fluidez + nitidez) |
| **`Jugar-Calidad-FG3x.cmd`** | `1920×1080` (`0.67` = `1286×723`) | `2048 px` / `ANISO 8×` / `LOD 0.35` + Nubes + DOF + Fix Pelo Wave64 | **3× GRATIS** | Máxima calidad visual + suavidad 3× (en AMD recompila shaders la 1.ª vez por el fix Wave64 del pelo) |
| **`Jugar-MaxFPS-FG2x.cmd`** | `1280×720` (`0.50` = `640×360`) | `1024 px` / `ANISO 4×` / `LOD 0.05` | **2× GRATIS** | GPUs más antiguas / portátiles / exprimir el máximo FPS |
| **`Jugar-iGPU-2GB.cmd`** | `1280×720` (`0.50` = `640×360`) | `512 px` / `ANISO 4×` / `LOD 0.05` + `SAFE_TEXTURE_SHOW` + L0 Spill | **OFF** *(evita pantalla negra)* | **Gráficas integradas (Ryzen 5600G/5700G Vega 8) y GPUs de 2–4 GB VRAM** |
| **`Jugar-Nativo-SinFG.cmd`** | `1920×1080` (`0.67`) | `2048 px` / `ANISO 8×` / `LOD 0.35` | **OFF (Nativo)** | GPUs potentes (**RX 6600+ / RTX 3060+**) o medir FPS nativos reales |

> **Controles útiles dentro del juego:**
> - **`F3`**: Muestra / oculta el HUD de FPS reales, FPS con Frame Gen, uso de VRAM y tiempos de GPU.
> - **Mando recomendado** para la configuración inicial dentro del juego.
> - **ModMenu en vivo (opcional):** lanza cualquier `.cmd` con `-WithMenu` desde PowerShell/CMD (requiere `.NET 8 Desktop Runtime`) y pulsa `F8` o `0` / `Numpad 0` para encender/apagar pases gráficos en tiempo real.

---

## Requisitos y consejos por hardware

| Componente | Recomendado / Nota |
|---|---|
| **Sistema Operativo** | Windows 10 (22H2+) o Windows 11 de 64 bits. **No requiere instalar Rust, VC++ ni MinGW** (el binario es 100% autocontenido + incluye `D3D12Core.dll` Agility SDK). |
| **CPU** | Procesador x64 con **AVX2** (Intel 4.ª gen+ / AMD Ryzen 1000+). El lanzador ajusta automáticamente los hilos según tu CPU. |
| **GPU** | DirectX 12 (8 GB VRAM recomendados; probado en AMD RX 580 8 GB con emulación de Mesh Shaders en Compute). Compatible también con RX 6000/7000 y NVIDIA GTX/RTX. |
| **RAM** | **32 GB** ideal (cero tirones al correr). Con **16 GB RAM** funciona usando el modo *Anti-Thrash* automático, **pero asegúrate de tener el archivo de paginación de Windows activado en un SSD** (*Administrado por el sistema*, mínimo 25 GB libres) porque el juego reserva ~27–32 GB. |
| **Monitor** | Soporta **60 Hz, 75 Hz, 100 Hz, 120 Hz, 144 Hz+** automáticamente con `ALLOW_TEARING`. |

> **¿Quieres compartir cómo te fue en tu PC?**
> Ejecuta **`Verificar-PC.cmd`** o mira la carpeta de logs en `%LOCALAPPDATA%\OldWolf-RX580-Plus\run-*\stderr.log` y comparte tu modelo de GPU, RAM y los FPS que viste con `F3`.

---

## Qué incluye este build sobre Old Wolf `v0.2.9.1`

Compilado en Rust (`1.98.1`, `x86_64-pc-windows-gnu`, `target-cpu=x86-64-v3` AVX2/FMA/BMI2 + thin LTO) con las exportaciones PE de D3D12 Agility SDK verificadas:

1. **Same-GPU Optical-Flow Frame Generation (`2×` / `3×`) GRATIS** (`crates/victory-gpu/src/igpu_fg.rs`):
   - Desbloquea el generador de cuadros por Optical Flow jerárquico integrado (con máscara de HUD y protección de cámara) en tu **misma GPU principal** mediante `VICTORY_IGPU_FG_SAME_GPU=1`.
2. **Pool de texturas de 2 niveles — Vesper Beta 3A.3** (`crates/victory-gpu/src/pool.rs`):
   - Separa texturas pequeñas (`<= 256 KiB`) en bloques de `4 MiB` y texturas grandes en bloques de `16 MiB` (medido en RX 580: **-869 MB de VRAM** y **10× menos fragmentación**).
3. **Coalescing + Transition Folding de barreras D3D12 — MiniVI `#415` / ReVIctory** (`rec.rs`, `host.rs`, `list.rs`):
   - Fusiona transiciones consecutivas (`A→B→C` → `A→C`), deduplica barreras UAV y reduce cientos de llamadas D3D12 por cuadro.
4. **`NameGate` exacto para compilación de PSOs — MiniVI `#415` / VIctory-xmem** (`pipeline/library/name_gate.rs`):
   - Elimina la contención en el pool fijo de 64 mutex al compilar pipelines en paralelo.
5. **Omisión de cortes redundantes `ExecuteCommandLists` — MiniVI `#415` / ReVIctory** (`queue/behind.rs`, `host.rs`).
6. **Swap chain con `ALLOW_TEARING` + `DXGI_MWA_NO_ALT_ENTER` + EcoQoS Win10 — MiniVI `#414` / ReVIctory**.
7. **Omisión previa de pipelines fijos (`VICTORY_SKIP_PIPELINES`) — VIctory-LITE** (`pipeline.rs`, `make.rs`):
   - Evita compilar en RAM/VRAM los grupos desactivados (RT/BVH/screen-probes/farshadow).
8. **Fix Wave32→Wave64 (`KILL_CONTINUE` + `WAVE64_LANE_FIX`) — MiniVI `#412` / VIctory-xmem** (`victory-shader/src/emit/`, `shader_cache.rs`):
   - Corrige transparencias `discard` en pelo y follaje en GPUs AMD Wave64 con aislamiento automático de caché.

---

## Opciones avanzadas por línea de comandos

Puedes pasar parámetros extra a cualquier `.cmd` o a `launcher\Launch-OldWolf.ps1`:

```powershell
# Probar Calidad en 1664x936 (mas FPS base con 3x mas limpio)
.\Jugar-Calidad-FG3x.cmd -Output 1664x936

# Activar AMD FidelityFX Upscaler (UPSCALER=7)
.\Jugar-Calidad-FG3x.cmd -Upscaler 7

# Cambiar multiplicador de Frame Generation (0 = OFF, 2 = 2x, 3 = 3x)
.\Jugar-Balanceado-FG2x.cmd -Fg 3
.\Jugar-Balanceado-FG2x.cmd -Fg 0

# Activar ModMenu en vivo o apagar sonido / HUD
.\Jugar-Balanceado-FG2x.cmd -WithMenu
.\Jugar-Balanceado-FG2x.cmd -Mute -NoHud
```

---

## Compilar desde el código fuente (Solo desarrolladores)

Si quieres modificar el código Rust y generar tu propio ZIP portable:

```powershell
# Requiere Rust 1.98.1 (target x86_64-pc-windows-gnu + llvm-mingw/mingw-w64)
cargo build --release --locked -p victory

# O compilar y empaquetar el ZIP portable automaticamente:
.\Build-Portable.ps1
```

---

## Solución rápida de problemas

| Problema | Solución |
|---|---|
| *"Windows protegió su PC"* | **Más información → Ejecutar de todas formas**. |
| El juego se cierra al cargar o al correr rápido (16 GB RAM) | Cierra navegador/apps pesadas y verifica que Windows tenga el **Archivo de paginación** en *Administrado por el sistema* en un SSD con 25+ GB libres. |
| Primeros minutos a 3–6 FPS o pelo/objetos tardando en aparecer | Normal mientras compila shaders/PSOs por primera vez. Ejecuta `2_Preparar-Shaders.cmd` una sola vez para acelerarlo mucho. |
| Artefactos raros en el pelo en AMD | Usa `Jugar-Calidad-FG3x.cmd` (ya trae `-Wave64Fix` activado) o lanza `Jugar-Balanceado-FG2x.cmd -Wave64Fix`. |
| Pantalla negra en gráfica integrada (Ryzen 5600G/5700G) o 2–4 GB VRAM | Usa **`Jugar-iGPU-2GB.cmd`** (desactiva Frame Gen Same-GPU y `TEARING`, activa `SAFE_TEXTURE_SHOW`, texturas `512 px` y desborde L0 en RAM compartida). Además, sube el archivo de paginación de Windows en SSD a **32 GB** y, si tu BIOS lo permite, sube el *UMA Frame Buffer* a **4 GB**. |
| Pantalla negra / Driver timeout | Reinicia el juego; si persiste en GPUs muy antiguas, prueba `Jugar-iGPU-2GB.cmd` o `Jugar-MaxFPS-FG2x.cmd -Fg 0`. |

---

## Licencia y Créditos

Licenciado bajo **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)**. Ver [LICENSE](LICENSE) y [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt).

Basado en el trabajo de **Marvisak & contributors** ([VIctory](https://github.com/Marvisak/VIctory)), **Simo** (`@Nharzallah`), **bymsec** ([victory-rx580 / Old Wolf](https://github.com/bymsec/victory-rx580)), y parches comunitarios de **MiniVI**, **ReVIctory**, **monte-alt/vesper**, **VIctory-LITE** y **VIctory-xmem**.
