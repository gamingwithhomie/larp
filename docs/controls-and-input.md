# Controles, teclado, mouse y mandos

[ArgenLARP](../README.md) · [Centro F10](runtime-center.md) · [Variables](environment-variables.md)

## 1. Teclado y mouse

La base incorpora Raw Input, cámara directa, bindings configurables y prompts de teclado. El modo de entrada se controla con `LARP_CONTROLS`:

| Valor | Comportamiento |
| --- | --- |
| `auto` | Prioriza el mando activo; vuelve al mapeo de teclado/mouse tras su inactividad o desconexión |
| `mnk` | Mantiene disponible el mapeo de teclado y mouse |
| `pad` | Desactiva la captura Raw Input para jugar con mando |

Esperá a que termine la compilación inicial. Hacé clic izquierdo dentro de la ventana para capturar el mouse cuando el modo lo permita. **F10** abre el centro y libera la captura; **Alt+Tab** también la libera al salir de la ventana.

La cámara directa `LARP_MOUSE_CAMERA=direct` es el default del camino de teclado/mouse. En builds o contextos sin hooks compatibles, usa el fallback existente. `LARP_MOUSE_CAMERA=stick` restaura la emulación del stick derecho.

### Mapa Classic PC

Estas acciones corresponden al perfil **Classic PC** con el esquema **Default** del mando dentro del juego. Cambiar ese esquema puede cambiar el significado de los botones emulados.

| Acción | Entrada |
| --- | --- |
| Moverse / dirección | W, A, S, D |
| Mirar / apuntar | Movimiento del mouse |
| Disparar / gatillo RT | Botón izquierdo; X como alternativa |
| Apuntar / gatillo LT | Botón derecho; Z como alternativa |
| Correr | Shift |
| Confirmar | Enter |
| Saltar / freno de mano | Espacio |
| Agacharse / volver | Ctrl / Backspace |
| Cuerpo a cuerpo | B |
| Interactuar / entrar o salir del vehículo | F o E |
| Rueda de armas | Mantener Tab |
| Panel de inventario siguiente | Clic central mientras mantenés Tab |
| Cubrirse | Q o clic central |
| Cambiar armas / cruceta lateral | Rueda del mouse |
| Mirar atrás | C |
| Acción especial / ambos sticks | CapsLock |
| Teléfono / cruceta | T / flechas |
| Mapa | M o V |
| Pausa | Esc o P |
| Centro de configuración | F10 |
| HUD de rendimiento | F9 |
| Ventana / borderless | Alt+Enter |

### Perfiles y bindings

En **F10 → Controls**, elegí Classic PC, Modern PC o Custom. Cambiar de preset reemplaza los bindings, conservando las opciones de mouse. Editar una tecla guarda el perfil como Custom. **Edit all key bindings** abre el editor completo dentro del mismo centro; Esc vuelve a Controls.

`controls.ini` es opcional. Podés copiar [controls.example.ini](controls.example.ini) a `Larp\controls.ini` o indicar una ruta con `LARP_CONTROLS_INI`. El log informa cuál se cargó o qué rutas buscó. Si editás el archivo fuera del juego, reiniciá para cargarlo.

Algunos nombres INI describen el botón emulado y no su acción actual: por ejemplo `sprint` envía A, `crouch` envía L3 y `reload` envía B. Si asignás una tecla a varias entradas, se envían todas las coincidencias. No existe una resolución automática de conflictos por contexto para los bindings a pie.

### Vehículos, vuelo y puzzles

Con `keyboard_driving` activo, W/S aceleran y frenan, A/D giran, Espacio usa el freno de mano y Shift/Ctrl inclinan. Classic PC lo activa por defecto; G/Q/H corresponden a bocina, radio y luces. `vehicle_auto_center=0` mantiene la cámara donde la dejaste; `auto` usa el comportamiento temporal tras mover el mouse.

Los bindings `flight_*` del perfil Classic PC incluyen W/S para pitch, A/D para roll, Q/E para yaw, Num+/Num− para aceleración, Espacio/Num0 para disparo y G para tren de aterrizaje; hay alternativos en numpad, con NumLock activo. `flight_mouse=1` hace que el mouse controle pitch/roll en el asiento de piloto. Este mapeo depende del build `1.0.2.1`; la documentación de origen lo marca como **sin validación en juego**.

Para puzzles del stick derecho, mantené R o Mouse5 y mové el mouse. Para el izquierdo, Classic PC usa Mouse4. Los bindings son `right_stick_drag` y `left_stick_drag`; `stick_drag_range` ajusta la distancia necesaria. Al soltar, el stick vuelve al centro.

### Prompts

