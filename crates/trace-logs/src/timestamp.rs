//! Marcas de tiempo RFC 3339 con zona explícita y ventana de sesión.
//!
//! Se admite `YYYY-MM-DDTHH:MM:SS[.fracción](Z|±HH:MM)` con `T`/`t`, `Z`/`z`,
//! fracción de 1 a 9 dígitos y desplazamiento explícito. No se admiten fechas
//! sin zona, `-00:00`, segundos bisiestos ni fracciones de más de 9 dígitos.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{SessionWindowError, TimestampError};

const NANOS_PER_SECOND: i128 = 1_000_000_000;
const NANOS_PER_MILLI: i128 = 1_000_000;
const SECONDS_PER_DAY: i64 = 86_400;
const MAX_TIMESTAMP_BYTES: usize = 35;
const MIN_TIMESTAMP_BYTES: usize = 19;

/// Marca de tiempo RFC 3339 ya validada, con zona explícita.
///
/// Conserva la representación original (incluido su desplazamiento) y ofrece
/// su normalización a UTC. La igualdad es textual; para comparar instantes se
/// usan los métodos de esta tipo o [`SessionWindow`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ExplicitTimestamp(String);

impl ExplicitTimestamp {
    /// Valida una marca de tiempo RFC 3339 con zona explícita.
    pub fn parse(value: impl Into<String>) -> Result<Self, TimestampError> {
        let value = value.into();
        parse_rfc3339(&value)?;
        Ok(Self(value))
    }

    /// Devuelve la representación original validada.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Devuelve el instante normalizado a UTC en RFC 3339.
    pub fn to_utc_rfc3339(&self) -> String {
        self.parsed().to_utc_rfc3339()
    }

    /// Desplazamiento original respecto a UTC, en minutos.
    pub fn offset_minutes(&self) -> i16 {
        self.parsed().offset_minutes
    }

    /// Milisegundos desde la época Unix (1970-01-01T00:00:00Z), redondeados
    /// hacia abajo.
    pub fn epoch_millis(&self) -> i64 {
        self.parsed().unix_nanos.div_euclid(NANOS_PER_MILLI) as i64
    }

    /// Indica si la fracción de segundo tiene resolución inferior al milisegundo.
    pub fn has_submillisecond_precision(&self) -> bool {
        self.parsed().has_submillisecond_precision()
    }

    /// Indica si el desplazamiento explícito supera el rango habitual `±14:00`.
    pub fn is_unusual_offset(&self) -> bool {
        self.parsed().is_unusual_offset()
    }

    pub(crate) fn parsed(&self) -> ParsedTimestamp {
        // La única vía de construcción y la deserialización validan la cadena.
        parse_rfc3339(&self.0).expect("ExplicitTimestamp contiene un RFC 3339 validado")
    }
}

impl fmt::Display for ExplicitTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for ExplicitTimestamp {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ExplicitTimestamp {
    type Error = TimestampError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(value)
    }
}

impl From<ExplicitTimestamp> for String {
    fn from(value: ExplicitTimestamp) -> Self {
        value.0
    }
}

impl FromStr for ExplicitTimestamp {
    type Err = TimestampError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

/// Ventana temporal inclusiva de una sesión.
///
/// Ambos extremos deben ser RFC 3339 con zona explícita y `ended_at` no puede
/// ser anterior a `started_at`. La comparación se hace por instante real, no
/// por texto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionWindow {
    /// Inicio inclusivo de la sesión.
    pub started_at: ExplicitTimestamp,
    /// Fin inclusivo de la sesión.
    pub ended_at: ExplicitTimestamp,
}

impl SessionWindow {
    /// Construye una ventana a partir de dos marcas RFC 3339 explícitas.
    pub fn new(started_at: &str, ended_at: &str) -> Result<Self, SessionWindowError> {
        let started_at =
            ExplicitTimestamp::parse(started_at).map_err(SessionWindowError::InvalidStart)?;
        let ended_at =
            ExplicitTimestamp::parse(ended_at).map_err(SessionWindowError::InvalidEnd)?;
        let window = Self {
            started_at,
            ended_at,
        };
        window.validate()?;
        Ok(window)
    }

    /// Construye una ventana desde el inicio y una duración en milisegundos.
    ///
    /// El fin se normaliza a UTC; si la suma sale del rango de años RFC 3339
    /// de cuatro dígitos se devuelve [`SessionWindowError::DurationOverflow`].
    pub fn from_start_and_duration(
        started_at: &str,
        duration_ms: u64,
    ) -> Result<Self, SessionWindowError> {
        let started =
            ExplicitTimestamp::parse(started_at).map_err(SessionWindowError::InvalidStart)?;
        let start_parsed = started.parsed();
        let duration_nanos = i128::from(duration_ms) * NANOS_PER_MILLI;
        let end_nanos = start_parsed
            .unix_nanos
            .checked_add(duration_nanos)
            .ok_or(SessionWindowError::DurationOverflow)?;
        let ended_at = format_utc_nanos(end_nanos).ok_or(SessionWindowError::DurationOverflow)?;
        let ended_at =
            ExplicitTimestamp::parse(ended_at).map_err(SessionWindowError::InvalidEnd)?;
        Ok(Self {
            started_at: started,
            ended_at,
        })
    }

