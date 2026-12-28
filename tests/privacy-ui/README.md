# Pruebas UI — regiones sensibles de la captura TRACE

Pruebas reproducibles sin escritorio del componente
`src/features/privacy/PrivacyRegionsEditor.tsx`. Usan capturas y sugerencias
UIA sintéticas en memoria, callbacks locales, Vite y Chrome/Edge en modo
headless con salida DOM. No abren ventanas visibles, no leen capturas reales,
no usan red ni almacenamiento del navegador y no conectan el backend.

## Comandos (desde la raíz del repositorio)

```powershell
.\node_modules\.bin\tsc.cmd --noEmit --pretty false
.\node_modules\.bin\tsc.cmd -p tests\privacy-ui\tsconfig.json --noEmit --pretty false
npm run build
node tests\privacy-ui\run-privacy-ui-tests.mjs
```

Si Chrome/Edge no está en una ruta estándar, definir `CHROME_PATH` con la ruta
del ejecutable. El script headless devuelve código distinto de 0 si alguna
comprobación falla y elimina su directorio temporal al finalizar.

## Archivos

- `fixtures.ts`: capturas sintéticas con URL de imagen ya resuelta (data URL
  SVG en memoria), sugerencias UIA en píxeles relativos, segunda captura para
  probar el reinicio y generador de sugerencias para el límite de 1024.
- `typing.ts`: comprobaciones de tipado de callbacks, props, rectángulos y
  helpers puros (se validan con `tsc --noEmit`; no se ejecutan en el navegador).
- `ui-harness.tsx`: pruebas de contrato, coordenadas, render, dibujo escalado,
  teclado, campos numéricos, sugerencias, límites, deshacer, invalidación,
  cambio de captura, errores y accesibilidad.
- `ui-harness.html`: página mínima del arnés.
- `run-privacy-ui-tests.mjs`: comprobaciones estáticas de fronteras y CSS,
  compilación con Vite, servidor local en `127.0.0.1` y ejecución de Chrome
  headless con perfil temporal.
- `tsconfig.json`: configuración de tipos de las pruebas.

## Cobertura

1. **Contrato, coordenadas y CSS**: `MAX_REGIONS = 1024` y
   `MAX_IMAGE_DIMENSION = 32768` alineados con
   `crates/trace-privacy/src/limits.rs`; validación defensiva de la captura y
   sugerencias sin repetir valores crudos; redondeo hacia fuera (`floor`/`ceil`)
   y recorte a la imagen; límites semiabiertos; conversión de coordenadas de
   pantalla escaladas a píxeles; helpers de campos, movimiento,
   redimensionado y región centrada; CSS cargado solo con prefijo
   `.trace-privacy`.
2. **Estado inicial, copia y accesibilidad**: contador `0 / 1024`, sin bloques
   opacos ni regiones, sugerencias pendientes, acciones y confirmación
   deshabilitadas, sin callbacks automáticos; aviso visible de que el original
   se conserva y de que la copia ocultada la genera el backend; lienzo con rol
   `application`, `tabIndex`, etiqueta ARIA y ayuda descrita; URL de imagen
   usada tal cual; título y clase personalizables.
3. **Dibujo con escala y vista previa opaca**: el lienzo se renderiza escalado
   respecto a las dimensiones reales; el arrastre convierte píxeles de pantalla
   y redondea hacia fuera; recorte en bordes inferior/derecho; arrastre
   invertido; clic sin arrastre no crea región; los bloques se posicionan
   proporcionalmente con fondo sólido opaco sin transparencia, desenfoque ni
   opacidad reducida; confirmación con regiones en píxeles en orden.
4. **Teclado, campos numéricos y deshacer**: creación con el botón «Añadir
   región»; flechas mueven 1 px y Mayús+flechas 10 px; Alt+flechas
   redimensionan; límites en los bordes; campos X/Y/Ancho/Alto actualizan y
   acotan a la imagen; valores no numéricos se ignoran y la entrada controlada
   se restaura; Ctrl+Z y botón «Deshacer» recorren el historial; Supr elimina la
   región seleccionada.
5. **Sugerencias UIA**: solo se listan sugerencias válidas; las parcialmente
   fuera se recortan y las fraccionarias se redondean hacia fuera; las
   inválidas se cuentan y no se listan; aceptar una o todas añade regiones en
   el orden de las sugerencias; las aceptadas quedan deshabilitadas; deshacer
   devuelve las sugerencias a pendientes y revierte el lote completo.
6. **Límite de regiones**: aceptar todas con 1027 sugerencias añade exactamente
   1024, deja 3 pendientes y deshabilita aceptar, añadir y dibujar; el aviso
   indica el límite; la confirmación entrega 1024 regiones válidas dentro de
   la imagen; deshacer revierte el lote completo y vuelve a habilitar las
   acciones.
7. **Invalidación y cambio de captura**: confirmar entrega copias en píxeles y
   una mutación del objeto recibido no altera el estado interno; seleccionar no
   invalida; editar por teclado, campos numéricos, eliminar, deshacer o dibujar
   invalida la confirmación, desmarca la casilla y bloquea confirmar hasta
   volver a revisar; un re-render con la misma captura conserva estado; cambiar
   de captura (id, URL o dimensiones) reinicia regiones, historial, avisos,
   sugerencias y confirmación.
8. **Errores**: props de captura o sugerencias inválidas muestran un error
   fatal accesible sin controles ni callbacks y sin repetir valores crudos; un
   callback que lanza un error muestra un mensaje estático sin filtrar el
   mensaje original y permite reintentar.

El runner también comprueba que el feature solo importe React y módulos
locales, y que no contenga Tauri, red, almacenamiento del navegador, APIs de
escritorio, `console` ni HTML inseguro.
