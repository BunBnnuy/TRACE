# trace-privacy · ocultación determinista de regiones sensibles en PNG

Crate Rust autónomo para ocultar regiones sensibles de una captura PNG antes
de compartirla. Recibe **bytes PNG en memoria** y una lista de rectángulos en
píxeles; devuelve un PNG nuevo donde cada región queda cubierta por un relleno
uniforme y opaco, sin desenfoque ni pixelado reversible.

- No depende de Tauri, JUMP, escritorio, CLI, red, APIs de modelos ni de otros
  crates del repositorio en tiempo de ejecución. Solo usa `png` y `sha2`, con
  versiones fijadas iguales a las del repositorio (`png = "=0.18.1"`,
  `sha2 = "=0.11.3"`).
- No escribe en disco, no modifica los bytes de entrada y no abre archivos:
  toda la operación ocurre en memoria.
- Prohíbe `unsafe` (`#![forbid(unsafe_code)]` y `unsafe_code = "forbid"` en
  `Cargo.toml`) y documenta su API pública.
- Devuelve SHA-256 en hexadecimal minúscula del PNG de origen y del PNG de
  destino, además de un resumen de las regiones aplicadas **sin contenido de
  imagen**.
- Elimina metadatos y chunks auxiliares del PNG de salida y produce bytes
  deterministas para la misma entrada, regiones y opciones.

## Flujo de uso

```rust
use trace_privacy::{redact_png, FillColor, PixelRect};

fn ocultar(png: &[u8]) -> Result<Vec<u8>, trace_privacy::PrivacyError> {
    // Rectángulos en píxeles de la imagen, con límites semiabiertos:
    // columnas x..x+width y filas y..y+height.
    let regiones = [
        PixelRect::new(10, 10, 220, 28), // campo de usuario
        PixelRect::new(400, 120, 180, 24),
    ];

    let resultado = redact_png(png, &regiones)?;

    // Hashes y resumen sin bytes de píxeles.
    assert_eq!(resultado.report.source_sha256.len(), 64);
    assert_eq!(resultado.report.output_sha256.len(), 64);
    assert_eq!(resultado.report.summary.regions, regiones);

    // PNG nuevo, sin metadatos ni chunks auxiliares.
    Ok(resultado.bytes)
}
```

Con color de relleno personalizado (siempre opaco):

```rust
use trace_privacy::{redact_png_with_fill, FillColor, PixelRect};

fn ocultar_en_negro(png: &[u8]) -> Result<Vec<u8>, trace_privacy::PrivacyError> {
    let relleno = FillColor::new(0, 0, 0);
    let resultado = redact_png_with_fill(png, &[PixelRect::new(0, 0, 100, 20)], relleno)?;
    Ok(resultado.bytes)
}
```

Opciones explícitas:

```rust
use trace_privacy::{redact_png_with_options, FillColor, PixelRect, RedactionOptions};

fn ocultar_con_opciones(png: &[u8]) -> Result<Vec<u8>, trace_privacy::PrivacyError> {
    let opciones = RedactionOptions::new().with_fill(FillColor::new(32, 32, 32));
    let resultado = redact_png_with_options(png, &[PixelRect::new(4, 4, 40, 12)], &opciones)?;
    Ok(resultado.bytes)
}
```

## API pública

### Redacción PNG

- `redact_png(input: &[u8], regions: &[PixelRect]) -> Result<RedactedPng, PrivacyError>`
  - Relleno negro opaco por defecto.
  - Acepta cero regiones: re-codifica el PNG limpio sin modificar píxeles.
- `redact_png_with_fill(input: &[u8], regions: &[PixelRect], fill: FillColor) -> Result<RedactedPng, PrivacyError>`.
- `redact_png_with_options(input: &[u8], regions: &[PixelRect], options: &RedactionOptions) -> Result<RedactedPng, PrivacyError>`.
- `RedactedPng`:
  - `bytes: Vec<u8>`: PNG nuevo en memoria.
  - `report: RedactionReport`: hashes, tamaños, formato y resumen.
