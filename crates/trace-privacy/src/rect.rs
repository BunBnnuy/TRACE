//! Rectángulos en píxeles y conversión desde coordenadas UIA normalizadas.
//!
//! La convención de coordenadas sigue el contrato v0.3 de `trace-evidence`:
//! origen en la esquina superior izquierda del área visible del objetivo, `x`
//! hacia la derecha, `y` hacia abajo, coordenadas en píxeles y límites
//! semiabiertos `[x, x + width) × [y, y + height)`. Un rectángulo relativo al
//! objetivo cumple `x + width <= target_width` y
//! `y + height <= target_height`.
//!
//! La utilidad de este módulo acepta además un rectángulo normalizado en
//! `[0.0, 1.0]` respecto al objetivo, lo convierte a píxeles relativos con la
//! misma convención, expande el margen configurable y recorta el resultado a
//! la imagen de destino.

use crate::error::PrivacyError;
use crate::limits::MAX_IMAGE_DIMENSION;

/// Rectángulo en píxeles con origen en la esquina superior izquierda.
///
/// Los límites son semiabiertos: cubre las columnas `x..x + width` y las filas
/// `y..y + height`. Un ancho o alto cero representa una región vacía.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PixelRect {
    /// Coordenada X del borde izquierdo.
    pub x: u32,
    /// Coordenada Y del borde superior.
    pub y: u32,
    /// Ancho en píxeles.
    pub width: u32,
    /// Alto en píxeles.
    pub height: u32,
}

impl PixelRect {
    /// Crea un rectángulo en píxeles.
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Devuelve `x + width` si no desborda `u32`.
    pub const fn right(self) -> Option<u32> {
        self.x.checked_add(self.width)
    }

    /// Devuelve `y + height` si no desborda `u32`.
    pub const fn bottom(self) -> Option<u32> {
        self.y.checked_add(self.height)
    }

    /// Expande el rectángulo `margin_px` píxeles por cada lado y lo recorta a
    /// la imagen indicada.
    ///
    /// El margen se aplica antes del recorte; si el rectángulo original ya
    /// está vacío o desborda, se rechaza. Si tras el recorte no queda ningún
    /// píxel, devuelve [`PrivacyError::RegionClippedAway`].
    pub fn expand_and_clip(
        self,
        margin_px: u32,
        image_width: u32,
        image_height: u32,
    ) -> Result<PixelRect, PrivacyError> {
        validate_image_dimensions(image_width, image_height)?;
        validate_region_shape(self, 0)?;
        let right = self
            .right()
            .ok_or(PrivacyError::RegionOverflow { index: 0 })?;
        let bottom = self
            .bottom()
            .ok_or(PrivacyError::RegionOverflow { index: 0 })?;

        let left = self.x.saturating_sub(margin_px).min(image_width);
        let top = self.y.saturating_sub(margin_px).min(image_height);
        let right = u64::from(right)
            .saturating_add(u64::from(margin_px))
            .min(u64::from(image_width)) as u32;
        let bottom = u64::from(bottom)
            .saturating_add(u64::from(margin_px))
            .min(u64::from(image_height)) as u32;

        if right <= left || bottom <= top {
            return Err(PrivacyError::RegionClippedAway);
        }
        Ok(PixelRect::new(left, top, right - left, bottom - top))
    }
}

/// Rectángulo normalizado en `[0.0, 1.0]` respecto al área visible del
/// objetivo.
///
/// `x` e `y` son los bordes izquierdo y superior; `width` y `height` son
/// fracciones positivas. Debe cumplirse `x + width <= 1.0` y
/// `y + height <= 1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NormalizedRect {
    /// Borde izquierdo normalizado (`0.0..1.0`).
    pub x: f64,
    /// Borde superior normalizado (`0.0..1.0`).
    pub y: f64,
    /// Ancho normalizado (`> 0.0`).
    pub width: f64,
    /// Alto normalizado (`> 0.0`).
    pub height: f64,
}

impl NormalizedRect {
    /// Crea un rectángulo normalizado; la validación ocurre al convertirlo.
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Valida que los cuatro valores sean finitos, estén en `[0.0, 1.0]`,
    /// que ancho y alto sean positivos y que el rectángulo no exceda el
    /// objetivo.
    pub fn validate(self) -> Result<(), PrivacyError> {
        let values = [self.x, self.y, self.width, self.height];
        if values.iter().any(|value| !value.is_finite()) {
            return Err(PrivacyError::InvalidNormalizedRect);
        }
        if self.x < 0.0
            || self.y < 0.0
            || self.x >= 1.0
            || self.y >= 1.0
            || self.width <= 0.0
            || self.height <= 0.0
            || self.width > 1.0
            || self.height > 1.0
        {
            return Err(PrivacyError::InvalidNormalizedRect);
        }
        let right = self.x + self.width;
        let bottom = self.y + self.height;
        const EPSILON: f64 = 1e-12;
        if !right.is_finite()
            || !bottom.is_finite()
            || right > 1.0 + EPSILON
            || bottom > 1.0 + EPSILON
        {
            return Err(PrivacyError::InvalidNormalizedRect);
        }
        Ok(())
    }