    /// Valida que el fin no sea anterior al inicio.
    pub fn validate(&self) -> Result<(), SessionWindowError> {
        if self.ended_at.parsed().unix_nanos < self.started_at.parsed().unix_nanos {
            return Err(SessionWindowError::EndBeforeStart);
        }
        Ok(())
    }

    pub(crate) fn start_nanos(&self) -> i128 {
        self.started_at.parsed().unix_nanos
    }

    pub(crate) fn end_nanos(&self) -> i128 {
        self.ended_at.parsed().unix_nanos
    }
}

/// Representación interna ya parseada de una marca RFC 3339.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ParsedTimestamp {
    /// Nanosegundos desde la época Unix.
    pub(crate) unix_nanos: i128,
    /// Desplazamiento original respecto a UTC, en minutos.
    pub(crate) offset_minutes: i16,
}

impl ParsedTimestamp {
    pub(crate) fn to_utc_rfc3339(self) -> String {
        format_utc_nanos(self.unix_nanos).expect("un timestamp RFC 3339 parseado está en rango")
    }

    pub(crate) fn has_submillisecond_precision(self) -> bool {
        self.unix_nanos.rem_euclid(NANOS_PER_MILLI) != 0
    }

    pub(crate) fn is_unusual_offset(self) -> bool {
        self.offset_minutes.unsigned_abs() > 14 * 60
    }
}

/// Parsea una marca RFC 3339 estricta con zona explícita.
pub(crate) fn parse_rfc3339(value: &str) -> Result<ParsedTimestamp, TimestampError> {
    let bytes = value.as_bytes();
    if bytes.is_empty() {
        return Err(TimestampError::Empty);
    }
    if bytes.len() < MIN_TIMESTAMP_BYTES {
        return Err(TimestampError::TooShort);
    }
    if bytes.len() > MAX_TIMESTAMP_BYTES {
        return Err(TimestampError::TooLong);
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't')
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return Err(TimestampError::InvalidFormat);
    }
    if !all_digits(&bytes[0..4])
        || !all_digits(&bytes[5..7])
        || !all_digits(&bytes[8..10])
        || !all_digits(&bytes[11..13])
        || !all_digits(&bytes[14..16])
        || !all_digits(&bytes[17..19])
    {
        return Err(TimestampError::InvalidFormat);
    }

    let year = parse_digits(&bytes[0..4]);
    let month = parse_digits(&bytes[5..7]);
    let day = parse_digits(&bytes[8..10]);
    let hour = parse_digits(&bytes[11..13]);
    let minute = parse_digits(&bytes[14..16]);
    let second = parse_digits(&bytes[17..19]);

    validate_date(year, month, day)?;
    if hour > 23 || minute > 59 || second > 59 {
        return Err(TimestampError::InvalidTime);
    }

    let mut index = 19usize;
    let mut fraction_nanos = 0i64;
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        let fraction_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        let digits = index - fraction_start;
        if digits == 0 || digits > 9 {
            return Err(TimestampError::InvalidFormat);
        }
        let mut nanos = 0i64;
        for &digit in &bytes[fraction_start..index] {
            nanos = nanos * 10 + i64::from(digit - b'0');
        }
        for _ in digits..9 {
            nanos *= 10;
        }
        fraction_nanos = nanos;
    }

    if index >= bytes.len() {
        return Err(TimestampError::MissingTimezone);
    }

    let offset_minutes = match bytes[index] {
        b'Z' | b'z' => {
            if index + 1 != bytes.len() {
                return Err(TimestampError::InvalidFormat);
            }
            0i16
        }
        sign @ (b'+' | b'-') => {
            if index + 6 != bytes.len()
                || bytes[index + 3] != b':'
                || !all_digits(&bytes[index + 1..index + 3])
                || !all_digits(&bytes[index + 4..index + 6])
            {
                return Err(TimestampError::InvalidFormat);
            }
            let offset_hours = parse_digits(&bytes[index + 1..index + 3]);
            let offset_mins = parse_digits(&bytes[index + 4..index + 6]);
            if offset_hours > 23 || offset_mins > 59 {
                return Err(TimestampError::InvalidOffset);
            }
            if sign == b'-' && offset_hours == 0 && offset_mins == 0 {
                return Err(TimestampError::UnknownOffset);
            }
            let magnitude = (offset_hours * 60 + offset_mins) as i16;
            if sign == b'-' {
                -magnitude
            } else {
                magnitude
            }
        }
        _ => return Err(TimestampError::InvalidFormat),
    };

    let days = days_from_civil(i64::from(year), month, day);
    let local_seconds = days * SECONDS_PER_DAY
        + i64::from(hour) * 3600
        + i64::from(minute) * 60
        + i64::from(second);
    let utc_seconds = local_seconds - i64::from(offset_minutes) * 60;
    let unix_nanos = i128::from(utc_seconds) * NANOS_PER_SECOND + i128::from(fraction_nanos);

    Ok(ParsedTimestamp {
        unix_nanos,
        offset_minutes,
    })
}

