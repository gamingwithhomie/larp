# Compilar y ejecutar ArgenLARP

[ArgenLARP](../README.md) · [Instalación](setup-and-quickstart.md) · [Contribuir](../CONTRIBUTING.md)

## Herramientas

- Windows 10/11 de 64 bits para el runtime nativo descrito aquí.
- Git y Rust mediante rustup. **Respetá `rust-toolchain.toml`**, que fija Rust `1.98.1`, target `x86_64-pc-windows-msvc`, rustfmt y Clippy.
- Visual Studio 2022 C++ Build Tools y Windows SDK.
- DXC para compilar los shaders HLSL de reemplazo. El build admite una ruta explícita mediante `DXC`.
- Python 3, opcional, para las herramientas de análisis de mediciones.

La compatibilidad declarada en `Cargo.toml` no reemplaza el toolchain fijado para este checkout. Si tu consola tiene `RUSTUP_TOOLCHAIN=stable` de una guía antigua, comprobá que no esté anulando la selección del repositorio.

## Obtener el código

```powershell
git clone --branch integration/optimization https://github.com/bashhie/Argenlarp.git ArgenLARP
```

Abrí una consola en la carpeta clonada. `integration/optimization` contiene la base integrada; los cambios de interfaz locales de este workspace están en `feat/argenlarp-runtime-center`. Registrá lo que realmente vas a compilar:

```powershell
git rev-parse HEAD
git status --short
rustup show active-toolchain
```

Un ZIP de fuentes carece de metadatos Git propios. No uses el SHA de un repositorio padre para identificarlo; conservá el tag, la URL o el hash del archivo recibido.

## Comprobaciones y build

```powershell
cargo test --workspace --locked
cargo check --workspace --locked --features diagnostics
cargo build --release --locked -p larp
```

