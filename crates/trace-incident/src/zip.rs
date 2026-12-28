//! Escritor ZIP mínimo, determinista y sin compresión (método STORE).
//!
//! No usa dependencias externas de ZIP. Los nombres deben ser rutas relativas
//! ASCII ya validadas por el llamador. Las fechas DOS se fijan en 1980-01-01
//! para que la misma entrada produzca siempre los mismos bytes.

use std::collections::BTreeMap;

use crate::error::IncidentError;

const LOCAL_FILE_HEADER: u32 = 0x0403_4b50;
const CENTRAL_DIRECTORY_HEADER: u32 = 0x0201_4b50;
const END_OF_CENTRAL_DIRECTORY: u32 = 0x0605_4b50;
const FLAG_UTF8: u16 = 0x0800;
const VERSION_NEEDED: u16 = 20;
const VERSION_MADE_BY: u16 = 20;
const DOS_TIME: u16 = 0;
const DOS_DATE: u16 = 0x0021;
const METHOD_STORE: u16 = 0;

pub(crate) fn build_zip(entries: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, IncidentError> {
    let entry_count = u16::try_from(entries.len()).map_err(|_| IncidentError::ZipLimitExceeded)?;

    let mut local_area: Vec<u8> = Vec::new();
    let mut central_area: Vec<u8> = Vec::new();
    let mut central_entries: Vec<(String, u32, u32, u32, u32)> = Vec::with_capacity(entries.len());

    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        if name_bytes.is_empty() || name_bytes.len() > u16::MAX as usize || !name.is_ascii() {
            return Err(IncidentError::ZipLimitExceeded);
        }
        let name_len =
            u16::try_from(name_bytes.len()).map_err(|_| IncidentError::ZipLimitExceeded)?;
        let size = u32::try_from(data.len()).map_err(|_| IncidentError::ZipLimitExceeded)?;
        let offset =
            u32::try_from(local_area.len()).map_err(|_| IncidentError::ZipLimitExceeded)?;
        let crc = crc32(data);

        local_area.extend_from_slice(&LOCAL_FILE_HEADER.to_le_bytes());
        local_area.extend_from_slice(&VERSION_NEEDED.to_le_bytes());
        local_area.extend_from_slice(&FLAG_UTF8.to_le_bytes());
        local_area.extend_from_slice(&METHOD_STORE.to_le_bytes());
        local_area.extend_from_slice(&DOS_TIME.to_le_bytes());
        local_area.extend_from_slice(&DOS_DATE.to_le_bytes());
        local_area.extend_from_slice(&crc.to_le_bytes());
        local_area.extend_from_slice(&size.to_le_bytes());
        local_area.extend_from_slice(&size.to_le_bytes());
        local_area.extend_from_slice(&name_len.to_le_bytes());
        local_area.extend_from_slice(&0u16.to_le_bytes());
        local_area.extend_from_slice(name_bytes);
        local_area.extend_from_slice(data);

        central_entries.push((name.clone(), crc, size, size, offset));
    }

    let central_offset =
        u32::try_from(local_area.len()).map_err(|_| IncidentError::ZipLimitExceeded)?;
    for (name, crc, compressed_size, uncompressed_size, offset) in &central_entries {
        let name_bytes = name.as_bytes();
        let name_len =
            u16::try_from(name_bytes.len()).map_err(|_| IncidentError::ZipLimitExceeded)?;
        central_area.extend_from_slice(&CENTRAL_DIRECTORY_HEADER.to_le_bytes());
        central_area.extend_from_slice(&VERSION_MADE_BY.to_le_bytes());
        central_area.extend_from_slice(&VERSION_NEEDED.to_le_bytes());
        central_area.extend_from_slice(&FLAG_UTF8.to_le_bytes());
        central_area.extend_from_slice(&METHOD_STORE.to_le_bytes());
        central_area.extend_from_slice(&DOS_TIME.to_le_bytes());
        central_area.extend_from_slice(&DOS_DATE.to_le_bytes());
        central_area.extend_from_slice(&crc.to_le_bytes());
        central_area.extend_from_slice(&compressed_size.to_le_bytes());
        central_area.extend_from_slice(&uncompressed_size.to_le_bytes());
        central_area.extend_from_slice(&name_len.to_le_bytes());
        central_area.extend_from_slice(&0u16.to_le_bytes()); // extra
        central_area.extend_from_slice(&0u16.to_le_bytes()); // comment
        central_area.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central_area.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central_area.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central_area.extend_from_slice(&offset.to_le_bytes());
        central_area.extend_from_slice(name_bytes);
    }

    let central_size =
        u32::try_from(central_area.len()).map_err(|_| IncidentError::ZipLimitExceeded)?;
    let mut output = local_area;
    output.extend_from_slice(&central_area);
    output.extend_from_slice(&END_OF_CENTRAL_DIRECTORY.to_le_bytes());
    output.extend_from_slice(&0u16.to_le_bytes()); // disk number
    output.extend_from_slice(&0u16.to_le_bytes()); // central directory disk
    output.extend_from_slice(&entry_count.to_le_bytes());
    output.extend_from_slice(&entry_count.to_le_bytes());
    output.extend_from_slice(&central_size.to_le_bytes());
    output.extend_from_slice(&central_offset.to_le_bytes());
    output.extend_from_slice(&0u16.to_le_bytes()); // comment length
    if output.len() > u32::MAX as usize {
        return Err(IncidentError::ZipLimitExceeded);
    }
    Ok(output)
}

const fn crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0usize;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            if value & 1 != 0 {
                value = (value >> 1) ^ 0xEDB8_8320;
            } else {
                value >>= 1;
            }
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

const CRC32_TABLE: [u32; 256] = crc32_table();

pub(crate) fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        let index = ((crc ^ u32::from(byte)) & 0xFF) as usize;
        crc = (crc >> 8) ^ CRC32_TABLE[index];
    }
    !crc
}
