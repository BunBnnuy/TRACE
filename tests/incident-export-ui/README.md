# Pruebas UI · exportación de incidentes TRACE

Pruebas reproducibles sin escritorio del componente `src/features/incident-export/`.
Usan fixtures sintéticos (sesiones v0.2/v0.3, PNG generados en canvas y callbacks
en memoria), Vite y Chrome/Edge en modo headless con salida DOM. No abren
ventanas visibles, no usan datos reales y limpian su directorio temporal.

## Comandos (desde la raíz del repositorio)

```powershell
.\node_modules\.bin\tsc.cmd --noEmit --pretty false
.\node_modules\.bin\tsc.cmd -p tests\incident-export-ui\tsconfig.json --noEmit --pretty false
node tests\incident-export-ui\run-incident-export-ui-tests.mjs
```

Si Chrome/Edge no está en una ruta estándar, definir `CHROME_PATH` con la ruta
del ejecutable. La prueba headless devuelve código distinto de 0 si alguna
comprobación falla.

## Cobertura

- Estado inicial sin capturas ni entradas de logs seleccionadas, resumen de
  documentos fijos, nombres de salida, revisión incluida, ausencia de promesas
  de JUMP, logs condicionales (`filtered-logs.json` y `LOG_REFERENCES.md`) y
  advertencia sobre metadatos y texto.
- Miniaturas por callback seguro solo con IDs del catálogo: carga, ausente,
  error, URL vacía, reintento y ausencia de loader sin imágenes inventadas.
- Selección explícita en orden de catálogo, destino nativo opaco, petición de
  exportación tipada, éxito, paquete sin PNG y limpieza de estado al cambiar
  la selección.
- Bloqueo de exportación con notas/cambios de revisión pendientes y con
  revisión de otra sesión.
- Errores de destino y de exportación con códigos estáticos, reintento,
  resultado inválido rechazado y ausencia de fuga de mensajes crudos/rutas.
- Invalidación al cambiar de sesión (incluido mismo ID con contenido nuevo) y
  descarte de respuestas asíncronas obsoletas de destino/exportación.
- Validadores de contrato (`crate trace-incident` y revisión real), límites,
  códigos de error y comprobación de CSS acotado al prefijo
  `.trace-incident-export`.
- Sesión inválida: error fatal accesible sin invocar callbacks ni miniaturas.
- Logs guardados opcionales: selección parcial por ID en orden guardado,
  exportación sin logs, selección total/limpieza, reemplazo de logs que
  invalida selección obsoleta y bloquea la exportación, alertas por logs de
  otra sesión o mal formados, errores de backend tipados y rechazo de
  resultados cuyo `selected_log_entries` no coincide con la selección.
- Privacidad por PNG seleccionado: apertura de `PrivacyRegionsEditor` solo
  para capturas seleccionadas, marcado y confirmación de regiones, bloqueo con
  regiones pendientes o error de carga, envío de `privacy_regions` por ID,
  rechazo de resultados que devuelven el SHA-256 original, error estático
  `privacy_redaction_failed` sin fallback, invalidación al editar o
  deseleccionar y reintento de carga.
