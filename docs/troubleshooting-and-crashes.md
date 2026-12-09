# Problemas, códigos de salida y reportes

[ArgenLARP](../README.md) · [Instalación](setup-and-quickstart.md) · [Variables](environment-variables.md)

Conservá el log de la ejecución fallida y el primer error relevante, no sólo la última línea. En un paquete suele ser `Larp\logs\play.log`; el registro del título queda en `<data_dir>\7952987A\crashes.log`. En una ejecución directa, la salida se conserva donde la redirija tu consola.

## 1. Códigos principales

| Decimal | Hexadecimal | Significado y primer diagnóstico |
| --- | --- | --- |
| `-2005270523` | `0x887A0005` | Device removed: el driver o dispositivo terminó la ejecución; revisá motivo, DRED, memoria y shader heap en NVIDIA |
| `-2005270522` | `0x887A0006` | Device hung: capturá breadcrumbs y dirección de fallo con DRED |
| `-1073741819` | `0xC0000005` | Access violation: identificá módulo y stack; no todos los casos son fallos AMD |
| `-1073740791` | `0xC0000409` | Terminación deliberada/fail-fast; si dice `WaterTarget`, revisá los errores de creación que aparecen antes |
| `-2147483645` | `0x80000003` | Breakpoint/assert del título; el offset y build determinan el diagnóstico |
| `78` | `0x4E` | La capa rechazó la GPU sin DXR; comprobá capacidades y driver |

<a id="2-detailed-fixes-for-common-errors"></a>
<a id="device-removed"></a>

## 2. Device removed o hung

