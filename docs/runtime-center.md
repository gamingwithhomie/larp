# Centro F10 de ArgenLARP

[ArgenLARP](../README.md) · [Controles](controls-and-input.md) · [Diagnóstico](troubleshooting-and-crashes.md)

Este manual describe el centro implementado localmente sobre `73bf4ab` en `feat/argenlarp-runtime-center`. El archivo Amerilarp de referencia conserva el menú anterior. Si tu ejecutable no muestra estas páginas, verificá su procedencia: no basta con usar el mismo nombre `larp.exe`.

## Abrir y navegar

**F10** abre el centro en **Graphics** y libera la captura del mouse. En mando, usá **View + Menu** o **LB + RB + View**; los nombres equivalentes dependen del dispositivo. Toda la navegación comparte el mismo panel y ciclo de captura.

| Acción | Teclado | Mando, equivalentes Xbox |
| --- | --- | --- |
| Abrir/cerrar | F10 | View + Menu o LB + RB + View |
| Dominio anterior/siguiente | Inicio / Fin (`Home` / `End`) | LT / RT |
| Pestaña anterior/siguiente | Q/E, RePág/AvPág; Tab avanza | LB / RB |
| Seleccionar fila | Flechas arriba/abajo | Cruceta o stick izquierdo |
| Cambiar valor | Flechas izquierda/derecha | Cruceta o stick izquierdo |
| Confirmar acción | Enter | A |
| Volver | Esc | B |
| Restablecer fila | Espacio | X |
| Restablecer pestaña | F | Y |
| Filtrar | Tecla `/` del mapa virtual de Windows (`VK_OEM_2`) | Sin entrada de texto equivalente |

La distribución física de `/` puede variar según el teclado. El filtro admite letras, números, espacios y guion, hasta 48 caracteres; Enter termina la edición y Esc limpia la búsqueda. Filtra el dominio seleccionado. En tablas de shaders/pipelines, filtra sólo la muestra retenida.

La interfaz actual se opera con teclado o mando: **no implementa selección de filas con el puntero**. F9 sigue siendo el atajo separado para alternar el HUD compacto de rendimiento, no para cambiar gráficos. F1/F3 no abren nuevos paneles propios de esta base.

## Páginas

| Dominio | Contenido |
| --- | --- |
| **Home** | Accesos a Graphics, Developer y Controls, más un resumen del motor |
| **Graphics** | Salida, upscaling, cuadros, memoria y perfiles |
| **Developer** | Overview, Performance, Shaders, Pipelines, Resources, Streaming y Events |
| **Controls** | Opciones de entrada y acceso a `Edit all key bindings` |
| **Interface** | HUD, aspecto, idioma, exportación/importación heredada y reinicio |
| **Experimental** | Campos del título sin efecto visual validado |

Los nombres nuevos del centro y parte de la ayuda están en inglés en esta implementación. `--lang es` o `LARP_LANGUAGE=es` seleccionan la localización disponible de los textos heredados; no implican que todos los textos nuevos estén traducidos.

## Aplicar o cancelar gráficos

1. Editá los valores. Las opciones de gráficos compatibles quedan pendientes.
2. Revisá las diferencias y las indicaciones de aplicación inmediata, reset del título o próximo inicio.
3. Elegí **Apply pending graphics** para validar y guardar los valores en una transacción de `settings.ini`. Las solicitudes al motor se publican después de guardar correctamente.
4. Elegí **Cancel pending graphics** para descartar lo que todavía no aplicaste.

Si falla el guardado, el centro informa el error y no publica esos cambios al motor. Cancelar no revierte una configuración ya aplicada. Al cerrar con cambios pendientes, puede pedir confirmar que los descartás.

**La transacción corresponde a los campos gráficos del título y la capa.** Las opciones de inicio del launcher, controles y aspecto conservan sus propias reglas de guardado. El modo de ventana usa una confirmación separada. Una opción fijada por variable de entorno o argumento puede quedar bloqueada; modificá el origen del override y reiniciá cuando corresponda.

| Ajuste | Aplicación |
| --- | --- |
| Resolución de salida | Próximo inicio; no hay cambio de resolución runtime seguro expuesto |
| Upscaler y escala interna | Reset mediante hooks del título cuando están disponibles; de lo contrario, próximo inicio |
| Exposición, nitidez, mip detail, Reflex, generación | Solicitud runtime al proveedor correspondiente; verificá su estado real |
| `sync_interval`, TAA, motion blur | Según el reset del título; `sync_interval` no certifica VSync del swapchain |
| Presupuestos, CVV, backend FG y unlocker | Opciones de arranque según la etiqueta de cada fila |
| HUD, idioma y controles | Conservan sus políticas específicas; algunos cambios dependen de hooks o del próximo inicio |

