# Instalación, primer arranque y migración de partidas

[ArgenLARP](../README.md) · [Publicaciones](releases.md) · [Compilar](building.md)

## 1. Requisitos y carpetas

Necesitás tu propia copia descomprimida del juego y un runtime de la capa de compatibilidad. El código fuente de ArgenLARP no incluye los archivos del juego, los launchers del paquete ni las DLL externas.

En Windows, prepará un sistema de 64 bits, un driver actualizado y una GPU con las funciones D3D12 que requiere el título: Shader Model 6.6, mesh shaders y DXR para los caminos que las usan. El log informa las capacidades realmente disponibles. Una GPU sin DXR se rechaza por defecto con salida 78; forzar el arranque no agrega las funciones que faltan.

La carpeta del juego debe contener `game_scarlett_master.exe`, los `.rpf` y la estructura `data\` completa. Para el build cubierto por los diagnósticos, `data\ttdb\graphics\ttdb_graphics.ttpf` tiene `34.411.776` bytes.

Un paquete Windows FULL suele tener esta estructura; comprobá su manifiesto:

```text
Larp\
├── configure.cmd
├── series-s.cmd
├── series-x.cmd
├── options.ini
├── game-dir.txt                 creado al seleccionar el juego
├── controls.ini                 opcional
├── cache\                       datos derivados
├── data\                        partidas y configuración persistente
├── logs\                        salida del launcher
└── bin\
    ├── larp.exe
    ├── launch.ps1
    ├── D3D12\                   Agility SDK
    ├── shader-replace\          shaders compilados de esa build
    ├── dlss\                    modelos/DLL de DLSS
    ├── fsr\                     runtime de FSR
    ├── streamline\              opcional: backend NVIDIA Streamline
    └── SDL3.dll                 opcional: mandos adicionales
