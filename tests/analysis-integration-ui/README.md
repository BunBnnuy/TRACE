# Pruebas headless de integración del análisis con IA

Pruebas de integración sin escritorio de la conexión extremo a extremo entre
`ReviewPage`, `IncidentExportSection`, `AnalysisSection`, `AnalysisPreview` y
los comandos Tauri simulados del backend de análisis. No ejecutan modelos
reales, no usan red ni datos privados y no abren ventanas visibles.

## Comandos

```powershell
.\node_modules\.bin\tsc.cmd --noEmit --pretty false
.\node_modules\.bin\tsc.cmd -p tests\analysis-integration-ui\tsconfig.json --noEmit --pretty false
node tests\analysis-integration-ui\run-analysis-integration-ui-tests.mjs
```

## Cobertura

- Exportación de incidente con `package_token` opaco y apertura de catálogos
  desde `ReviewPage` sin enviar rutas ni bytes PNG al frontend.
- Proveedores: Claude Code disponible y declarado como procesamiento externo;
  Codex y OpenCode deshabilitados con motivos estáticos traducidos.
- Selección explícita, modelo y esfuerzo opcionales, vista previa exacta,
  confirmación, ejecución, resultado con `AnalysisPreview` y guardado explícito
  del informe junto al paquete.
- Errores estáticos traducidos (preparación, ejecución y guardado), con
  rechazo de mensajes crudos que contengan rutas o secretos.
- Cancelación desde la UI mediante `cancel_analysis` con el token opaco y
  cancelación al cambiar de sesión.