    /// Convierte el rectángulo normalizado a píxeles relativos al objetivo.
    ///
    /// El borde izquierdo/superior se redondea hacia abajo (`floor`) y el
    /// derecho/inferior hacia arriba (`ceil`) para no dejar fuera ningún píxel
    /// que solape el rectángulo normalizado. El resultado siempre tiene al
    /// menos un píxel de ancho y alto, y cumple la convención v0.3:
    /// `x + width <= target_width` y `y + height <= target_height`.
    pub fn to_relative_pixels(
        self,
        target_width: u32,
        target_height: u32,
    ) -> Result<PixelRect, PrivacyError> {
        validate_target_dimensions(target_width, target_height)?;
        self.validate()?;

        let width_f = f64::from(target_width);
        let height_f = f64::from(target_height);
        let right_f = (self.x + self.width).clamp(0.0, 1.0);
        let bottom_f = (self.y + self.height).clamp(0.0, 1.0);

        let mut left = snap_scaled(self.x * width_f).floor().clamp(0.0, width_f) as u32;
        let mut top = snap_scaled(self.y * height_f).floor().clamp(0.0, height_f) as u32;
        let mut right = snap_scaled(right_f * width_f).ceil().clamp(0.0, width_f) as u32;
        let mut bottom = snap_scaled(bottom_f * height_f).ceil().clamp(0.0, height_f) as u32;

        if right <= left {
            if left >= target_width {
                left = target_width - 1;
            }
            right = (left + 1).min(target_width);
        }
        if bottom <= top {
            if top >= target_height {
                top = target_height - 1;
            }
            bottom = (top + 1).min(target_height);
        }

        Ok(PixelRect::new(left, top, right - left, bottom - top))
    }
}

fn snap_scaled(value: f64) -> f64 {
    let nearest = value.round();
    if (value - nearest).abs() <= 1e-9 {
        nearest
    } else {
        value
    }
}

/// Convierte coordenadas relativas normalizadas de un control UIA al
/// rectángulo en píxeles de la imagen, con margen y recorte.
///
/// Se usa la convención del contrato v0.3 de `trace-evidence`: el rectángulo
/// normalizado es relativo al área visible del objetivo (la misma base que
/// `UiaControlRect`), con origen en la esquina superior izquierda y `x`/`y`
/// crecientes hacia la derecha/abajo. En la captura habitual el objetivo y la
/// imagen coinciden; esta función usa las dimensiones de la imagen como
/// dimensiones del objetivo y recorta el resultado a la imagen.
///
/// `margin_px` expande el rectángulo por cada lado antes de recortar a
/// `[0, image_width] × [0, image_height]`.
pub fn normalized_rect_to_pixels(
    rect: NormalizedRect,
    image_width: u32,
    image_height: u32,
    margin_px: u32,
) -> Result<PixelRect, PrivacyError> {
    normalized_target_rect_to_pixels(
        rect,
        image_width,
        image_height,
        image_width,
        image_height,
        margin_px,
    )
}

/// Convierte coordenadas relativas normalizadas de un control UIA a píxeles
/// relativos al objetivo y recorta el resultado a la imagen.
///
/// `target_width`/`target_height` son las dimensiones visibles del objetivo en
/// el clic UIA v0.3; `image_width`/`image_height` son las dimensiones de la
/// captura sobre la que se va a redactar. El origen del objetivo se supone
/// alineado con el origen de la imagen. El margen se aplica por cada lado y el
/// resultado se recorta a la imagen; si no queda ningún píxel se devuelve
/// [`PrivacyError::RegionClippedAway`].
pub fn normalized_target_rect_to_pixels(
    rect: NormalizedRect,
    target_width: u32,
    target_height: u32,
    image_width: u32,
    image_height: u32,
    margin_px: u32,
) -> Result<PixelRect, PrivacyError> {
    validate_target_dimensions(target_width, target_height)?;
    validate_image_dimensions(image_width, image_height)?;
    let relative = rect.to_relative_pixels(target_width, target_height)?;
    relative.expand_and_clip(margin_px, image_width, image_height)
}

pub(crate) fn validate_image_dimensions(width: u32, height: u32) -> Result<(), PrivacyError> {
    if width == 0 || height == 0 || width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return Err(PrivacyError::InvalidImageDimensions {
            max: MAX_IMAGE_DIMENSION,
        });
    }
    Ok(())
}

fn validate_target_dimensions(width: u32, height: u32) -> Result<(), PrivacyError> {
    if width == 0 || height == 0 || width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return Err(PrivacyError::InvalidImageDimensions {
            max: MAX_IMAGE_DIMENSION,
        });
    }
    Ok(())
}

/// Comprueba que una región no esté vacía y que sus límites no desborden.
pub(crate) fn validate_region_shape(rect: PixelRect, index: usize) -> Result<(), PrivacyError> {
    if rect.width == 0 || rect.height == 0 {
        return Err(PrivacyError::EmptyRegion { index });
    }
    if rect.right().is_none() || rect.bottom().is_none() {
        return Err(PrivacyError::RegionOverflow { index });
    }
    Ok(())
}

/// Valida forma y límites de todas las regiones contra las dimensiones de la
/// imagen.
pub(crate) fn validate_regions_in_image(
    regions: &[PixelRect],
    image_width: u32,
    image_height: u32,
) -> Result<(), PrivacyError> {
    for (index, rect) in regions.iter().enumerate() {
        validate_region_shape(*rect, index)?;
        let right = rect.right().ok_or(PrivacyError::RegionOverflow { index })?;
        let bottom = rect
            .bottom()
            .ok_or(PrivacyError::RegionOverflow { index })?;
        if right > image_width || bottom > image_height {
            return Err(PrivacyError::RegionOutOfBounds { index });
        }
    }
    Ok(())
}