- `RedactionReport`:
  - `source_sha256` y `output_sha256`: SHA-256 en hexadecimal minúscula (64
    caracteres) de los bytes de entrada y salida.
  - `input_bytes`, `output_bytes`, `width`, `height`.
  - `source_color: ColorKind`, `source_bit_depth: u8` del PNG de entrada.
  - `output_color: ColorKind` (`rgb` o `rgba`), `output_bit_depth` (8 o 16).
  - `fill: FillColor`.
  - `summary: RedactionSummary` con `regions: Vec<PixelRect>` en el mismo orden
    de la petición y `covered_pixels: u64` (unión de regiones sin contar dos
    veces los solapes).
- `PixelRect { x, y, width, height }`:
  - `PixelRect::new(x, y, width, height)`.
  - `right()`, `bottom()` con suma comprobada.
  - `expand_and_clip(margin_px, image_width, image_height)`: expande el margen
    por cada lado y recorta a la imagen.
- `FillColor { r, g, b }`: `FillColor::BLACK`, `FillColor::new(r, g, b)`. No
  tiene canal alfa configurable: el relleno es siempre opaco.
- `RedactionOptions { fill }`: `new()`, `with_fill(...)`, `Default` (negro).
- `RedactionSummary`, `RedactionReport`, `ColorKind`.

### Coordenadas UIA normalizadas

El contrato **v0.3** de `crates/trace-evidence` (`src/uia.rs`) define
`UiaControlRect` en **píxeles relativos al área visible del objetivo**:
`x` e `y` relativos al borde izquierdo/superior visible del objetivo, `width`
y `height` visibles recortados al objetivo, con origen arriba a la izquierda,
`x` hacia la derecha, `y` hacia abajo y límites semiabiertos
`[x, x + width) × [y, y + height)`. La geometría válida cumple
`x + width <= target_width` y `y + height <= target_height`; las capturas
vinculadas a un clic usan las mismas dimensiones visibles del objetivo.

Esta biblioteca usa la misma convención al convertir coordenadas **relativas
normalizadas** (`[0.0, 1.0]` respecto al objetivo) a píxeles:

- `NormalizedRect { x, y, width, height }`:
  - Valores finitos, `x`/`y` en `[0.0, 1.0)`, `width`/`height` positivos y
    `x + width <= 1.0`, `y + height <= 1.0`.
  - `validate()` y `to_relative_pixels(target_width, target_height)`.
  - La conversión redondea el borde izquierdo/superior hacia abajo (`floor`) y
    el derecho/inferior hacia arriba (`ceil`) para no dejar fuera ningún píxel
    solapado; garantiza al menos 1×1 píxel y que el resultado queda dentro del
    objetivo.
- `normalized_rect_to_pixels(rect, image_width, image_height, margin_px)`:
  - Caso habitual en que objetivo e imagen coinciden.
  - Convierte a píxeles relativos, expande `margin_px` por cada lado y recorta
    a la imagen.
- `normalized_target_rect_to_pixels(rect, target_width, target_height, image_width, image_height, margin_px)`:
  - Permite dimensiones de objetivo distintas de la imagen (por ejemplo, una
    captura que contiene el objetivo); el origen del objetivo se supone
    alineado con el origen de la imagen.
  - Si tras el recorte no queda ningún píxel, devuelve
    `PrivacyError::RegionClippedAway`.

Ejemplo:

```rust
use trace_privacy::{normalized_rect_to_pixels, NormalizedRect, PixelRect};

fn region_del_campo() -> Result<PixelRect, trace_privacy::PrivacyError> {
    // Control UIA normalizado respecto al objetivo de 1000×500 px.
    let control = NormalizedRect::new(0.10, 0.20, 0.30, 0.40);
    // x=100, y=100, ancho=300, alto=200; margen de 8 px y recorte a la imagen.
    normalized_rect_to_pixels(control, 1000, 500, 8)
    // -> PixelRect { x: 92, y: 92, width: 316, height: 216 }
}
```

## Límites duros

Todas las constantes están en `trace_privacy::limits` y se reexportan en la
raíz del crate. No son configurables por el llamador.

