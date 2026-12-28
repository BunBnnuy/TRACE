# TRACE · Sesión QA `qa-win-0001`

## Resumen

**Título:** La nota no refleja el total actualizado tras añadir un ítem

- **Contrato:** `0.1`
- **Capturada (UTC):** `2026-12-24T09:00:00Z`
- **Aplicación:** Contoso Notas 4\.2\.0 · ejecutable `contoso-notes.exe`
- **Entorno Windows:** Windows 11 Pro 23H2 · build «22631\.4460» · locale «es\-ES» · escala `150 %`
- **Política de captura:** nivel mínimo de log `info` · máximo UIA `25` nodos · secretos redactados: sí
- **Veredicto:** **FALLO** (`fail`)

## Resultado esperado y observado

**Esperado**

```text
Al pulsar «Añadir ítem», la nota muestra «Total: 3 artículos» y el botón «Añadir ítem» permanece habilitado.
```

**Observado**

```text
La nota conserva «Total: 2 artículos»; el botón vuelve a estar habilitado tras 2 s y el registro muestra un aviso de sincronización diferida.
```

**Notas**

```text
Escenario sintético para el contrato v0.1; la aplicación, la nota y las capturas referenciadas son ficticias.
```

## Referencias PNG

- `shot-001` — `screenshots/01-nota-inicial.png` — 1920×1080 px — Nota sintética con dos artículos antes de la acción
- `shot-002` — `screenshots/02-tras-anadir.png` — 1920×1080 px — La nota sigue mostrando «Total: 2 artículos»

## Línea temporal

### `00:00:00.000` · Marcador · inicio

Inicio de la reproducción sintética

### `00:00:00.250` · Acción · `launch`

Abrir Contoso Notas con una nota de prueba local

### `00:00:00.600` · Captura `shot-001`

![Nota sintética con dos artículos antes de la acción](screenshots/01-nota-inicial.png)

### `00:00:00.900` · Instantánea UIA · 4 nodos

Ventana: «Contoso Notas — Nota de prueba» · Foco: `n3`

- `n1` · «Window» · nombre «Contoso Notas — Nota de prueba» · automation_id «MainWindow» · bounds `120,90 1440×900` · estados `enabled`
  - `n2` · «Text» · nombre «Lista de artículos» · automation_id «ItemsSummary» · bounds `180,260 620×120` · estados `enabled`
  - `n3` · «Button» · nombre «Añadir ítem» · automation_id «AddItemButton» · bounds `860,250 180×48` · estados `enabled, focused` · patrones «Invoke» · **foco**
  - `n4` · «Text» · nombre «Total: 2 artículos» · automation_id «TotalLabel» · bounds `860,330 240×36` · estados `enabled`

### `00:00:01.050` · Marcador · paso

Paso 1: pulsar «Añadir ítem»

### `00:00:01.150` · Acción · `click`

Pulsar el botón «Añadir ítem»

### `00:00:01.200` · Acción · `wait`

Esperar a que termine la sincronización (máximo 2 s)

### `00:00:01.300` · Log · `info` · `contoso.notes`

```text
Evento local: añadir_ítem iniciado (ítem de prueba 3).
```

### `00:00:01.450` · Log · `warning` · `contoso.sync`

```text
Sincronización diferida: respuesta simulada 503 para el ítem 3; se reintentará. Cabecera de autenticación: [REDACTADO].
```

### `00:00:03.150` · Captura `shot-002`

![La nota sigue mostrando «Total: 2 artículos»](screenshots/02-tras-anadir.png)

### `00:00:03.250` · Instantánea UIA · 5 nodos

Ventana: «Contoso Notas — Nota de prueba»

- `n1` · «Window» · nombre «Contoso Notas — Nota de prueba» · automation_id «MainWindow» · bounds `120,90 1440×900` · estados `enabled`
  - `n2` · «Text» · nombre «Lista de artículos» · automation_id «ItemsSummary» · bounds `180,260 620×120` · estados `enabled`
  - `n3` · «Button» · nombre «Añadir ítem» · automation_id «AddItemButton» · bounds `860,250 180×48` · estados `enabled` · patrones «Invoke»
  - `n4` · «Text» · nombre «Total: 2 artículos» · automation_id «TotalLabel» · bounds `860,330 240×36` · estados `enabled`
  - `n5` · «Text» · nombre «Sincronización pendiente» · automation_id «SyncStatus» · bounds `860,390 240×32` · estados `enabled`

### `00:00:03.400` · Marcador · anomalía

El total visible no cambia después de la sincronización

### `00:00:03.600` · Marcador · fin

Fin de la reproducción sintética

