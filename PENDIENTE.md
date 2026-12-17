# Pendiente para la próxima versión (después de 2.0.23)

Peticiones guardadas sin implementar. Se hacen todas juntas cuando se pida sacar nueva versión.

## 1. Versión para Android (2026-12-17)

> «Ok, quiero la version para android, puedes hacerla tambien en rust y el resto?»

Se hace con lo mismo que el resto: Tauri 2 (que compila para Android), el mismo núcleo en Rust y la misma interfaz `ui/`. Sale un `.apk` firmado en cada versión de GitHub. Lo que hay que adaptar:
- **Compilación**: un trabajo «Android» en `build.yml` en ubuntu (que ya trae el SDK y el NDK de Android). Necesita un almacén de claves de firma del APK, guardado fuera del repo (`~\.tauri\`) y como secreto de GitHub; si se pierde, los móviles no pueden actualizar sin desinstalar.
- **Ventanas**: Android no permite varias ventanas, así que redactar, leer un correo y los ajustes se abren como pantallas dentro de la principal, con un diseño para pantalla pequeña y táctil.
- **Contraseñas**: `keyring` no funciona en Android; la clave de cifrado va al almacén privado de la app (o al Android Keystore).
- **Autoactualización**: el actualizador de Tauri solo funciona en escritorio. En Android se mira `latest.json`/la última versión de GitHub, se descarga el `.apk` y Android pide al usuario confirmar la instalación (permiso «instalar apps desconocidas»).
- **Fuera en Android**: icono de bandeja, instancia única, posición de ventana, corrector de Windows (`spell.rs`), carpeta Z: (la lista de deseos no llega a la red local desde el móvil) y probablemente el juego.
- **Confirmado**: el Exchange se alcanza desde fuera de la oficina.

> «Si, el exchange se alcanza desde fuera, quiero para dos formatos de pantalla, la de android standard, y la version para mi galaxy zfold 8, el normal, no el ultra, doble pantalla y que se adapte a las dos resoluciones»

- **Un solo APK** que elige el diseño según el ancho disponible, no según el modelo:
  - **Móvil normal y pantalla exterior del Fold** (estrecha, menos de 600 dp): una sola columna. Carpetas en un panel lateral que se desliza, lista de correos, y el correo abierto o el de redactar a pantalla completa con botón atrás.
  - **Pantalla interior del Fold abierto** (casi cuadrada, como una tableta pequeña): dos paneles, la lista a la izquierda y el correo a la derecha, con las carpetas plegables. En horizontal y con espacio suficiente, tres columnas como en el ordenador.
- **Cambio en vivo al plegar o desplegar**, sin reiniciar la app ni perder lo que se está escribiendo. Se declara `configChanges` (screenSize, smallestScreenSize, screenLayout, orientation) en el manifiesto para que Android no recree la actividad, y la interfaz se recoloca con media queries y `resize`. El correo abierto sigue abierto: en la pantalla grande pasa al panel derecho y en la pequeña se ve a pantalla completa.
- Respetar la bisagra y los recortes de cámara: márgenes seguros (`env(safe-area-inset-*)`) y nada importante en el centro de la pantalla interior.
- Probar en el emulador de Android con perfil de plegable (estrecho, desplegado y el cambio entre ambos) además de un móvil estándar. Las resoluciones exactas del Z Fold 8 no se fijan a mano: el diseño va por puntos de corte de ancho.

## Para la versión siguiente a la 2.0.24 (pedido el 2026-12-17, mientras se hacía la 2.0.24)

> «para la siguiente version, en el ver cabeceras, quiero un check si cumple spf, dkim, y dmarc»

- En «Ver cabecera y puntuación de spam», un resumen arriba con tres marcas: SPF, DKIM y DMARC, cada una con ✓ correcto, ✗ falla o «sin dato».
- Se lee de las cabeceras que pone el servidor receptor (`Authentication-Results`, `ARC-Authentication-Results`, `Received-SPF`), con el dominio y el motivo de cada resultado.
- Sin consultas a internet: es lo que ya comprobó el Exchange al recibirlo.
- Ya existe una versión básica (`headerSummary` en `ui/common.js`): tres etiquetas SPF/DKIM/DMARC con el valor en bruto, y solo si hay `Authentication-Results`. Hay que mejorarla: marca clara de cumple o no cumple, leer también ARC y `Received-SPF`, mostrar el dominio y el motivo, y que se vea también cuando no hay datos.

## Al sacar cada versión (forma de trabajar, 2026-12-17)

> «quiero que la lista de deseos ahora se guarde en github tambien, y que cuando saquemos version, la verifiques y me digas qué cosas incluimos y cuales descartamos»

- La aplicación sigue guardando los deseos solo en `\\globex.local\dfs\GLOBEX\TECNICO DPTO\deseosmailc`. No lleva ningún permiso de GitHub dentro porque el repositorio es público.
- Al sacar versión, Claude lee los deseos nuevos y propone cuáles se **incluyen** y cuáles se **descartan** (con el motivo). Espera el visto bueno y luego los sube como Issues a GitHub:
  - etiqueta `deseo` + `incluido`/`descartado`;
  - sin usuario ni equipo, y quitando datos de clientes del texto.
- Los descartados se cierran con el motivo. Los incluidos se cierran al publicar la versión. Los `.txt` tratados pasan a `deseosmailc\procesados`.