| Ámbito | Límite | Constante |
| --- | --- | --- |
| Bytes del PNG de entrada | 32 MiB | `MAX_PNG_BYTES` |
| Lado máximo de la imagen | 32 768 px | `MAX_IMAGE_DIMENSION` |
| Memoria decodificada / de trabajo | 128 MiB | `MAX_DECODED_BYTES` |
| Regiones por petición | 1024 | `MAX_REGIONS` |
| Bytes del PNG de salida | 64 MiB | `MAX_OUTPUT_BYTES` |

También se rechazan:

- PNG corruptos, truncados, sin firma/IHDR válidos o con CRC/contenido de
  imagen inválido.
- Dimensiones de imagen u objetivo cero o superiores a `MAX_IMAGE_DIMENSION`.
- Rectángulos con `width == 0` o `height == 0`.
- Rectángulos cuyos límites `x + width` o `y + height` desbordan `u32`.
- Rectángulos cuyos límites quedan fuera de la imagen (`right > width` o
  `bottom > height`).
- Rectángulos normalizados no finitos, negativos, vacíos o que exceden
  `[0.0, 1.0]`.

Los rectángulos pueden solaparse: se rellena la unión y `covered_pixels`
informa del área única cubierta.

## Formatos PNG y salida

- Se aceptan PNG estáticos en escala de grises (1/2/4/8/16 bits), RGB
  (8/16 bits), indexados con o sin `tRNS` (1/2/4/8 bits), escala de grises con
  alfa (8/16 bits) y RGBA (8/16 bits), incluidos entrelazados.
- La salida siempre es un PNG estático RGB u RGBA (8 u 16 bits):
  - Escala de grises se expande a RGB replicando la muestra.
  - Escala de grises con alfa se expande a RGBA.
  - Indexado se expande a RGB o RGBA aplicando la paleta y `tRNS`.
  - RGB/RGBA conservan su profundidad de 8 o 16 bits.
- Los píxeles fuera de las regiones conservan su valor decodificado (color y
  alfa originales; en 16 bits se conservan las muestras de 16 bits).
- Dentro de cada región todos los píxeles quedan exactamente en el color de
  relleno RGB con alfa opaco (`255` en 8 bits, `65535` en 16 bits). No hay
  desenfoque, degradado, mezcla con el original ni pixelado reversible.
- La salida se codifica con compresión y filtro deterministas y solo contiene
  los chunks esenciales `IHDR`, `IDAT` (uno o varios) e `IEND`. Se eliminan
  `tEXt`, `zTXt`, `iTXt`, `gAMA`, `cHRM`, `sRGB`, `iCCP`, `pHYs`, `eXIf`,
  `tIME`, `PLTE`, `tRNS`, chunks privados y cualquier chunk de animación.
- La misma entrada, regiones y opciones producen siempre los mismos bytes y
  el mismo informe. Dos entradas con los mismos píxeles pero metadatos
  distintos producen el mismo PNG de salida.

## Errores

`PrivacyError` tiene mensajes estáticos en español y `code()` ASCII estable.
No incluye bytes de imagen, contenido de píxeles ni rutas locales.

| `code()` | Variante | Motivo |
| --- | --- | --- |
| `input_too_large` | `InputTooLarge { max }` | PNG de entrada supera `MAX_PNG_BYTES` |
| `invalid_png` | `InvalidPng` | PNG no válido, truncado o corrupto |
| `invalid_dimensions` | `InvalidDimensions { max }` | Dimensiones PNG cero o excesivas |
| `png_decode_limit_exceeded` | `PngDecodeLimitExceeded { max }` | Memoria decodificada excesiva |
| `too_many_regions` | `TooManyRegions { max }` | Más de `MAX_REGIONS` regiones |
| `empty_region` | `EmptyRegion { index }` | Región con ancho o alto cero |
| `region_overflow` | `RegionOverflow { index }` | `x + width` o `y + height` desborda |
| `region_out_of_bounds` | `RegionOutOfBounds { index }` | Región fuera de la imagen |
| `invalid_normalized_rect` | `InvalidNormalizedRect` | Rectángulo normalizado inválido |
| `invalid_image_dimensions` | `InvalidImageDimensions { max }` | Dimensiones de imagen u objetivo inválidas |
| `region_clipped_away` | `RegionClippedAway` | Región vacía tras margen y recorte |
| `output_too_large` | `OutputTooLarge { max }` | PNG de salida supera `MAX_OUTPUT_BYTES` |
| `encoding_failed` | `EncodingFailed` | Fallo interno al codificar la salida |

