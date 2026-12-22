# Pendiente para la próxima versión (después de 2.0.31)

Peticiones guardadas sin implementar. Se hacen todas juntas cuando se pida sacar nueva versión.

(Nada pendiente.)

**Por activar:** el inicio de sesión con Google de las cuentas de Gmail (2.0.31) está programado, pero no funciona hasta ejecutar una vez `registrar-google.ps1`, que crea el cliente OAuth en Google Cloud. Mientras tanto, Gmail entra con contraseña de aplicación.

**Descartado por ahora** (2026-12-17): versión para iPhone. Se habló de dos caminos:
- TestFlight, que necesita una cuenta de desarrollador de Apple (99 €/año);
- AltStore con un Apple ID gratuito: la firma caduca a los 7 días, se renueva con AltServer en la misma wifi, admite como máximo 3 apps y no se actualiza sola.

Retomarlo solo si se pide.

**Descartado por ahora** (2026-12-17): que Android se actualice sola.
- Hoy avisa al abrir la app, se descarga el APK con el navegador y el usuario pulsa Instalar.
- Mejora estudiada: la app descarga ella misma el APK y abre el instalador con `PackageInstaller` (permiso `REQUEST_INSTALL_PACKAGES`). Desde Android 12, con `USER_ACTION_NOT_REQUIRED`, podría actualizarse sin preguntar si la app es la que instaló la versión anterior; está sin probar en Samsung.
- Alternativa: Google Play, con una prueba privada y una cuenta de desarrollador de 25 $.

## Al sacar cada versión (forma de trabajar, 2026-12-17)

> «quiero que la lista de deseos ahora se guarde en github tambien, y que cuando saquemos version, la verifiques y me digas qué cosas incluimos y cuales descartamos»

- La aplicación sigue guardando los deseos solo en `\\globex.local\dfs\GLOBEX\TECNICO DPTO\deseosmailc`. No lleva ningún permiso de GitHub dentro porque el repositorio es público.
- Al sacar versión, Claude lee los deseos nuevos y propone cuáles se **incluyen** y cuáles se **descartan** (con el motivo). Espera el visto bueno y luego los sube como Issues a GitHub:
  - etiqueta `deseo` + `incluido`/`descartado`;
  - sin usuario ni equipo, y quitando datos de clientes del texto.
- Los descartados se cierran con el motivo. Los incluidos se cierran al publicar la versión. Los `.txt` tratados pasan a `deseosmailc\procesados`.
