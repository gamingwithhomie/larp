# ArgenLARP (`larp`)

[![Licencia: GPL-3.0-or-later](https://img.shields.io/badge/licencia-GPL--3.0--or--later-75cafa.svg)](LICENSE)
[![Código de ArgenLARP](https://img.shields.io/badge/código-ArgenLARP-408deb.svg)](https://github.com/bashhie/Argenlarp)

**ArgenLARP** es un fork de [LarpCity](https://github.com/larpcity/larp), basado en el trabajo de CNF y [VIctory](https://github.com/Marvisak/VIctory). Es una capa de compatibilidad que ejecuta un título de Xbox Series en Windows a partir de los archivos que aporta el usuario. Esta integración reúne mejoras de shaders, pipelines, memoria y streaming, junto con un centro de configuración y diagnóstico accesible con **F10**.

El ejecutable sigue llamándose **`larp.exe`**. Se conservan `Larp\`, `settings.ini`, `controls.ini` y las variables `LARP_*` para mantener la compatibilidad con los launchers y la configuración existente.

**Necesitás tu propia copia del juego.** Este repositorio contiene el código de la capa de compatibilidad; no distribuye código ni archivos del juego, sus recursos ni SDK propietarios. El proyecto no está afiliado al desarrollador ni al editor del juego.

## Estado de esta integración

La documentación toma como referencia el archivo `Amerilarp-integration-optimization` y los trabajos recuperados en `larp-workspaces`. La base Git de este checkout es **`73bf4ab`**, de `integration/optimization`; el centro de interfaz se desarrolla sobre ella en **`feat/argenlarp-runtime-center`**. El [registro de cambios y procedencia](docs/argenlarp-changes.md) indica qué pertenece a cada etapa.

Las versiones, paquetes y canales de LarpCity corresponden al proyecto upstream. En la revisión del 8 de diciembre de 2026, ArgenLARP no tenía releases publicadas: la vía disponible para esta integración es [compilar el código](docs/building.md). Las futuras [publicaciones de ArgenLARP](https://github.com/bashhie/Argenlarp/releases) deberán identificar plataforma, commit y dependencias. Las pruebas sintéticas disponibles no garantizan una mejora de FPS.

En esta base, **la barra de título y el mensaje de inicio todavía pueden decir `LarpCity dev` o `LarpCity v…`**. El nuevo panel F10 usa `ARGENLARP`; el número de paquete de Cargo y ese texto no identifican por sí solos el commit. Al reportar un problema, incluí la procedencia del binario y el commit de compilación, si lo conocés.

## Empezar

1. **Prepará un runtime completo.** Para una primera instalación necesitás un paquete FULL compatible o [compilar el proyecto y preparar sus dependencias](docs/building.md). El ZIP de código fuente no contiene los launchers ni las DLL del runtime.
2. **Seleccioná tu juego.** Si el paquete incluye `configure.cmd`, ejecutalo y elegí la carpeta que contiene `game_scarlett_master.exe` y los archivos `.rpf`.
3. **Configurá el shader heap si usás NVIDIA.** Desde PowerShell como administrador, dentro de `Larp\`, ejecutá uno de estos comandos:

   ```powershell
   # Placas de 8–10 GB de VRAM
   .\bin\larp.exe nv-profile --mb 1024
   # Placas de 12 GB o más: alternativa al comando anterior
   .\bin\larp.exe nv-profile --mb 2048
   ```

   Para consultar el valor, usá `.\bin\larp.exe nv-profile` sin privilegios de administrador.

4. **Empezá con Series S si tenés poca VRAM.** `series-s.cmd` es el punto de partida para 8–12 GB; `series-x.cmd` requiere más memoria. En equipos con dos GPU, asigná `Larp\bin\larp.exe` a **Alto rendimiento** en Configuración de Windows → Sistema → Pantalla → Gráficos.
5. **Esperá la compilación inicial.** El juego retiene la entrada hasta terminar los pipelines en cola. Cuando llegue al 100 %, presioná Enter o Start/A si aparece la pantalla de espera gris.

La [guía de instalación](docs/setup-and-quickstart.md) explica las rutas, los presupuestos de memoria, la migración de partidas y el uso de launchers externos.

## Documentación

| Guía | Contenido |
| --- | --- |
| [Instalación y partidas](docs/setup-and-quickstart.md) | Runtime, primer arranque, Series S/X, rutas y migración de saves |
| [Publicaciones y caché](docs/releases.md) | FULL/UPDATE, procedencia, SHA-256 y cambios NONE/PARTIAL/FULL |
| [Centro F10 de ArgenLARP](docs/runtime-center.md) | Navegación, aplicar/cancelar, perfiles, diagnóstico y funciones experimentales |
| [Controles y mandos](docs/controls-and-input.md) | Teclado, mouse, DualSense, SDL3 y `controls.ini` |
| [Problemas y códigos de salida](docs/troubleshooting-and-crashes.md) | Device removed, fallos de arranque, offsets y reportes |
| [Preguntas frecuentes](docs/faq.md) | Resolución, memoria, pantalla completa y compatibilidad |
| [CLI y variables](docs/environment-variables.md) | Comandos de `larp.exe`, precedencia y opciones `LARP_*` |
| [Compilar desde código](docs/building.md) | Toolchain, comprobaciones, Agility, upscalers y ejecución directa |
| [Cambios y procedencia](docs/argenlarp-changes.md) | Aportes del fork, trabajo heredado y evidencia disponible |
| [Índice técnico](docs/README.md) | Informes de rendimiento, auditorías y mantenimiento |

## Qué incorpora ArgenLARP

| Área | Cambio | Evidencia y alcance |
| --- | --- | --- |
| Caché de shaders | Devuelve la traducción obtenida en un miss sin releer el archivo recién escrito; conserva el resultado si falla la publicación en disco | [Pruebas y benchmark del camino de caché](docs/shader-pipeline-performance.md). **Cache: FULL** por la huella del traductor; no modifica el DXIL generado |
| Root signatures | Comparte descripciones equivalentes antes de serializarlas y conserva el caché por bytes y dispositivo | [Validación D3D12 y medición sintética](docs/root-signature-validation.md) |
| VRAM | Serializa la comprobación y reserva de presupuesto para evitar admisiones simultáneas sobre el mismo saldo | [Procedencia y prueba de concurrencia](docs/argenlarp-changes.md#vram) |
| DirectStorage | Reutiliza buffers temporales de lectura y descompresión con retención acotada | [Replay de CPU y costo de memoria](docs/dstorage-scratch-validation.md); el límite de 64 MiB corresponde al scratch ocioso, no a todo DirectStorage |
| Telemetría | Registro CSV opcional de memoria, colas, traducción y creación de pipelines | [Guía de profiling](docs/resource-profiling.md) |
| Interfaz F10 | Unifica Graphics, Developer, Controls, Interface y Experimental; agrega cambios pendientes, perfiles y confirmación del modo de ventana | [Manual del centro](docs/runtime-center.md). Implementación local; requiere validación en juego para la build que se distribuya |

La base conserva DLSS/FSR/DittoSR, generación de cuadros según proveedor y hardware, Reflex, HDR10, teclado y mouse, mandos XInput/PlayStation y localización de la interfaz heredada. La disponibilidad real depende de las DLL, los controladores y el build del juego; **seleccionar una opción no demuestra que el proveedor esté activo**.

## Diagnóstico rápido

| Síntoma | Primer paso |
| --- | --- |
| `0x887A0005` / `0x887A0006` | Revisá shader heap en NVIDIA, GPU seleccionada y memoria. Reproducí con `LARP_D3D12_DRED=1` y conservá los logs |
| `0xC0000005` en `amdxc64.dll` | Identificá el controlador y la build AMD usada; adjuntá el hash de shader y los logs |
| `WaterTarget: no host copy` | Comprobá GPU dedicada, VRAM y memoria comprometida; probá Series S con menor presupuesto |
| `no replacement shaders` | Verificá `bin\shader-replace\` o la [ruta de shaders del build](docs/building.md#runtime) |
| El mando o teclado no responde al inicio | Esperá a que termine la compilación y después descartá interferencias de remapeadores |
| Aparece una partida nueva al migrar | Comprobá el `data_dir` efectivo y copiá **ambas** carpetas `saves\` y `storage\` desde un respaldo |

No hace falta borrar toda la caché para actualizar el driver: los blobs nativos de Windows se separan por adaptador, versión del driver y modo PIX. Una nueva huella del traductor puede regenerar shaders automáticamente. Consultá [publicaciones y caché](docs/releases.md).

## Reportar un problema

Desde la carpeta del runtime, con las mismas variables de rutas que usaste para jugar:

```powershell
.\bin\larp.exe zip-logs
```

El comando imprime la ubicación del ZIP; normalmente queda en `Larp\logs\` si esa carpeta existe. Revisá su contenido antes de compartirlo. Adjuntá procedencia y commit del ejecutable, estado de caché y versión anterior, GPU/VRAM/driver, CPU/RAM, Windows o Proton, perfil Series S/X, variables, complementos y pasos de reproducción.

Buscá primero en los [issues de ArgenLARP](https://github.com/bashhie/Argenlarp/issues). Los [issues](https://github.com/larpcity/larp/issues) y [Discussions de LarpCity](https://github.com/larpcity/larp/discussions) corresponden al upstream: indicá explícitamente si el problema sólo se reproduce en este fork. El [procedimiento de diagnóstico](docs/troubleshooting-and-crashes.md#reportes) detalla qué recopilar.

<a id="building-from-source"></a>

## Compilar

Usá el toolchain fijado en `rust-toolchain.toml`, Visual Studio 2022 C++ Build Tools y Windows SDK con DXC. Desde la raíz:

```powershell
cargo test --workspace --locked
cargo check --workspace --locked --features diagnostics
cargo build --release --locked -p larp
```

El ejecutable queda en `target\release\larp.exe`. Prepará las DLL y las rutas antes de iniciarlo; consultar [la guía de compilación](docs/building.md) evita confundir una dependencia ausente con un fallo del motor.

<a id="running-a-source-build-in-place"></a>

La [ejecución desde el árbol de build](docs/building.md#runtime) admite los shaders compilados en `target\shader-replace\`. Las partidas y cachés deben ir fuera del repositorio.

Leé [CONTRIBUTING.md](CONTRIBUTING.md), [AGENTS.md](AGENTS.md) y las [reglas de mantenimiento del fork](docs/fork-maintenance.md) antes de contribuir. Los cambios de rendimiento necesitan medidas comparables y deben conservar los límites de caché por GPU/driver/PIX.

<a id="credits-contributors--license"></a>
<a id="original-stock-source-vs-enhanced-fork"></a>

## Créditos y licencia

ArgenLARP conserva las atribuciones y la licencia **GPL-3.0-or-later**. Ver [LICENSE](LICENSE).

- **LarpCity y sus colaboradores**, base directa de esta integración: [larpcity/larp](https://github.com/larpcity/larp).
- **CNF**, base original `larp` en el commit `1c2a608`, preservada en la [rama upstream `stock-original`](https://github.com/larpcity/larp/tree/stock-original).
- **VIctory**, de Marvisak y colaboradores, GPL-3.0-or-later.
- **Darner**, de tyr0nsur y colaboradores, GPL-3.0-or-later, por el trabajo de mandos, audio, mouse, HDR y diagnóstico incorporado por la base.
- **XCL**, de ivall y colaboradores, GPL-2.0-only, como referencia de comportamiento.
- **eyyun y los autores del PR upstream #1544**, por el trabajo de reutilización de scratch integrado en el fork.

Los [créditos completos](docs/credits.md) conservan los nombres y aportes de la comunidad presentes en la documentación original.
