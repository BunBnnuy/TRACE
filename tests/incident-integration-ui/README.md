# Pruebas UI · integración de exportación de incidentes

Pruebas headless de la conexión entre `App`/`ReviewPage`, la revisión de
sesión, el panel de logs, `IncidentExport`, el puente `src/lib/incident.ts` y
el contrato del backend Tauri. Usan fixtures sintéticos y un mock de
`@tauri-apps/api/core`; no abren ventanas visibles, no usan el escritorio ni
mueven el ratón.

## Comandos (desde la raíz del repositorio)

```powershell
.\node_modules\.bin\tsc.cmd --noEmit --pretty false
.\node_modules\.bin\tsc.cmd -p tests\incident-integration-ui\tsconfig.json --noEmit --pretty false
node tests\incident-integration-ui\run-incident-integration-ui-tests.mjs
```

La prueba headless limpia su directorio temporal y devuelve código distinto de
0 si alguna comprobación falla.

## Cobertura

- Paquete v0.3 abierto por token: panel de exportación montado en `ReviewPage`,
  miniaturas solicitadas solo por ID del catálogo, selección explícita de una
  captura, destino opaco por `choose_incident_destination` sin argumentos y
  exportación por `export_incident` con token y selección exactos.
- Paquete v0.2 con revisión persistida: bloqueo de exportación con cambios
  pendientes, guardado en `save_review` con token y envío posterior de la
  revisión guardada; selección vacía válida sin PNG.
- Destino inválido con apariencia de ruta rechazado sin mostrarlo; errores
  estáticos (`output_already_exists`), errores crudos traducidos a mensaje
  genérico, resultado fuera de contrato rechazado y reintento válido.
- Integración conjunta de ambos paneles: revisión de sesión, logs y
  exportación visibles a la vez; estado sucio combinado de notas y selección
  de logs; exportación bloqueada mientras hay cambios pendientes y
  desbloqueada al guardar o descartar cada panel.
- Sin selección implícita: las entradas guardadas de logs.json aparecen
  saneadas y sin marcar, las capturas no se incluyen por defecto y la
  exportación sin logs conserva el paquete anterior con
  `selected_log_entries: []`.
- Selección parcial de logs guardados: solo se envían a Tauri los IDs elegidos
  en orden guardado; el resultado y el resumen muestran solo esas entradas y
  nunca mensajes, `logs.json` crudo ni rutas.
- Reemplazo de logs.json desde el panel de logs: la selección anterior de
  exportación queda obsoleta, bloquea el botón de exportar, exige descartarla
  o reseleccionar entradas vigentes y después exporta solo las nuevas.
- Errores de backend con códigos estáticos (`unknown_selected_log_entry`,
  `saved_logs_session_mismatch`) sin filtrar rutas ni mensajes crudos, con
  reintento válido.
- Cambio de sesión con logs pendientes: confirmación de descarte, cancelación
  que conserva el bloqueo, y apertura confirmada que reinicia los paneles y el
  estado sucio con la nueva sesión.
- Privacidad en el flujo real de revisión: captura seleccionada, editor
  integrado, región confirmada, envío de `privacy_regions` al backend,
  bloqueo con `privacy_redaction_failed`, reintento con derivado censurado y
  apertura de la sección de análisis tras exportar.
