//! Neutralización de controles y escape conservador para datos dinámicos.
//!
//! Todo texto procedente del modelo o de campos no confiables del paquete se
//! trata como dato: se colapsa en una sola línea, se eliminan controles y
//! formatos invisibles, y en Markdown se escapa la puntuación ASCII para
//! impedir énfasis, código, HTML, entidades, enlaces y autollenlaces.

/// Indica si un carácter es control, formato invisible o separador de línea
/// que no debe llegar tal cual a los artefactos.
pub(crate) fn is_disallowed_control(ch: char) -> bool {
    ch.is_control()
        || matches!(
            ch as u32,
            0x061C
                | 0x200B..=0x200F
                | 0x202A..=0x202E
                | 0x2060..=0x206F
                | 0xFEFF
                | 0xFFF9..=0xFFFB
        )
}

/// Convierte cualquier texto en una sola línea de datos: los controles,
/// formatos invisibles y espacios se colapsan en un espacio ASCII simple.
pub(crate) fn neutralize_text(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut pending_space = false;
    for ch in input.chars() {
        if is_disallowed_control(ch) || ch.is_whitespace() {
            if !output.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            output.push(' ');
            pending_space = false;
        }
        output.push(ch);
    }
    output
}

/// Neutraliza controles y escapa toda la puntuación ASCII para insertar texto
/// no confiable como contenido literal en Markdown.
///
/// `<` y `>` se codifican como entidades para que el Markdown resultante no
/// contenga etiquetas HTML crudas; el resto de la puntuación ASCII (incluidos
/// `[`, `]`, `(`, `)`, `:`, `/`, `&`, `!`, comillas, énfasis y barras
/// invertidas) se escapa con barra invertida. Así se neutralizan HTML,
/// entidades, imágenes, enlaces Markdown, URLs y autollenlaces GFM.
pub(crate) fn escape_markdown_data(input: &str) -> String {
    let normalized = neutralize_text(input);
    let mut output = String::with_capacity(normalized.len() + 8);
    for ch in normalized.chars() {
        match ch {
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            ch if ch.is_ascii_punctuation() => {
                output.push('\\');
                output.push(ch);
            }
            ch => output.push(ch),
        }
    }
    output
}

/// Presenta un valor ya validado como código inline seguro.
///
/// Si el valor contiene una comilla invertida, se degrada a texto escapado.
pub(crate) fn md_code(input: &str) -> String {
    let normalized = neutralize_text(input);
    if normalized.is_empty() {
        return "(vacío)".to_owned();
    }
    if normalized.contains('`') {
        return escape_markdown_data(&normalized);
    }
    format!("`{normalized}`")
}

/// Texto dinámico escapado o una alternativa estática si queda vacío.
pub(crate) fn md_data_or(input: &str, fallback: &'static str) -> String {
    let escaped = escape_markdown_data(input);
    if escaped.is_empty() {
        fallback.to_owned()
    } else {
        escaped
    }
}

pub(crate) fn yes_no(value: bool) -> &'static str {
    if value {
        "sí"
    } else {
        "no"
    }
}
