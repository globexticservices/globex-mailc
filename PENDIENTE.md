# Pendiente para la próxima versión (después de 2.0.25)

Peticiones guardadas sin implementar. Se hacen todas juntas cuando se pida sacar nueva versión.

## 1. SPF, DKIM y DMARC en «Ver cabecera» (2026-12-17)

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
