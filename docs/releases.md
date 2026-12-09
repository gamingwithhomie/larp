# Publicaciones, paquetes y caché

[Volver a ArgenLARP](../README.md) · [Instalación](setup-and-quickstart.md)

## Identificar la procedencia

Las [publicaciones de ArgenLARP](https://github.com/bashhie/Argenlarp/releases) y las [de LarpCity](https://github.com/larpcity/larp/releases) pertenecen a proyectos diferentes. Una versión `v1.x` de LarpCity no identifica una versión de ArgenLARP. Los nombres anteriores `bashhie/larp` y `bashhie/Amerilarp` aparecen en los informes históricos; el remoto configurado en este checkout es `bashhie/Argenlarp`.

En la revisión del 8 de diciembre de 2026, la API de ArgenLARP no devolvió releases publicadas. Esta documentación describe una integración de código y el centro F10 de su rama de interfaz; para probarlos, seguí la [guía de compilación](building.md) y prepará las dependencias. Si se publica un paquete, revisá repositorio, tag, commit, plataforma, GPU y notas del archivo concreto.

El título de ventana y el mensaje de inicio conservan el nombre heredado `LarpCity` en esta base. `larp.exe --version` informa la versión de Cargo; no reemplaza la identificación del commit ni la del paquete.

<a id="channels"></a>

## Plataformas y canales

| Entorno | Qué comprobar |
| --- | --- |
| Windows NVIDIA | Build para NVIDIA, dependencias del runtime y shader heap del perfil de `larp.exe` |
| Windows AMD Radeon | Build y notas específicas de AMD; las soluciones de compilador y heap dependen de la rama y el driver |
| Linux / SteamOS / Proton | Paquete y scripts de Proton/vkd3d-proton; no hay un port Vulkan nativo anunciado por esta integración |
| Build de desarrollo | Commit y diferencias locales; pruebas ejecutadas y hardware utilizado |

LarpCity usa canales Stable, AMD test y Linux test. Esos nombres describen sus publicaciones; no certifican la cobertura de hardware de ArgenLARP. Los informes locales disponibles cubren pruebas concretas en Windows NVIDIA y replays de CPU. La validación de AMD, Linux y juego debe declararse para cada build.

## FULL, UPDATE y código fuente

| Tipo de descarga | Qué aporta | Cuándo usarla |
| --- | --- | --- |
| **FULL** | Runtime completo según su manifiesto: launchers, `larp.exe`, shaders compilados y dependencias redistribuibles | Primera instalación o runtime nuevo |
| **UPDATE** | Los archivos que indiquen sus notas; en paquetes upstream suele reemplazar `bin\larp.exe` | Sólo sobre un runtime compatible ya completo |
| **Source code (zip/tar.gz)** | Código del tag o rama | Compilar; no equivale a un runtime listo para jugar |

Usá los nombres de los archivos que realmente publique el repositorio para ese tag. Las convenciones de nombres han cambiado: no deduzcas el nombre del ZIP ni la plataforma a partir de un ejemplo de una guía anterior.

## Actualizar conservando partidas y cachés

1. Cerrá el juego y guardá un respaldo de la carpeta de datos efectiva. Con launchers de paquete suele ser `Larp\data\`; en ejecución directa puede ser `%LOCALAPPDATA%\larp\data\`.
2. Leé las instrucciones del archivo que vas a instalar. Un UPDATE necesita las DLL y los shaders compatibles de la instalación anterior.
3. Para un FULL nuevo, extraelo en otra carpeta y copiá `data\`, `cache\`, `game-dir.txt` y tu configuración de usuario según las notas. Conservá la instalación anterior hasta comprobar la nueva.
4. Si reemplazás un ejecutable compilado por vos, guardá antes el anterior y registrá el commit del nuevo. No mezcles shaders de reemplazo de versiones distintas sin comprobar compatibilidad.
5. Confirmá las rutas efectivas con `larp.exe config` en el mismo entorno que usa el launcher.

Los launchers pueden reemplazar `launch.ps1` o limpiar variables heredadas. Revisá las personalizaciones al actualizar. Los perfiles propios del centro F10 viven bajo `<data_dir>\7952987A\argenlarp\` y se conservan junto con el directorio de datos.

## Qué significa el impacto de caché

| Etiqueta | Interpretación |
| --- | --- |
| **Cache: NONE** | El cambio no invalida por sí mismo la traducción ni los blobs. Otra GPU, driver, runtime, captura o configuración puede requerir compilación |
| **Cache: PARTIAL** | Cambian algunas identidades o aparecen pipelines nuevos; las notas deben especificar el alcance |
| **Cache: FULL** | Cambia la huella del traductor o los shaders de reemplazo; la primera ejecución puede regenerar traducciones y pipelines afectados |

**Conservá la caché.** La huella selecciona automáticamente las entradas compatibles; borrar la carpeta sólo pierde trabajo reutilizable. Los blobs nativos de Windows se separan por adaptador, driver y modo PIX. Si la identidad está incompleta, se reutilizan sólo en memoria durante el proceso, sin recurrir a blobs antiguos de otro entorno.

La devolución directa de traducciones integrada en `73bf4ab` es **Cache: FULL**: aunque no cambia el formato ni el DXIL, `shader_cache.rs` participa en la huella del traductor. Root sharing, reservas de VRAM, scratch de DirectStorage y telemetría se documentaron como **Cache: NONE** en sus cambios originales. La presente reescritura de documentación es **Cache: NONE**.

Cambiar `LARP_PIPELINE_CACHE_DIR` o `pipeline_cache_dir` selecciona una ubicación; no mueve los archivos existentes. Ver [rutas y variables](environment-variables.md#rutas).

## Verificar una descarga

Compará el resultado con el SHA-256 publicado para **ese mismo archivo**:

```powershell
Get-FileHash -LiteralPath '.\archivo-descargado.zip' -Algorithm SHA256
Get-FileHash -LiteralPath '.\Larp\bin\larp.exe' -Algorithm SHA256
```

Un hash confirma igualdad con el valor de referencia. Guardá además tag, commit y fuente de la descarga para poder reproducir un reporte o volver al build anterior.