El último comando genera `target\release\larp.exe` con el target por defecto. `apps/larp/build.rs` compila los reemplazos HLSL en **`<checkout>\target\shader-replace\`**. En esta base esa salida es explícita: un `CARGO_TARGET_DIR` personalizado puede mover el ejecutable sin mover esa carpeta de shaders.

Las pruebas que crean dispositivos o ejecutan shaders necesitan hardware/runtime compatible. En Windows 10, algunos fixtures SM 6.6 requieren Agility 620 junto a los ejecutables de test y Graphics Tools para la capa de depuración. Un resultado omitido o un test ignorado no equivale a una prueba de hardware aprobada. Ver [validación de root signatures](root-signature-validation.md) y [pruebas de shaders](shader-pipeline-performance.md).

Para un binario con instrumentación adicional:

```powershell
cargo build --release --locked -p larp --features diagnostics
```

`diagnostics` agrega capturas, contadores y niveles de log; no equivale al perfil debug de Cargo. F7/F8 tienen funciones de captura/registro adicionales en esas builds. La instrumentación puede cambiar el rendimiento medido.

<a id="runtime"></a>

## Preparar el runtime

Podés usar un runtime FULL compatible en una carpeta de pruebas separada o ejecutar desde el árbol de build preparando cada pieza. Conservá el ejecutable anterior y los datos originales antes de probar una build nueva.

| Componente | Búsqueda o ubicación | Preparación |
| --- | --- | --- |
| Shaders compilados | `LARP_SHADER_REPLACE`; si no, `shader-replace\` junto al ejecutable y rutas de build admitidas | Usá los generados por ese checkout. Desde `target\release\larp.exe` se detecta normalmente `target\shader-replace\` |
| Agility SDK | `D3D12\D3D12Core.dll` junto a `larp.exe` | Runtime del paquete compatible o [`Microsoft.Direct3D.D3D12` 1.620.2](https://www.nuget.org/packages/Microsoft.Direct3D.D3D12/1.620.2), `build\native\bin\x64\`; `d3d12SDKLayers.dll` de la misma versión para debug |
| DLSS | `LARP_DLSS_PATH` o `dlss\` junto al ejecutable | Carpeta que contiene `nvngx_dlss.dll`; DLSS-G necesita su DLL adicional |
| FSR | `LARP_FSR_PATH` o `fsr\` junto al ejecutable | Runtime compatible que contiene `amd_fidelityfx_loader_dx12.dll` |
| DittoSR | `LARP_DITTOSR_PATH` o `dittosr\` | Opcional; proveedor y configuración compatibles |
| Streamline | `LARP_STREAMLINE_DIR` y rutas de búsqueda documentadas | Opcional; ver [MFG y Streamline](setup-and-quickstart.md#mfg) |
| SDL3 | Carpeta `LARP_SDL_PATH` o `SDL3.dll` junto al ejecutable | Opcional, SDL 3.4.x o posterior de la distribución oficial x64; afecta el backend de mandos |
| Visual C++ runtime | Instalación de Windows | [Visual C++ 2015–2022 Redistributable x64](https://aka.ms/vs/17/release/vc_redist.x64.exe); el programa importa `MSVCP140.dll` y `VCRUNTIME140.dll` |

**No apuntes `LARP_SHADER_REPLACE` a `shaders\replace\`**: contiene fuentes HLSL. Debe apuntar a los reemplazos compilados. Si copiás sólo `larp.exe` a un FULL antiguo, verificá también la compatibilidad de sus reemplazos y DLL.

Sin Agility, la selección puede caer en el runtime D3D12 de Windows y el log lo informa; no significa que mantenga las mismas capacidades. Sin DLSS/FSR, el título sigue su camino propio, que en algunas configuraciones NVIDIA/Series S puede dejar la escena negra. Revisá dependencias antes de diagnosticar un fallo de traducción.

<a id="ejecucion-directa"></a>

## Ejecución directa con datos aislados

Ejemplo desde la raíz del checkout, con rutas que debés adaptar. El juego, los datos, la caché y los logs quedan fuera del repositorio:

```powershell
$env:LARP_GAME_DIR = 'D:\MisJuegos\MiCopia'
$env:LARP_DATA_DIR = 'D:\ArgenLARP-pruebas\data'
$env:LARP_CACHE_DIR = 'D:\ArgenLARP-pruebas\cache'
$env:LARP_DLSS_PATH = 'D:\ArgenLARP-runtime\bin\dlss'
$env:LARP_UPSCALER = 'dlss'
$env:LARP_SHADER_REPLACE = (Resolve-Path -LiteralPath '.\target\shader-replace').Path
New-Item -ItemType Directory -Force -Path 'D:\ArgenLARP-pruebas\logs' | Out-Null
.\target\release\larp.exe config
& .\target\release\larp.exe run (Join-Path $env:LARP_GAME_DIR 'game_scarlett_master.exe') --execute --console series-s 2>&1 | Tee-Object -FilePath 'D:\ArgenLARP-pruebas\logs\play.log'
```

Adaptá el upscaler a tu hardware; el ejemplo no elige FSR para una Radeon automáticamente. No reutilices `LARP_PIPELINE_CACHE_DIR` ni `LARP_CONTROLS_INI` de otra instalación si querés una prueba completamente aislada. Revisá las variables heredadas antes de iniciar.

El ejecutable escribe logs de tracing a stderr; el launcher o la redirección los conserva. `zip-logs` busca en las rutas de paquete `logs\` y `bin\logs\`: un log redirigido a otra carpeta debe adjuntarse por separado. Sus datos se obtienen de `LARP_DATA_DIR` cuando está definido.

## Medir sin confundir resultados

Para una traducción offline comparable, pasá el mismo conjunto de archivos y el mismo número de jobs en ambos builds:

```powershell
.\target\release\larp.exe translate --jobs 8 'D:\MisJuegos\MiCopia'
```

El traductor offline no mide todo el camino de caché runtime ni la compilación del driver. Para memoria y colas, usá el [profiler CSV](resource-profiling.md). Para FPS y frametimes, compará la misma escena, driver, resolución, estado de caché y generación de cuadros. Una prueba sintética D3D12 no certifica una partida completa.