`LARP_PROMPTS=auto` elige una vez al arrancar: teclas con `mnk` o sin mando, símbolos PlayStation si detecta uno, y Xbox en los demás casos. No cambia automáticamente todos los iconos al conectar otro dispositivo después. Podés fijar `keys`, `xbox` o `playstation` antes del inicio.

## 2. DualSense, DualSense Edge y DualShock 4

La base tiene lectura HID propia por USB/Bluetooth. Cerrá Steam Input y remapeadores como DS4Windows durante el diagnóstico para evitar dispositivos duplicados o captura de entrada.

| Función | Alcance |
| --- | --- |
| Entrada y vibración | Mandos reconocidos por el backend nativo |
| Gatillos adaptativos | DualSense; efectos del título mediante hooks compatibles |
| Barra de luz | Dinámica o fijada con `LARP_DS_LIGHTBAR` |
| Háptica de audio | DualSense por USB, endpoint de cuatro canales; actuadores en canales 3–4, altavoz sin señal en 1–2 |
| Touchpad | Desplazar/pellizcar en el mapa y swipes de cruceta según `LARP_DS_TOUCHPAD` y build |

La lectura PlayStation es automática cuando XInput no lista un mando. `LARP_DUALSENSE=1` permite leer ambos tipos; `0` desactiva los PlayStation. Los hooks de efectos compatibles pueden activarse con un mando conectado después del inicio; la selección inicial de prompts sigue siendo independiente.

F10 → Controls ofrece intensidad de gatillos, barra y háptica donde corresponde. Las variables principales son `LARP_DS_TRIGGERS`, `LARP_DS_TRIGGER_STRENGTH`, `LARP_DS_LIGHTBAR`, `LARP_DS_HAPTICS` y `LARP_HAPTICS_GAIN_DB`. El soporte de gatillos y háptica del DualSense no implica que un DualShock 4 tenga ese hardware.

Si `SDL3.dll` inicia como fuente de mandos, el dispositivo puede ser leído por SDL y no por el lector HID propio. En ese camino, la integración propia de gatillos/barra no recibe los efectos. Revisá `play.log`: `host pads: from SDL ...` identifica SDL; `PlayStation pad connected` / `PlayStation pad active` identifican HID. Para diagnosticar el camino nativo, quitá SDL de la carpeta de prueba o apuntá `LARP_SDL_PATH` a una carpeta vacía.

<a id="3-other-controllers-via-sdl3-switch-pro-8bitdo-generic-bluetoothusb-pads"></a>

## 3. Otros mandos mediante SDL3

XInput reconoce mandos Xbox y compatibles. Para Switch Pro, 8BitDo en modos no XInput y otros dispositivos, existe el backend SDL3 opcional.

1. Obtené `SDL3.dll` de la [distribución oficial SDL](https://github.com/libsdl-org/SDL/releases), Windows x64, versión 3.4.x o posterior compatible.
2. Colocala junto a `larp.exe`, o fijá `LARP_SDL_PATH` a su carpeta.
3. Reiniciá y comprobá el backend y el dispositivo en el log.

SDL usa la posición de los botones: el botón inferior corresponde a A de Xbox, aunque un mando Nintendo lo rotule B. Para mapear por letra, usá un mapping SDL del GUID exacto del dispositivo e intercambiá A/B y X/Y mediante `SDL_GAMECONTROLLERCONFIG`. El GUID difiere entre modelos y conexiones; no copies el de otro mando.

Los launchers base suelen limpiar sólo `LARP_*`; verificá que preserven la variable de SDL. Si personalizás `launch.ps1`, revisalo tras actualizar el paquete.

## 4. Compartir configuración

En el centro nuevo, **Interface** conserva Export settings / Import settings. El formato heredado es `[larp-settings]` versión 1, con secciones `[settings]`, `[menu]` y `[controls]`. La exportación se guarda junto a `settings.ini`; la importación usa un selector de archivos.

Ese formato excluye rutas, DLL, dispositivos y presupuestos de memoria ligados al equipo. La importación puede ignorar claves desconocidas o inválidas y omitir opciones fijadas por el entorno; revisá su resumen. Los perfiles gráficos nuevos usan otro formato con validación completa: ver [perfiles F10](runtime-center.md#presets-y-perfiles).

## 5. Módulos externos y diagnóstico de entrada

La base conserva un cargador opcional de DLL/ASI del usuario. No se distribuyen esos módulos en este repositorio. Para aislar un fallo de entrada o arranque, iniciá una prueba con `LARP_NO_MODS=1` y revisá qué DLL cargó el log. `LARP_TRAINER=1` habilita el intercambio de retención de controles previsto por la base; no convierte el centro F10 en una API de entidades o comandos del juego.

F7 conserva primera persona en builds normales compatibles; con `diagnostics` también se intercepta para captura. F8 puede participar en controles de cámara o registro de pases según la build. Indicá el tipo de binario si reportás un conflicto de atajos.
