# Cambios de ArgenLARP y procedencia

[ArgenLARP](../README.md) · [Índice técnico](README.md)

Revisión documental: **8 de diciembre de 2026**. Se contrastaron el archivo local `Amerilarp-integration-optimization` y las fuentes e informes disponibles en `larp-workspaces`. No se asigna al archivo un SHA obtenido de un repositorio padre ajeno.

## Fuentes y etapas

| Fuente | Papel en esta documentación |
| --- | --- |
| `Amerilarp-integration-optimization/Amerilarp-integration-optimization` | Snapshot anterior: README heredado, caché de root descriptions, VRAM, scratch y profiling; su auditoría describe decisiones previas a la interfaz |
| `agent1-profile-publication` | Fuentes e informe del profiler de recursos/pipelines |
| `agent1-shader-pipeline` | Investigación y versión anterior del cambio de devolución de shaders |
| `agent2-vram-publication` | En la revisión documental sólo conserva `target/`; no se usa como fuente de código recuperable |
| `argenlarp-interface-20261208` | Checkout con base `73bf4ab` y desarrollo local del centro F10 en `feat/argenlarp-runtime-center`; destino de esta documentación |

Los snapshots no son idénticos: el archivo Amerilarp conserva el camino anterior de caché de shaders. El checkout actual incorpora los commits de integración posteriores y las fuentes de interfaz locales. Se usa la implementación actual para describir el comportamiento y los informes originales para atribuir sus mediciones. El manual del centro se publica como documentación de desarrollo; sus fuentes locales requieren su propio cambio de código para estar disponibles en la rama de integración.

El remoto de este checkout es [bashhie/Argenlarp](https://github.com/bashhie/Argenlarp). Los nombres `bashhie/larp` y `bashhie/Amerilarp` pertenecen al historial de publicación. Los informes conservan esos nombres y sus commits como evidencia histórica.

## Aportes integrados en la base

| Área | Commit o procedencia | Comportamiento |
| --- | --- | --- |
| Scratch DirectStorage | Merge `60aa664`, trabajo `83eca89`, port de eyyun/PR upstream #1544 | Dos buffers temporales por worker, hasta 4 MiB por slot y 64 MiB globales de capacidad ociosa retenida |
| Reservas VRAM | Merge `1b0d02b`, trabajo `d58d51c` | Comprobación de presupuesto y reserva bajo el mismo bloqueo; evita que peticiones concurrentes gasten el mismo margen |
| Profiling | Merge `2771d1b`, trabajo `4ceab84` | CSV opcional de recursos, colas, traducciones y llamadas al driver, más `tools/measure/resources.py` |
| Root signatures | Merge `1f6f6c5`, trabajo `5e3cf86` | Comparte la descripción antes de serializar, preservando identidad por dispositivo y bytes |
| Fixtures Agility | `a5c304c` | Selección del runtime de aplicación en fixtures de shaders de Windows 10, sin rebajar requisitos |
| Retorno del shader traducido | `44ded1a`, integrado por `73bf4ab` | Conserva el `HostShader` obtenido en un miss y lo devuelve incluso si falla su publicación en disco |

Ver [inventario original](agent-publication-inventory.md) para archivos y relaciones entre PR. Las mejoras de asignación, upscaling, audio, controles o caché que ya tenía LarpCity siguen atribuidas a sus autores originales.

<a id="vram"></a>

### Reservas de VRAM

`crates/larp-gpu/src/cardmem.rs` mantiene una instantánea protegida que comprueba y reserva el saldo en una operación serializada. Sus tests cubren admisión concurrente, overflow y ausencia de cifras del sistema. La reserva aplica a esa política de snapshots, no a todas las asignaciones del proceso. No se documenta una reducción medida de VRAM ni un aumento de FPS por este cambio.

## Centro F10 de la rama de interfaz

Las fuentes locales agregan navegación por dominios, pendientes gráficos, perfiles validados, confirmación de ventana, inspección de proveedores existentes y retención acotada de eventos. El [manual de uso](runtime-center.md) describe las funciones implementadas. La [auditoría](argenlarp-interface-audit.md) conserva el estado de la base anterior a esa implementación, no es un informe de aprobación del resultado.

El desarrollo local no demuestra que el cambio esté publicado ni aprobado en juego. No se anuncia cobertura de resolución, rendimiento de interfaz o hardware adicional sin un informe de la build concreta.

## Qué demuestran las mediciones disponibles

Los valores siguientes provienen de los informes existentes; **no se volvieron a medir durante esta reescritura documental**.

| Experimento | Resultado registrado | Límite de interpretación |
| --- | --- | --- |
| Retorno de caché, payload sintético de 300 KiB en miss | Mediana 2.061,6 → 1.784,1 µs, -13,46 % | Incluye codificación/publicación; no mide traducción ni compilación del driver |
| Retorno de caché, payload de 2 MiB en miss | Mediana 5.753,0 → 4.178,4 µs, -27,37 % | Payload sintético; no es tiempo de arranque del juego |
| Caché de root descriptions, 2.000 repeticiones en debug | 4.064 → 1.493 µs | Medición del camino de CPU; no demuestra efecto en FPS |
| Replay de archivo + zlib, ocho workers | Lote 214,167 → 143,931 ms, -32,8 % | Caché del SO caliente; sin BCPack, GPU ni escena de juego |
| Memoria del replay DirectStorage | Aumento aproximado de 32,6 MiB en la mediana de picos muestreados de commit privado | Costo de retención, con pocas muestras; no es ahorro de RAM |

La mejora de caché no fue uniforme: el p99 y throughput del caso frío de 4 KiB empeoraron en el agregado, y hubo resultados mixtos en caliente. No se extrapolan los porcentajes a FPS. Ver [todos los resultados y outliers](shader-pipeline-performance.md) y [el costo del scratch](dstorage-scratch-validation.md).

Los informes registran suites automatizadas y una prueba de compute sintética con D3D12 Debug Layer en Windows 10, Ryzen 7 5700G, RTX 5060 Ti y driver 621.47. Esos resultados pertenecen a las revisiones señaladas en cada informe. No se convierten en una certificación del árbol local posterior ni de hardware AMD/Linux.

## Identidad, compatibilidad y caché

El nombre del ejecutable y el esquema `LARP_*` se conservan. `crates/larp-gpu/src/host.rs` todavía usa la identidad visible de LarpCity; el centro nuevo se identifica como ARGENLARP y muestra la versión Cargo, con commit desconocido cuando no está embebido. Registrá el SHA y las diferencias locales al compilar.

La devolución de traducciones y los fixtures registrados en la huella implican **Cache: FULL** al pasar desde una base anterior a esos cambios. Los otros aportes enumerados se documentaron como NONE. Los ámbitos nativos Windows por adaptador/driver/PIX del PR upstream #376 permanecen como invariante.

La edición de documentación no cambia esa huella. No exige eliminar cachés, mover partidas ni modificar el runtime instalado.