## Presets y perfiles

Los presets son pares concretos de ajustes, preparados como cambios pendientes:

| Preset | `upscaler_mode` | `texture_detail` |
| --- | --- | --- |
| Quality | `quality` | `full` |
| Balanced | `balanced` | `1 level down` |
| Performance | `ultra performance` | `2 levels down` |

No cambian toda la calidad del juego ni certifican una ganancia de FPS. El upscaler debe estar disponible para que su escala tenga efecto. **Stage graphics defaults** prepara los defaults de los campos compatibles, también pendientes de Apply.

Hay seis slots: Quality, Balanced, Performance y Custom 1–3. Los slots y los presets son acciones distintas; guardar un slot conserva los valores gráficos seleccionados, no sólo el par del preset. **Save named profile** requiere una segunda pulsación para confirmar el reemplazo. **Load named profile** valida el archivo y carga pendientes; después hay que aplicar.

```text
<data_dir>\7952987A\argenlarp\profiles\
├── quality.ini
├── balanced.ini
├── performance.ini
├── custom-1.ini
├── custom-2.ini
└── custom-3.ini
```

El formato UTF-8 usa `[argenlarp-graphics]`, `version = 1` y `[settings]`, con un máximo de 64 KiB. Rechaza campos no admitidos, duplicados y valores inválidos. Los perfiles contienen las opciones gráficas permitidas, no partidas, rutas de caché ni DLL. Las variables que fijan un valor pueden impedir cargar un perfil incompatible con ellas.

La exportación/importación general de **Interface** conserva el formato anterior `[larp-settings]` versión 1. Incluye secciones de menú y controles y tiene sus propias reglas de importación. No es el mismo formato que un perfil gráfico.

## Ventana y borderless

Cambiar el modo de ventana inicia una prueba de **15 segundos después de que el cambio sea reconocido**. Confirmá para conservarlo; Esc/F10 o el vencimiento solicitan restaurar el modo anterior. El temporizador corre en un worker independiente del sondeo del menú. Si el modo anterior no puede restaurarse, se intenta ventana normal y se informa el resultado.

Esto cubre **windowed/borderless**. No agrega fullscreen exclusivo, elección de monitor/GPU, frecuencia ni cambio de HDR en caliente. `Alt+Enter` sigue siendo un atajo heredado; no lo confundas con una garantía de reversión del flujo F10.

## Developer y sus límites

El centro consulta proveedores ya inicializados y muestra una copia de sus datos. No inicia una GPU ni compila shaders o PSO para completar una tabla. Las muestras se solicitan aproximadamente cada segundo mientras el menú está abierto; un proveedor ocupado puede mostrar `Busy`, `Unknown`, `Unavailable` o `Collecting`.

| Página | Cómo interpretar los datos |
| --- | --- |
| Overview | Adaptador, driver, capacidades y estado runtime de los proveedores; una capacidad no demuestra que un efecto esté activo |
| Performance | Intervalos de llegada de cuadros del título, working set, commit privado y memoria DXGI |
| Shaders | Contadores y muestra de hasta 128 shaders retenidos; no recorre la caché completa ni mide cada shader |
| Pipelines | Muestra de hasta 128 entradas y estados; no obliga a terminar compilaciones |
| Resources | Contabilidad por pools; no es un inventario de residencia de recursos individuales |
| Streaming | Solicitudes DirectStorage y reserva de staging; no equivale a throughput ni a toda la memoria del subsistema |
| Events | Últimos 256 eventos info/warn/error, con texto acotado; no es una consola para ejecutar comandos |

`Slowest 1% mean` es la **media del 1 % más lento**, no P99. Los FPS del título, los cuadros generados y la frecuencia de presentación son medidas distintas. El proveedor no informa tiempo aislado de CPU/GPU por frame. Los contadores se leen por separado y no representan una transacción atómica.

**Export diagnostic snapshot** guarda el informe muestreado en:

```text
<data_dir>\7952987A\argenlarp\diagnostics\snapshot-<timestamp>.txt
```

El texto puede contener rutas y mensajes personales; revisalo antes de compartir. Este archivo complementa `zip-logs`. No se incluye automáticamente en ese ZIP.

## Funciones experimentales

Las filas de Experimental conservan campos existentes cuya influencia visual o de rendimiento no está validada. Algunas definiciones indican que no se encontró un consumidor. No son presets de ray tracing certificados. Cambiá una opción por vez y registrá una comparación si investigás su efecto.

No hay una API de entidades validada para ofrecer spawn, eliminación de objetos, clima, hora o cámara libre. Tampoco se inyecta un nuevo menú en la pausa del juego. La [auditoría técnica](argenlarp-interface-audit.md) documenta esas limitaciones.