## Seguridad, privacidad y limitaciones

- **Ocultación irreversible en memoria**: las regiones se sustituyen por un
  color sólido opaco antes de codificar. El PNG nuevo no contiene los píxeles
  originales dentro de las regiones ni metadatos del original.
- **El llamador elige las regiones**: la biblioteca no analiza el contenido de
  la imagen, no detecta texto ni secretos y no decide qué zonas son sensibles.
  Una región olvidada sigue visible en la salida.
- **Sin escritura ni modificación de originales**: la API solo recibe y
  devuelve bytes; no abre archivos, no escribe en disco y no puede borrar ni
  alterar copias externas del PNG original.
- **Límites de recursos**: entrada, dimensiones, memoria decodificada, número
  de regiones y salida están acotados para evitar bombas de descompresión,
  asignaciones desmedidas y peticiones abusivas.
- **Metadatos**: se eliminan todos los chunks auxiliares del PNG de salida; no
  se conserva perfil ICC, gamma, EXIF, texto ni densidad de píxel.
- **Coordenadas UIA**: la conversión normalizada asume que el objetivo y la
  imagen comparten origen; si el objetivo está desplazado dentro de una captura
  mayor, el anfitrión debe trasladar el rectángulo resultante antes de llamar a
  `redact_png`. La convención de píxeles relativa al objetivo es la del
  contrato v0.3 de `trace-evidence`.
- **Sin `unsafe`, red, procesos ni escritorio**: no hay llamadas al sistema
  fuera de la asignación de memoria y la codificación/decodificación en
  memoria.

## Pruebas y verificación

Las pruebas son exclusivamente sintéticas: generan PNG en memoria con `png`,
no leen archivos, no usan capturas reales ni el escritorio.

```powershell
cd crates/trace-privacy
cargo fmt --all -- --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline --locked
cargo doc --offline --no-deps
```

Cobertura principal (`tests/privacy.rs`):

- píxeles dentro cubiertos con relleno opaco y fuera intactos;
- regiones solapadas, bordes, esquinas, imagen completa y área única cubierta;
- formatos gris 1/8/16, gris con alfa, RGB/RGBA 8 y 16 bits, indexado con y sin
  `tRNS`;
- PNG corruptos (vacío, basura, truncado, firma alterada, CRC/IDAT alterado);
- límites de tamaño de entrada, dimensiones, memoria decodificada, número de
  regiones, regiones vacías, desbordamientos y fuera de imagen;
- determinismo, hashes SHA-256, metadatos ausentes y chunks auxiliares
  eliminados, incluidos `tEXt`, `gAMA`, `pHYs`, `tIME` y chunks privados;
- conversión UIA normalizada con redondeo conservador, margen, recorte,
  objetivo distinto de la imagen y errores estables.

## Archivos del crate

| Ruta | Descripción |
| --- | --- |
| `src/lib.rs` | Documentación, `forbid(unsafe_code)` y reexportaciones públicas |
| `src/limits.rs` | Constantes y límites duros |
| `src/error.rs` | `PrivacyError` con códigos estables |
| `src/digest.rs` | SHA-256 en hexadecimal minúscula |
| `src/rect.rs` | `PixelRect`, `NormalizedRect` y conversión UIA v0.3 |
| `src/png.rs` | Decodificación acotada, relleno opaco, informe y recodificación |
| `tests/common/mod.rs` | Utilidades sintéticas de PNG, chunks, CRC y decodificación |
| `tests/privacy.rs` | Pruebas de integración sintéticas |
