# Preguntas frecuentes de ArgenLARP

[ArgenLARP](../README.md) · [Instalación](setup-and-quickstart.md) · [Problemas y reportes](troubleshooting-and-crashes.md)

## 1. ¿ArgenLARP es LarpCity o el larp original?

Es un fork de LarpCity. Conserva su historia y los aportes de CNF, VIctory, Darner y la comunidad. Los nombres Amerilarp y `bashhie/larp` aparecen en etapas anteriores de publicación. El [registro de procedencia](argenlarp-changes.md) explica los cambios integrados y el trabajo de interfaz local.

En esta base, algunos mensajes y la barra de título todavía dicen LarpCity. El ejecutable sigue siendo `larp.exe`; para identificarlo usá la fuente de descarga y el commit de compilación.

## 2. ¿Incluye el juego o lo descarga?

Necesitás tus propios archivos. El repositorio contiene código de la capa de compatibilidad y pruebas sintéticas; no incluye ni obtiene el juego o sus recursos. Las DLL externas necesarias se preparan por separado o se obtienen de un paquete runtime compatible.

## 3. ¿Qué cambia entre Series S y Series X?

Cambian el modelo de consola que ve el título y sus presupuestos/caminos de render. La base documenta salida inicial de 1920×1080 para Series S y 3840×2160 para Series X, con render interno dependiente de la escala del upscaler. Series X puede usar más VRAM incluso si elegís una salida menor.

La resolución de salida se fija al inicio. Quality/Balanced/Performance del upscaler ajustan la resolución interna; no son equivalentes a cambiar la salida. Los presets ultrawide dependen de hooks del build compatible.

## 4. ¿Cómo pongo pantalla completa?

Alt+Enter alterna ventana y borderless. `LARP_DISPLAY_MODE=borderless` lo solicita al inicio. El nuevo F10 ofrece un flujo con confirmación y reversión para ese cambio de ventana. No se ofrece fullscreen exclusivo ni selección de frecuencia o GPU en caliente.

## 5. ¿Por qué no encuentro `configure.cmd` o `series-s.cmd`?

Pueden estar ocultas las extensiones en el Explorador, o descargaste las fuentes en vez de un paquete FULL. Los scripts forman parte del runtime, no del checkout de código actual. Ver [tipos de descarga](releases.md#full-update-y-código-fuente) y [compilación](building.md).

## 6. ¿Necesito NVIDIA Profile Inspector?

La base incorpora `larp.exe nv-profile`. Consultá el estado sin elevar; usá `--mb 1024` para 8–10 GB o `--mb 2048` para 12 GB o más desde una consola de administrador si necesitás configurarlo. El perfil debe corresponder al ejecutable `larp.exe`, no al nombre de otro port. Esto atiende una causa conocida de device removed, no todos sus casos.

## 7. ¿Las optimizaciones garantizan más FPS o menos RAM?

No hay una comparación de gameplay que certifique esas mejoras para todo el fork. Hay replays de CPU, benchmarks de caché, pruebas de concurrencia y un dispatch D3D12 sintético. Algunos resultados de caché tienen regresiones de cola; el scratch reutilizable retiene más memoria para evitar asignaciones. Las [mediciones y sus límites](argenlarp-changes.md#qué-demuestran-las-mediciones-disponibles) se atribuyen a sus builds originales.

## 8. ¿Qué muestra F9 y qué hace F10?

F9 alterna el HUD de rendimiento. F10 abre el centro de configuración en Graphics. El centro nuevo agrega Developer, perfiles y aplicar/cancelar; el ejecutable del archivo Amerilarp conserva el menú anterior. Las medias del 1 % y 0,1 % más lento no deben leerse como percentiles P99/P99,9. Ver [manual F10](runtime-center.md).

## 9. ¿Por qué no se aplica una opción o un perfil?

Puede estar pendiente de Apply, requerir reset/reinicio, estar fijada por el entorno o no tener un proveedor disponible. El estado solicitado y el runtime son distintos. Un perfil gráfico guardado no prueba que DLSS, FSR o frame generation hayan quedado activos. Las opciones de Experimental no tienen el mismo nivel de validación que las funciones soportadas.

## 10. ¿Cómo cambio de mando a teclado o uso DualSense?

`LARP_CONTROLS=auto` gestiona la prioridad del mando; `mnk` mantiene el mapeo de teclado/mouse y `pad` evita su captura. La selección de prompts se realiza al inicio. DualSense/DS4 usan el backend HID propio cuando corresponde; SDL3 puede cambiar la fuente de entrada y los efectos disponibles. Consultá [controles](controls-and-input.md).

## 11. ¿Por qué no reconoce la partida migrada?

Comprobá el directorio de datos efectivo y copiá **saves y storage**, con el juego cerrado y un respaldo. No copies la configuración de otro port como parte de la migración. Evitá duplicar el nivel `7952987A`. Si aparece una partida nueva, detené la prueba y verificá las rutas antes de sobrescribir datos. Ver [migración](setup-and-quickstart.md#partidas).

<a id="12-where-are-the-cache-and-data-folders-and-can-i-move-them"></a>

## 12. ¿Dónde están los datos y la caché? ¿Puedo moverlos?

En Windows, la ejecución directa usa `%LOCALAPPDATA%\larp\data` y `%LOCALAPPDATA%\larp\cache` si no hay overrides. Los launchers de paquete suelen usar `Larp\data` y `Larp\cache`. Sin `LOCALAPPDATA`, se usa la base XDG o `~/.cache/larp` según el entorno.

`LARP_DATA_DIR` y `LARP_CACHE_DIR` permiten elegir carpetas fuera del repositorio. `LARP_PIPELINE_CACHE_DIR` o `pipeline_cache_dir` mueven sólo la selección de ubicación de pipelines; los archivos no se trasladan solos. Ejecutá `larp.exe config` con el mismo entorno de arranque para comprobar las rutas.

**`data` contiene partidas y se debe conservar. `cache` contiene datos derivados.** Al cambiar driver, los blobs nativos usan otro ámbito; al cambiar el traductor, se usa otra huella. No hace falta borrar toda la caché después de cada actualización.

## 13. ¿Puedo desactivar viñeta, cambiar clima o crear entidades?

No hay un ajuste confirmado para desactivar la viñeta. El campo experimental de resolución de lens flares no es un interruptor ni una corrección validada de HDR/FG. La base no expone una API segura de spawn, clima o hora para el centro. La auditoría documenta esas limitaciones; no se presentan controles sin respaldo en el motor.

## 14. ¿Está probado en AMD y Linux?

La base hereda caminos AMD/Wine y soporte Proton. Los informes de esta integración registran pruebas concretas en Windows NVIDIA y CPU; no equivalen a cobertura AMD/Linux ni a validación en juego del centro local. Revisá las pruebas declaradas para el archivo que vas a usar.

## 15. ¿Cómo verifico un binario o reporto un fallo?

Compará su [SHA-256](releases.md#verificar-una-descarga) con la referencia de la descarga, o compilá desde el commit que querés inspeccionar. Si falla, buscá primero un issue coincidente y adjuntá versión/commit, hardware, caché, variables, reproducción y `zip-logs`. El [procedimiento de reportes](troubleshooting-and-crashes.md#reportes) explica las rutas y los archivos adicionales.
