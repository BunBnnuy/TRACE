# Pruebas UI · catálogo de proyectos

Pruebas reproducibles sin escritorio de la pantalla `Proyectos` (`src/features/catalog/`),
su puente Tauri (`src/lib/catalog.ts`) y su integración con revisión en `src/App.tsx`.

## Comandos (desde la raíz del repositorio)

```powershell
.\node_modules\.bin\tsc.cmd --noEmit --pretty false
.\node_modules\.bin\tsc.cmd -p tests\catalog-ui\tsconfig.json --noEmit --pretty false
node tests\catalog-ui\run-catalog-ui-tests.mjs
```

La prueba usa fixtures sintéticos, un backend simulado en memoria, un mock de
`@tauri-apps/api/core`, Vite y Chrome/Edge en modo headless con salida DOM. No abre
ventanas visibles, no usa SQLite real, no lee rutas privadas, no ejecuta el escritorio
y elimina su directorio temporal al terminar. Si el navegador no está en una ruta
estándar, definir `CHROME_PATH`.

## Cobertura

- Entrada `Proyectos` en navegación lateral y migas; carga inicial solo con lectura de
  catálogo, sin comprobaciones de integridad, selectores ni aperturas automáticas.
- Búsqueda de proyectos por texto y estado, paginación, estados vacíos, filtros de
  referencias por integridad/texto y estados `verified`, `missing` y `modified` con su
  `state_reason` estático.
- Alta y edición de nombre, descripción, entorno y versión; archivo, restauración y
  bloqueo de edición/registro en proyectos archivados; error `project_archived` con
  acción de restaurar.
- Registro explícito por selector nativo simulado para sesiones v0.2/v0.3 y paquetes
  exportados; cancelación, deduplicación, `path_already_linked` y argumentos limitados
  a `projectId` (sin rutas).
- Comprobación manual por referencia, por proyecto y global; nunca se ejecuta al listar.
- Desvinculación con aviso explícito de que solo se quita la referencia del catálogo y
  de que los originales no se borran ni modifican; cancelación y confirmación.
- Apertura de sesiones verificadas en revisión con `referenceId` como único argumento,
  guardia de cambios pendientes de revisión, bloqueo durante grabación manual o captura
  retroactiva (activa, en pausa o deteniéndose), rechazo de referencias obsoletas y DTO
  de error hostil sin rutas.
- Cambio de sesión desde el catálogo: cierre de la revisión anterior, cancelación del
  análisis asociado, sin reutilizar secciones, análisis ni planes de la sesión previa;
  una exportación nueva consulta análisis y plan con tokens y sesión nuevos.
- Validadores estrictos del contrato TypeScript, rechazo de campos privados extra y
  comprobaciones estáticas de fronteras: feature sin Tauri/red, CSS acotado, backend
  sin logs/escaneo y registro de comandos.
