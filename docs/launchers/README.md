# Plantillas de launcher para Windows

[ArgenLARP](../../README.md) · [Instalación](../setup-and-quickstart.md) · [Controles](../controls-and-input.md)

Las plantillas `.bat` de esta carpeta se copian a la raíz de un runtime completo `Larp\`, junto a `bin\`, `cache\`, `data\` y la configuración del usuario. No reemplazan las DLL ni compilan el proyecto.

Son scripts heredados: sus títulos de consola todavía pueden decir **LarpCity**. El nombre de la ventana no identifica la procedencia del ejecutable que ejecutan. Esta actualización cambia su documentación, no los scripts.

## Preparación

1. Copiá las plantillas que necesites a una carpeta runtime de prueba.
2. Ejecutá [1-Select-Game-Folder.bat](1-Select-Game-Folder.bat) y elegí la carpeta del juego.
3. Si usás NVIDIA, [2-Fix-NVIDIA-ShaderHeap-RunAsAdmin.bat](2-Fix-NVIDIA-ShaderHeap-RunAsAdmin.bat) configura el heap desde una consola de administrador. Para jugar, usá una consola normal.
4. Elegí el launcher de perfil y dispositivo correspondiente.

`game-dir.txt` contiene la ruta en la primera línea. Si lo creás a mano, guardalo como UTF-8 sin BOM. Los scripts generan logs con timestamp en `logs\`; revisá sus variables antes de usarlos con otra instalación.

| Plantilla | Entrada y prompts |
| --- | --- |
| [3-Play-SeriesS-KBM.bat](3-Play-SeriesS-KBM.bat) / [3-Play-SeriesX-KBM.bat](3-Play-SeriesX-KBM.bat) | `mnk`, prompts `keys`, cámara directa, conducción por teclado |
| [4-Play-SeriesS-Gamepad-Xbox.bat](4-Play-SeriesS-Gamepad-Xbox.bat) / [4-Play-SeriesX-Gamepad-Xbox.bat](4-Play-SeriesX-Gamepad-Xbox.bat) | `pad`, prompts `xbox` |
| [5-Play-SeriesS-Gamepad-PS.bat](5-Play-SeriesS-Gamepad-PS.bat) / [5-Play-SeriesX-Gamepad-PS.bat](5-Play-SeriesX-Gamepad-PS.bat) | `pad`, prompts `playstation`, hooks de gatillos para hardware compatible |

Los efectos PlayStation dependen del backend HID/SDL, el mando y el build. Elegir la plantilla PS no agrega gatillos a un mando que no los tiene.

## Personalizaciones

Agregá las variables antes de invocar el ejecutable y comprobá en el log que llegaron al proceso. Para rutas, usá `%LARP_ROOT%` en las plantillas o la variable del script correspondiente.

Para un unlocker externo, por ejemplo:

```bat
set "LARP_MFG_UNLOCKER=1"
set "LARP_MFG_UNLOCKER_DLL=%LARP_ROOT%\bin\mfg-unlocker\MFGUnlocker.dll"
```

También hacen falta el backend y las dependencias de [MFG/Streamline](../setup-and-quickstart.md#mfg). El unlocker nativo compatible de RTX 40/50 no requiere esa DLL externa.

La plantilla [2b-Optional-Defender-Exclusion-RunAsAdmin.bat](2b-Optional-Defender-Exclusion-RunAsAdmin.bat) es opcional y modifica una exclusión del sistema. No es un requisito ni una solución universal a fallos; su efecto debe medirse en el sistema concreto.
