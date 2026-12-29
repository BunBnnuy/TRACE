# Pruebas UI — geometría y teclado del Sidebar

Regresión headless de `Sidebar` y `StatusBar` en los dos tamaños soportados
(`1024x700` y `1280x820`): visibilidad real de la navegación y el pie con
versión, scroll del sidebar, ausencia de solapamientos y acceso por teclado.

## Comandos (desde la raíz del repositorio)

```powershell
.\node_modules\.bin\tsc.cmd --noEmit --pretty false
.\node_modules\.bin\tsc.cmd -p tests\sidebar-layout\tsconfig.json --noEmit --pretty false
node tests\sidebar-layout\run-sidebar-layout-tests.mjs
```

La prueba usa Vite, mocks de `@tauri-apps/api/*`, Chrome/Edge headless con CDP
para fijar el viewport y enviar teclas reales (`Tab`, `Enter`, `PageDown`), y
elimina su directorio temporal al terminar. No abre ventanas visibles ni usa
red externa.