```

**Source code (zip)** contiene fuentes, no esta instalación completa. Si compilás, seguí [preparación del runtime](building.md#runtime). Si usás un runtime upstream como base, identificá por separado ese paquete y el ejecutable del fork que colocás en él.

## 2. Primer arranque en Windows

### Seleccionar la carpeta del juego

Ejecutá `configure.cmd`, si está incluido, y elegí la carpeta con el ejecutable y los `.rpf`. El launcher guarda la ruta en `game-dir.txt`. No agregues `game_dir = ...` a `options.ini`: el launcher no acepta esa opción. Para ejecución directa existe `LARP_GAME_DIR`.

### Shader heap de NVIDIA

Consultá el valor desde PowerShell en `Larp\`:

```powershell
.\bin\larp.exe nv-profile
```

Para establecerlo, abrí PowerShell **como administrador** y elegí un valor:

```powershell
# 8–10 GB de VRAM
.\bin\larp.exe nv-profile --mb 1024
# 12 GB o más: alternativa al anterior
.\bin\larp.exe nv-profile --mb 2048
```

El comando modifica el perfil del driver para `larp.exe`; no requiere NVIDIA Profile Inspector. Una consulta posterior permite comprobar el resultado. Ejecutá el juego normalmente, sin elevarlo. El comando no aplica a Radeon.

### Elegir la GPU y el perfil

En notebooks o equipos con iGPU, agregá `Larp\bin\larp.exe` a Configuración de Windows → Sistema → Pantalla → Gráficos y elegí **Alto rendimiento**. Comprobá en el log o en F10 → Developer → Overview qué adaptador se utilizó.

| VRAM | Punto de partida | Ajuste ante presión de memoria |
| --- | --- | --- |
| 16 GB o más | `series-x.cmd` | Reducir resolución de salida o presupuesto si otras aplicaciones usan VRAM |
| 12 GB | `series-s.cmd` | Probar Series X sólo tras medir margen de memoria |
| 8–10 GB | `series-s.cmd` | `stream_budget = 2500` como prueba inicial; bajar a 2000 si hace falta |
| 6 GB | Series S, de forma experimental | Menor escala interna y detalle de texturas; no se garantiza memoria suficiente |

Estos valores son puntos de partida, no requisitos mínimos certificados ni promesas de FPS. `stream_budget` limita el streaming del título; `card_budget` limita el presupuesto que usa la capa al menor valor entre el solicitado y el del sistema. Ambos se aplican al arrancar. Mantené un archivo de paginación administrado por Windows y espacio libre: VRAM, RAM física y memoria comprometida son límites distintos.

### Iniciar y esperar la compilación

Usá `series-s.cmd` o `series-x.cmd` desde el runtime. El primer arranque puede compilar muchos pipelines. La entrada del juego se retiene hasta que termine la cola; el log anuncia:

```text
pipelines: every queued one is made, the title gets its input
```

Si después del 100 % aparece una pantalla gris sin errores, presioná **Enter** o **Start/A** para continuar. Una pantalla negra persistente con audio requiere otro diagnóstico; revisá las DLL del upscaler y los logs.

**F10** abre la configuración; **F9** alterna el HUD de rendimiento. Ver [manual del centro F10](runtime-center.md).

## 3. Configuración, actualizaciones y rutas

| Archivo o carpeta | Función |
| --- | --- |
| `options.ini` | Opciones que entiende el launcher del paquete; su lista puede diferir de la del ejecutable |
| `<data_dir>\7952987A\settings.ini` | Opciones persistentes del título y de la capa |
| `<data_dir>\7952987A\menu_style.ini` | Preferencias del menú y opciones de inicio |
| `controls.ini` | Bindings y opciones de entrada; la ruta cargada aparece en el log |
| `<data_dir>\7952987A\argenlarp\profiles\` | Perfiles gráficos del nuevo centro F10 |
| `<cache_dir>\` | Traducciones y otros datos derivados |

Los launchers de paquete suelen establecer `LARP_DATA_DIR` y `LARP_CACHE_DIR` en `Larp\data` y `Larp\cache`. Sin esas variables, Windows usa `%LOCALAPPDATA%\larp\data` y `%LOCALAPPDATA%\larp\cache`.

```powershell
.\bin\larp.exe config
```

Ejecutá la consulta en el mismo entorno que inicia el juego: las variables fijadas dentro de un script no quedan necesariamente en la consola que lo llamó. El bloque de limpieza de `bin\launch.ps1` puede eliminar variables `LARP_*` heredadas; agregá tus ajustes después de ese bloque o usá [ejecución directa](building.md#ejecucion-directa).

Conservá `data\` y `cache\` al actualizar. El cambio de GPU/driver/PIX usa otro ámbito de blobs automáticamente. Un cambio FULL del traductor usa otra huella; no necesita borrar los archivos anteriores. Para mover sólo los pipelines, configurá `LARP_PIPELINE_CACHE_DIR` o `pipeline_cache_dir` y copiá los archivos con el juego cerrado. Ver [actualizaciones y caché](releases.md).

<a id="4-migrating-game-saves-darner--victory--foxhound--larp"></a>
<a id="partidas"></a>

## 4. Migrar partidas

Los proyectos base usan el mismo formato de contenedor de guardado, pero verificá la migración con un respaldo antes de continuar una partida.

1. Cerrá ambos runtimes y respaldá origen y destino.
2. Localizá el perfil anterior: por ejemplo `%LOCALAPPDATA%\darner\data\7952987A\` o `%LOCALAPPDATA%\victory\data\7952987A\`.
3. Copiá **las dos carpetas `saves\` y `storage\`** al perfil de destino efectivo.
4. Verificá el nivel de carpetas y abrí el juego para comprobar que reconoce la partida.

```text
<data_dir>\7952987A\
├── saves\
└── storage\
```

Evitá una carpeta duplicada como `7952987A\7952987A\saves`. No copies `settings.ini`, `menu_style.ini` ni `temp\` desde otro port como parte de la migración. Si aparece una partida nueva, cerrá el juego y revisá las rutas antes de sobrescribir el respaldo.

## 5. AmericasLauncher y launchers alternativos

AmericasLauncher es opcional. Si su versión admite el esquema `runners.json` documentado por la base, cerralo y respaldá `<AmericasLauncher>\Data\runners.json` antes de agregar esta entrada al array existente:

```json
{
  "id": "argenlarp",
  "name": "ArgenLARP",
  "gitUrl": "https://github.com/bashhie/Argenlarp.git",
  "dependencies": [
    { "name": "Git", "wingetId": "Git.Git", "check": "command:git" },
    { "name": "Visual Studio Build Tools (C++)", "wingetId": "Microsoft.VisualStudio.2022.BuildTools", "check": "vsbuildtools" },
    { "name": "Rust (rustup)", "wingetId": "Rustlang.Rustup", "check": "command:rustup" }
  ],
  "buildCommands": ["cargo build --release --locked -p larp"],
  "exe": "target\\release\\larp.exe",
  "launchArgs": "run \"{gameExe}\" --execute --console series-s",
  "notes": "Fork ArgenLARP. Preparar DLL externas y rutas de datos/cache fuera del repositorio.",
  "recommended": {}
}
```

Es un ejemplo de configuración, no una integración probada con todas las versiones del launcher. Comprobá qué rama clonó; para la base integrada se usa `integration/optimization`, y el centro F10 de este checkout está en `feat/argenlarp-runtime-center`. Prepará las DLL descritas en [compilación](building.md) y configurá las rutas. No se requiere `LARP_SHADER_REPLACE` si el build encuentra sus shaders compilados; si no los encuentra, apuntá a `target\shader-replace` de ese checkout.

Los argumentos posteriores a `--` se pasan al juego. Para omitir su introducción con el argumento de los launchers base, agregá ` -- -skipToIIS` a `launchArgs`.

También hay [plantillas `.bat`](launchers/README.md) para teclado, Xbox y PlayStation.

<a id="6-mfg-unlocker-and-streamline-dlss-frame-generation"></a>
<a id="mfg"></a>

## 6. MFG Unlocker y Streamline

La base admite el backend NGX propio y NVIDIA Streamline. La generación depende de GPU, DLL, driver y proveedor. El multiplicador solicitado no demuestra que se estén generando cuadros.

```powershell
$env:LARP_MFG_UNLOCKER = '1'
```

En RTX 40/50, la base incorpora un unlocker nativo que puede solicitar 2x–6x con un runtime DLSS-G compatible. No necesita una DLL de unlocker externa en ese caso. Para un [MFG Unlocker externo](https://github.com/dashdogy/MFG-Unlocker), el camino previsto es Streamline; las limitaciones del proveedor siguen vigentes.

| Pieza | Ubicación |
| --- | --- |
| DLSS Super Resolution | `bin\dlss\nvngx_dlss.dll` o `LARP_DLSS_PATH` |
| Streamline | `LARP_STREAMLINE_DIR`, o una carpeta de búsqueda con `sl.interposer.dll`, `sl.common.dll`, `sl.dlss_g.dll`, `sl.reflex.dll`, `sl.pcl.dll` y `nvngx_dlssg.dll` |
| Unlocker externo | `mfg\` o `bin\mfg\` del paquete; alternativamente la ruta completa de `LARP_MFG_UNLOCKER_DLL` |

Con `LARP_FG_BACKEND` sin definir, un unlocker externo y Streamline completos pueden seleccionar ese backend automáticamente. Si fijás `LARP_FG_BACKEND`, incluso a `ngx`, esa elección tiene prioridad. Si faltan archivos, el log informa el motivo y puede mantenerse la presentación sin generación.

En F10, elegí el generador y activá la generación; revisá el estado runtime. Si usás un unlocker externo, su propio menú puede controlar el multiplicador (Backspace por defecto en el mencionado). En RTX 20/30 se han documentado límites y errores NGX como `0xBAD00004`; no son una garantía de compatibilidad del fork.

## 7. Linux y Proton

La compatibilidad Linux heredada usa el ejecutable Windows mediante Wine/Proton y vkd3d-proton. Elegí un paquete que incluya los scripts y su guía `README-LINUX.txt`; no ejecutes los wrappers PowerShell de Windows como si fueran scripts Linux. Los informes de optimización de este checkout no constituyen validación de hardware AMD/Linux.