1. Registrá versión/commit del ejecutable, GPU, driver, perfil y estado de caché.
2. En NVIDIA, consultá `larp.exe nv-profile`. Si el heap está sin configurar, usá los [valores y permisos de instalación](setup-and-quickstart.md#shader-heap-de-nvidia).
3. Verificá el adaptador realmente elegido y el presupuesto de memoria. Probá Series S antes de modificar varias opciones a la vez.
4. Para una reproducción diagnóstica, fijá DRED **en el entorno que llega al ejecutable**:

   ```powershell
   $env:LARP_D3D12_DRED = '1'
   ```

   Usá la [ejecución directa](building.md#ejecucion-directa) o agregá la variable después del bloque de limpieza de `launch.ps1`. Establecerla en otra consola no sirve si el launcher la borra.

5. Adjuntá el log completo y `zip-logs`. El motivo de remoción, la última lista y la dirección de page fault ayudan a distinguir los casos.

`no breadcrumbs (0x887A0004)` en logs antiguos indica que no se obtuvo esa información; no es por sí solo el motivo de la remoción. El heap de NVIDIA es una causa conocida, no una explicación universal para todos los `0x887A0005`.

Para aislar un problema del runtime o de reemplazos, se pueden probar **por separado** `LARP_BYTE_VIEWS=0`, `LARP_AGILITY=0` o `LARP_SHADER_REPLACE=0`. Cambian caminos distintos y pueden invalidar trabajo de caché o alterar la imagen; registrá el resultado y quitá el override después. No son presets recomendados para jugar.

### Radeon y `amdxc64.dll`

Si el stack falla dentro de `amdxc64.dll` al compilar, identificá driver, build AMD y hash del último shader/pipeline. Los workarounds dependen de la rama; las notas de una release AMD upstream no prueban que estén todos presentes en cualquier build del fork.

Probá un paquete AMD de procedencia y compatibilidad conocidas. Conservá la caché y dejá que la huella seleccione las entradas válidas. Para comparar con caché vacía, usá **otra carpeta** mediante `LARP_CACHE_DIR` y, si estaba fijado, otro `LARP_PIPELINE_CACHE_DIR`. Evitá borrar la instalación de trabajo como primer paso.

### `WaterTarget: no host copy`

El mensaje final no distingue por sí solo falta de memoria y fallo de inicialización del dispositivo. Buscá antes `host device`, errores HRESULT, capacidades o fallos de asignación. Verificá:

- GPU dedicada seleccionada y driver compatible con las funciones del título.
- Agility/D3D12 realmente cargado; una DLL ausente o incompatible puede cambiar el runtime usado.
- VRAM, commit de Windows y archivo de paginación administrado por el sistema.
- Series S y presupuesto de streaming razonable para la placa, cambiando un ajuste por prueba.

No se atribuye un porcentaje de estos casos a notebooks ni se promete que bajar el presupuesto resuelva un fallo de creación del dispositivo.

## 3. Arranque y dependencias

| Síntoma | Comprobación |
| --- | --- |
| `no replacement shaders` | `bin\shader-replace\` en un paquete o `target\shader-replace\` del checkout; `LARP_SHADER_REPLACE` debe apuntar a compilados, no HLSL |
| Falta `MSVCP140.dll` / `VCRUNTIME140.dll` | Instalar Visual C++ Redistributable x64 compatible |
| Se abre y cierra una consola | Ejecutar el launcher desde una consola abierta; comprobar `game-dir.txt`, ejecutable y errores de `options.ini` |
| `options.ini: not an option: game_dir` | Seleccionar el juego con `configure.cmd`; para ejecución directa usar `LARP_GAME_DIR` |
| Interfaz visible y escena negra | Revisar DLL y estado de DLSS/FSR, shaders y capacidades; el camino propio del título puede fallar en algunas configuraciones |
| Shader Model/mesh shader no admitido | Comprobar funciones del dispositivo; borrar texturas o reinstalar no agrega capacidades |
| Advertencia o detección del antivirus | Verificar origen y SHA-256, inspeccionar el código o compilar; no asumir automáticamente un falso positivo |

Ver [dependencias del build](building.md#runtime). Los scripts y opciones de cada paquete pueden diferir: un valor válido para `larp.exe` no necesariamente está admitido por su `options.ini`.

## 4. Breakpoints por offset

Estos offsets se conservan como referencia para el build del juego documentado por la base. En otro build, la misma dirección puede tener otro significado. Compará también módulo, stack y primeras líneas de error.

| Offset en `larp-image-…dll` | Indicio documentado | Qué revisar |
| --- | --- | --- |
| `+0x3e42541` | Base de texturas gráficas ausente | `<game_dir>\data\ttdb\graphics\ttdb_graphics.ttpf`, `34.411.776` bytes en el build documentado |
| `+0x247af2d` | Assert del pool UI tras cambiar resolución | Build de capa con soporte para ese preset; volver a resolución por defecto desde un respaldo de configuración |
| `+0x2219650` | Camino Series S con `upscaler_mode=native` | Probar Quality/Performance en vez de native |
| `+0x2237178` / `+0x2237320` | Fallo al montar paquetes | Ejecutable y `appdata0.rpf` en el mismo nivel; integridad y nombres de `.rpf` |
| `+0x1ce6e13` / `+0x29defb1` | Lecturas de archivos truncados o corruptos | Verificar tu copia original; el tamaño aparente no descarta contenido vacío |
| `+0x4dcbc9d`, frame 82 | Camino de salida de audio documentado por la base | Primeros errores de dispositivo de audio y build de capa; reiniciar tras seleccionar un dispositivo válido |
| `+0x2215c35` / `+0x23cf683` | Watchdog tras un stall prolongado | La causa del bloqueo anterior; capturar stacks y colas |

Para investigar el watchdog existe `LARP_STACKS_AT_KILL=1`. `LARP_TITLE_WATCHDOG=0` desactiva ese límite en el build compatible: un bloqueo real entonces puede quedar indefinido; no lo presenta como corregido.

## 5. Entrada, imagen, audio y caché

### No responde al inicio

Esperá el final de la compilación. Si ya terminó y la pantalla gris espera entrada, presioná Enter o Start/A. Después, revisá modo de entrada, backend SDL/HID/XInput y remapeadores. El [manual de controles](controls-and-input.md) explica los casos DualSense y la ruta de `controls.ini`.

### Un valor de F10 no cambia

En el centro nuevo, comprobá pendientes y Apply. Si la fila está fijada por el entorno, cambiá la variable o el argumento de origen. Revisá si requiere reinicio o reset del título. El estado runtime de un proveedor es distinto del valor solicitado. Ver [centro F10](runtime-center.md).

### Tirones, RAM o VRAM elevadas

Registrá la misma ruta y separá los FPS del título de la generación de cuadros. Usá F9 o Developer para observar intervalos, commit y presupuestos; las medias del 1 % lento no son P99. La [telemetría CSV](resource-profiling.md) permite seguir colas y memoria, pero no atribuye toda la memoria privada a una causa.

No actives la retención de todos los PSO (`LARP_KEEP_GRAPHICS_PIPELINES=1`) como solución general: está prevista para sistemas con al menos 64 GB de RAM y margen de commit. La retención del subconjunto dibujado tiene otra política y su propio límite de protección.

### Audio ausente o con cortes

Verificá dispositivo de salida, primer error de audio y commit. La base incorpora conversión Opus/PCM y continuidad XMA2, pero eso no certifica que todo fallo de audio esté resuelto. Si el problema coincide con generación de cuadros, compará una ejecución con FG desactivado. `LARP_AUDIO_LOCK` y el bypass de reverb cambian caminos concretos; registralos si los probás.

### Recompila en cada ejecución

Comprobá que usás la misma build, rutas y configuración; si cambió el driver, GPU, runtime, captura o huella, el cambio de ámbito puede ser esperado. Una caché en disco no garantiza que todos los objetos estén residentes en RAM.

Para investigar el warm manifest, probá una ejecución con `LARP_WARM_MANIFEST=verify` o deshabilitalo con `0` y compará los logs. Conservá el resto de la caché. Una prueba con otra carpeta permite comparar sin perder los datos anteriores.

### Linux / Proton

Usá los scripts del paquete Linux y verificá Wine/Proton/vkd3d-proton, driver y Mesa cuando corresponda. El soporte de un workaround de Windows no implica que aplique bajo Wine. La referencia de variables identifica los caminos `LARP_WINE_NO_SPARSE`, `LARP_PIPELINE_BLOBS` y otros; cualquier comparación debe especificar esos valores. Los informes de este fork no certifican hardware AMD/Linux.

<a id="reportes"></a>

## 6. Reportar un problema

Buscá una coincidencia en los [issues de ArgenLARP](https://github.com/bashhie/Argenlarp/issues) antes de abrir otro. Agregá la reproducción y evidencia al existente si coincide. Si también falla en LarpCity, indicá la build upstream exacta; sus [issues](https://github.com/larpcity/larp/issues) y backlogs `#2714` / `#2704` tienen reglas propias de coordinación.

Desde el runtime y con las rutas de la ejecución:

```powershell
.\bin\larp.exe zip-logs
```

El comando recopila logs de las rutas de paquete y configuración encontrada, oculta rutas de perfil comunes e imprime el destino. Suele escribir en `Larp\logs\` si existe; de lo contrario usa la raíz del paquete. **No recopila automáticamente cualquier CSV o log redirigido a una carpeta externa, ni los snapshots nuevos del centro**: adjuntalos por separado cuando correspondan y revisalos antes de compartir.

Incluí estos datos:

- Repositorio de origen, release/tag y commit exacto; diferencias locales si compilaste. No deduzcas el SHA del texto `LarpCity dev` ni de un repositorio padre.
- Caché nueva o existente, versión anterior que la generó y rutas personalizadas.
- GPU, VRAM y driver; CPU y RAM; sistema operativo y versiones de Proton/Mesa cuando correspondan.
- Perfil Series S/X, resolución, upscaler, generación de cuadros y variables/INI que cambiaste.
- Módulos externos, launcher y pasos concretos; frecuencia del fallo y comparación con un build anterior.
- ZIP de logs, y para `0x887A0005` / `0x887A0006`, una reproducción con `LARP_D3D12_DRED=1`.
