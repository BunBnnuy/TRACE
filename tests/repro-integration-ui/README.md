# Pruebas headless de integración del plan de reproducción

Pruebas sintéticas sin escritorio de la conexión entre `ReviewPage`,
`IncidentExportSection`, `AnalysisSection`, `ReproductionPlanSection`,
`ReproductionPlanPreview` y los comandos Tauri simulados de `trace-repro`. No
abren JUMP, no usan red, no leen datos reales y no empaquetan la aplicación.

## Comandos

```powershell
.\node_modules\.bin\tsc.cmd --noEmit --pretty false
.\node_modules\.bin\tsc.cmd -p tests\repro-integration-ui\tsconfig.json --noEmit --pretty false
node tests\repro-integration-ui\run-repro-integration-ui-tests.mjs
```

## Cobertura

- Exportación sintética de incidente v0.3 y consulta del plan por token opaco y
  selección vigente, sin rutas ni campos arbitrarios en los argumentos.
- Renderizado accesible en español de objetivo de ventana, política declarativa,
  pasos ordenados, comprobación final, incertidumbres, omisiones y referencias.
- Textos capturados con HTML/script se muestran como datos no confiables, sin
  interpretarse ni ejecutarse.
- Guardado explícito de Markdown y JSON junto al paquete, con confirmación de
  carpeta, nombres, tamaños y SHA-256; nada se guarda automáticamente.
- Cambio de selección: invalida el plan y el análisis anteriores, ignora
  respuestas tardías y permite re-exportar con la selección nueva.
- Edición de regiones sensibles (pendientes o con coordenadas cambiadas) sin
  modificar los IDs: invalida plan y análisis, mantiene la consulta revalidando
  solo IDs contra el paquete censurado y permite re-exportar y guardar el plan
  de la nueva versión.
- Cambio de sesión: desmonta el plan anterior, ignora su respuesta tardía y usa
  el token y la selección de la nueva sesión.
- Errores seguros: códigos estáticos traducidos, fallback para errores crudos,
  rechazo de respuestas con banderas inseguras o rutas arbitrarias y estado
  ocupado del botón durante el guardado.