fn all_digits(bytes: &[u8]) -> bool {
    bytes.iter().all(u8::is_ascii_digit)
}

fn parse_digits(bytes: &[u8]) -> i32 {
    let mut value = 0i32;
    for &byte in bytes {
        value = value * 10 + i32::from(byte - b'0');
    }
    value
}

fn validate_date(year: i32, month: i32, day: i32) -> Result<(), TimestampError> {
    if !(1..=12).contains(&month) {
        return Err(TimestampError::InvalidDate);
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return Err(TimestampError::InvalidDate),
    };
    if day < 1 || day > max_day {
        return Err(TimestampError::InvalidDate);
    }
    Ok(())
}

/// Días desde 1970-01-01 en el calendario gregoriano proléptico.
fn days_from_civil(year: i64, month: i32, day: i32) -> i64 {
    let month = i64::from(month);
    let day = i64::from(day);
    let year = year - i64::from(month <= 2);
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let shifted_month = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Inverso de [`days_from_civil`]: `(año, mes, día)`.
fn civil_from_days(days: i64) -> (i64, i32, i32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = shifted_month + if shifted_month < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    (year, month as i32, day as i32)
}

/// Formatea nanosegundos Unix como UTC RFC 3339 si el año cabe en 0000..=9999.
pub(crate) fn format_utc_nanos(unix_nanos: i128) -> Option<String> {
    let total_seconds = unix_nanos.div_euclid(NANOS_PER_SECOND);
    let subsecond_nanos = unix_nanos.rem_euclid(NANOS_PER_SECOND) as u32;
    let days = total_seconds.div_euclid(i128::from(SECONDS_PER_DAY));
    let second_of_day = total_seconds.rem_euclid(i128::from(SECONDS_PER_DAY)) as i64;
    let days = i64::try_from(days).ok()?;
    let (year, month, day) = civil_from_days(days);
    if !(0..=9999).contains(&year) {
        return None;
    }
    let hour = second_of_day / 3600;
    let minute = (second_of_day % 3600) / 60;
    let second = second_of_day % 60;
    let mut output = format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}");
    if subsecond_nanos != 0 {
        let mut fraction = format!("{subsecond_nanos:09}");
        while fraction.len() > 3 && fraction.ends_with('0') {
            fraction.pop();
        }
        output.push('.');
        output.push_str(&fraction);
    }
    output.push('Z');
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_and_roundtrip_boundaries() {
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z").unwrap().unix_nanos, 0);
        assert_eq!(
            parse_rfc3339("1969-12-31T23:59:59.999Z")
                .unwrap()
                .unix_nanos,
            -1_000_000
        );
        for value in [
            "1970-01-01T00:00:00Z",
            "2000-02-29T12:34:56.123456789Z",
            "2026-12-28T10:00:00.5+02:00",
            "2026-12-28T10:00:00-05:30",
            "9999-12-31T23:59:59.999999999Z",
            "0000-01-01T00:00:00Z",
        ] {
            let parsed = parse_rfc3339(value).unwrap();
            assert!(format_utc_nanos(parsed.unix_nanos).is_some(), "{value}");
        }
        let parsed = parse_rfc3339("2026-12-28T00:30:00+02:00").unwrap();
        assert_eq!(parsed.to_utc_rfc3339(), "2026-12-27T22:30:00Z");
        assert_eq!(parsed.offset_minutes, 120);
    }

    #[test]
    fn rejects_invalid_forms() {
        assert_eq!(parse_rfc3339(""), Err(TimestampError::Empty));
        assert_eq!(
            parse_rfc3339("2026-12-28T10:00:00"),
            Err(TimestampError::MissingTimezone)
        );
        assert_eq!(
            parse_rfc3339("2026-12-28T10:00:00-00:00"),
            Err(TimestampError::UnknownOffset)
        );
        assert_eq!(
            parse_rfc3339("2026-02-29T10:00:00Z"),
            Err(TimestampError::InvalidDate)
        );
        assert_eq!(
            parse_rfc3339("2024-02-29T24:00:00Z"),
            Err(TimestampError::InvalidTime)
        );
        assert_eq!(
            parse_rfc3339("2026-12-28 10:00:00Z"),
            Err(TimestampError::InvalidFormat)
        );
        assert_eq!(
            parse_rfc3339("2026-12-28T10:00:00+24:00"),
            Err(TimestampError::InvalidOffset)
        );
        assert_eq!(
            parse_rfc3339("2026-12-28T10:00:00.1234567890Z"),
            Err(TimestampError::InvalidFormat)
        );
    }

    #[test]
    fn civil_conversions_are_inverse() {
        for days in [-719_528, -1, 0, 1, 10_957, 20_000, 2_932_896] {
            let (year, month, day) = civil_from_days(days);
            assert_eq!(days_from_civil(year, month, day), days);
        }
    }
}
