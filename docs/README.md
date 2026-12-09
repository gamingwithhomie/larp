# Documentación de ArgenLARP

[Presentación del proyecto](../README.md)

## Para instalar y jugar

| Documento | Para qué sirve |
| --- | --- |
| [Instalación y partidas](setup-and-quickstart.md) | Preparar el runtime y migrar datos |
| [Publicaciones y caché](releases.md) | Elegir paquete y actualizar |
| [Centro F10](runtime-center.md) | Configurar gráficos, perfiles y diagnóstico |
| [Controles](controls-and-input.md) | Teclado, mouse y mandos |
| [Launchers de Windows](launchers/README.md) | Plantillas para teclado, Xbox y PlayStation |
| [Problemas y reportes](troubleshooting-and-crashes.md) | Interpretar errores y reunir evidencia |
| [Preguntas frecuentes](faq.md) | Resolución, memoria y compatibilidad |
| [CLI y variables](environment-variables.md) | Comandos y configuración avanzada |
| [Compilar](building.md) | Crear y ejecutar un build propio |

## Procedencia y mantenimiento

| Documento | Alcance |
| --- | --- |
| [Cambios de ArgenLARP](argenlarp-changes.md) | Relación entre el archivo Amerilarp, la integración y el centro F10 |
| [Créditos](credits.md) | Bases y colaboradores de la comunidad |
| [Contribuir](../CONTRIBUTING.md) | Reglas de cambios y verificación |
| [Mantenimiento del fork](fork-maintenance.md) | Ramas y sincronización con upstream |
| [Backlogs upstream](backlog-maintenance.md) | Reglas de coordinación de LarpCity |

## Informes técnicos

Estos informes conservan el idioma, las revisiones y los resultados de su investigación original. Sus pruebas describen el código y el entorno identificados en cada documento; no certifican automáticamente las modificaciones posteriores ni una partida en juego.

| Informe | Evidencia |
| --- | --- |
| [Shaders y pipelines](shader-pipeline-performance.md) | Caché en miss, publicación fallida, DXIL y pruebas sintéticas |
| [Root signatures](root-signature-validation.md) | Agility, concurrencia y caché de descripciones |
| [Scratch de DirectStorage](dstorage-scratch-validation.md) | Límites de retención, replays y costo de memoria |
| [Submit de DirectStorage](dstorage-submit-benchmark.md) | Benchmark acotado del scheduler |
| [Profiling de recursos](resource-profiling.md) | CSV, contadores y límites de interpretación |
| [Inventario de publicación](agent-publication-inventory.md) | Cambios recuperados, commits y PR de procedencia |
| [Auditoría de interfaz](argenlarp-interface-audit.md) | Arquitectura y decisiones previas al centro F10 |
