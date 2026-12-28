# Pruebas UI — vista previa del análisis TRACE

Pruebas reproducibles sin escritorio del componente `src/features/analysis/`.
Usan fixtures sintéticos con la forma serializada real de
`crates/trace-analysis` (`adab967`), callbacks en memoria, Vite y Chrome/Edge
en modo headless con salida DOM. No abren ventanas visibles, no usan datos
reales ni conectan modelos.

## Comandos (desde la raíz del repositorio)

```powershell
.\node_modules\.bin\tsc.cmd --noEmit --pretty false
.\node_modules\.bin\tsc.cmd -p tests\analysis-ui\tsconfig.json --noEmit --pretty false
node tests\analysis-ui\run-analysis-ui-tests.mjs
```

Si Chrome/Edge no está en una ruta estándar, definir `CHROME_PATH` con la ruta
del ejecutable. El script headless devuelve código distinto de 0 si alguna
comprobación falla y elimina su directorio temporal al finalizar.

## Archivos

- `fixtures.ts`: catálogos sintéticos de capturas y logs, proveedores
  simulados, vista previa generada por petición y respuestas válidas/inválidas.
- `typing.ts`: comprobaciones de tipado de callbacks, props y submission
  (se validan con `tsc --noEmit`; no se ejecutan en el navegador).
- `ui-harness.tsx`: pruebas de contrato, render, interacción, cancelación,
  invalidación, errores y navegación de citas.
- `ui-harness.html`: página mínima del arnés.
- `run-analysis-ui-tests.mjs`: comprobaciones estáticas de fronteras/CSS,
  compilación con Vite, servidor local en `127.0.0.1` y ejecución de Chrome
  headless con perfil temporal.
- `tsconfig.json`: configuración de tipos de las pruebas.

## Cobertura

1. **Contrato real y validadores**: constantes, petición vacía por defecto,
   catálogos, proveedores, vista previa (`context`, `context_json` compacto y
   `selected_images`), omisiones, integridad de `selected_images`, rechazo de
   campos desconocidos sin repetir nombres/valores, truncamientos, sesión
   ajena, respuestas válidas y rechazos por citas inventadas, duplicadas,
   anotaciones usadas como observación, límites y campos extra. Códigos de
   error estáticos, CSS cargado con prefijo `.trace-analysis` y keyframes
   locales.
2. **Estado inicial**: selección de imágenes y logs vacía, contadores en cero,
   confirmación y solicitud deshabilitadas, sin vista previa ni texto exacto,
   sin callbacks automáticos; proveedor sin selección implícita, estados de
   procesamiento declarado y advertencia visible de posible procesamiento
   externo.
3. **Flujo principal**: selección explícita en orden de catálogo, petición
   tipada, `AbortSignal` vigente, vista previa validada, texto `context_json`
   exacto en `<pre>`, imágenes adjuntas, omisiones con códigos y conteos,
   confirmación explícita, submission con `contextJson` exacto y proveedor
   elegido, resultados validados con tipos de hallazgo y citas navegables a
   evento, imagen, log y anotación, incluidos textos no confiables y foco en
   el detalle.
4. **Invalidación**: cambios de selección de logs, proveedor y «Quitar
   selección» descartan vista previa, confirmación y resultados; cambios de
   catálogo o sesión remontan el espacio de trabajo y reinician el estado.
5. **Cancelación**: cancelar preparación o análisis aborta el `AbortSignal`,
   restablece el estado y descarta respuestas tardías; cambiar datos durante
   una preparación también aborta y descarta la respuesta obsoleta; reintentos
   funcionan.
6. **Errores**: vista previa con contrato inválido, códigos estáticos del
   anfitrión, errores genéricos sin fuga de mensajes crudos, respuesta con
   citas inventadas que no se renderiza ni crea enlaces, y respuesta JSON
   cruda válida que sí se muestra tras validarla.
7. **Límites y estados vacíos**: 16 imágenes y 32 logs máximos con el
   siguiente elemento deshabilitado, vista previa válida en el límite,
   catálogos/proveedores vacíos con omisiones de logs ausentes, y error fatal
   accesible sin callbacks para props inválidas.

El runner también comprueba que el feature solo importe React y módulos
locales, y que no contenga Tauri, red, almacenamiento del navegador, modelos,
ejecución de procesos ni APIs de escritorio.
