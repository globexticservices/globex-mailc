# Pendiente para la próxima versión (después de 2.0.26)

Peticiones guardadas sin implementar. Se hacen todas juntas cuando se pida sacar nueva versión.

(Nada pendiente.)

## Al sacar cada versión (forma de trabajar, 2026-12-17)

> «quiero que la lista de deseos ahora se guarde en github tambien, y que cuando saquemos version, la verifiques y me digas qué cosas incluimos y cuales descartamos»

- La aplicación sigue guardando los deseos solo en `\\globex.local\dfs\GLOBEX\TECNICO DPTO\deseosmailc`. No lleva ningún permiso de GitHub dentro porque el repositorio es público.
- Al sacar versión, Claude lee los deseos nuevos y propone cuáles se **incluyen** y cuáles se **descartan** (con el motivo). Espera el visto bueno y luego los sube como Issues a GitHub:
  - etiqueta `deseo` + `incluido`/`descartado`;
  - sin usuario ni equipo, y quitando datos de clientes del texto.
- Los descartados se cierran con el motivo. Los incluidos se cierran al publicar la versión. Los `.txt` tratados pasan a `deseosmailc\procesados`.
