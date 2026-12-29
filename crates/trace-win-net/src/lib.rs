//! Verificación acotada de propiedad de un listener TCP IPv4 loopback en
//! Windows mediante la API soportada `GetExtendedTcpTable` de `iphlpapi.dll`.
//!
//! La única finalidad es responder si un puerto TCP IPv4 está escuchando
//! exactamente en `127.0.0.1:<puerto>`, sin wildcard ni filas ambiguas, y si
//! el PID propietario es un proceso vivo concreto. No abre conexiones ni envía
//! datos. El crate aísla la llamada FFI mínima para que `trace-runner` conserve
//! `#![forbid(unsafe_code)]`.
//!
//! La consulta es una fotografía de la tabla TCP: existe una ventana de
//! carrera entre la comprobación y la conexión posterior del cliente. El
//! llamador debe revalidar antes de cada conexión y tratar cualquier error,
//! puerto ausente, wildcard, fila no loopback, ambigüedad, proceso no vivo o
//! identidad no comprobable como fallo cerrado.

use std::fmt;

/// Motivo estático y seguro de rechazo de la comprobación de listener.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenerOwnershipError {
    /// La plataforma actual no ofrece la comprobación Windows requerida.
    UnsupportedPlatform,
    /// Puerto o PID nulos/inválidos.
    InvalidArguments,
    /// La API de Windows devolvió un código distinto de éxito.
    ApiFailure(u32),
    /// La tabla devuelta no tiene el tamaño o estructura esperados.
    InvalidTable,
    /// El PID indicado no corresponde a un proceso vivo verificable.
    ProcessNotAlive,
    /// No hay ninguna fila de listener TCP IPv4 para ese puerto.
    PortNotFound,
    /// El puerto está en wildcard (`0.0.0.0`).
    WildcardListener,
    /// El puerto está escuchando en una dirección distinta de `127.0.0.1`.
    NonLoopbackListener,
    /// Hay más de una fila loopback para el mismo puerto.
    AmbiguousListeners,
    /// El listener pertenece a un PID distinto del proceso hijo esperado.
    ForeignProcess,
}

impl ListenerOwnershipError {
    /// Código ASCII estático para diagnóstico y pruebas.
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnsupportedPlatform => "unsupported_platform",
            Self::InvalidArguments => "invalid_arguments",
            Self::ApiFailure(_) => "api_failure",
            Self::InvalidTable => "invalid_table",
            Self::ProcessNotAlive => "process_not_alive",
            Self::PortNotFound => "port_not_found",
            Self::WildcardListener => "wildcard_listener",
            Self::NonLoopbackListener => "non_loopback_listener",
            Self::AmbiguousListeners => "ambiguous_listeners",
            Self::ForeignProcess => "foreign_process",
        }
    }
}

impl fmt::Display for ListenerOwnershipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for ListenerOwnershipError {}

/// Comprueba que `port` tiene exactamente un listener TCP IPv4 en
/// `127.0.0.1` cuyo PID propietario es `pid`, y que `pid` sigue vivo antes y
/// después de consultar la tabla. Rechaza wildcard, direcciones no loopback,
/// filas ambiguas, puerto ausente, errores de API y procesos no verificables.
pub fn verify_ipv4_loopback_listener_owner(
    port: u16,
    pid: u32,
) -> Result<(), ListenerOwnershipError> {
    if port == 0 || pid == 0 {
        return Err(ListenerOwnershipError::InvalidArguments);
    }
    #[cfg(windows)]
    {
        windows_impl::verify(port, pid)
    }
    #[cfg(not(windows))]
    {
        let _ = (port, pid);
        Err(ListenerOwnershipError::UnsupportedPlatform)
    }
}

/// Valida una fotografía cruda de `MIB_TCPTABLE_OWNER_PID` (filas de
/// `MIB_TCPROW_OWNER_PID`) sin llamar al sistema. Expuesta para pruebas
/// deterministas de tablas inválidas, wildcard, filas ambiguas y PID ajeno.
pub fn validate_ipv4_listener_table(
    table: &[u8],
    port: u16,
    pid: u32,
) -> Result<(), ListenerOwnershipError> {
    if port == 0 || pid == 0 {
        return Err(ListenerOwnershipError::InvalidArguments);
    }
    let count = read_u32(table, 0).ok_or(ListenerOwnershipError::InvalidTable)? as usize;
    let rows_bytes = count
        .checked_mul(ROW_BYTES)
        .ok_or(ListenerOwnershipError::InvalidTable)?;
    let expected = ROW_HEADER_BYTES
        .checked_add(rows_bytes)
        .ok_or(ListenerOwnershipError::InvalidTable)?;
    if table.len() != expected {
        return Err(ListenerOwnershipError::InvalidTable);
    }
    let loopback = u32::from_ne_bytes([127, 0, 0, 1]);
    let mut candidate: Option<u32> = None;
    for index in 0..count {
        let base = ROW_HEADER_BYTES + index * ROW_BYTES;
        let state = read_u32(table, base).ok_or(ListenerOwnershipError::InvalidTable)? as i32;
        let local_addr = read_u32(table, base + 4).ok_or(ListenerOwnershipError::InvalidTable)?;
        let local_port_raw =
            read_u32(table, base + 8).ok_or(ListenerOwnershipError::InvalidTable)?;
        let owning_pid = read_u32(table, base + 20).ok_or(ListenerOwnershipError::InvalidTable)?;
        let local_port = u16::from_be((local_port_raw & 0xffff) as u16);
        if local_port != port {
            continue;
        }
        if local_addr == 0 {
            return Err(ListenerOwnershipError::WildcardListener);
        }
        if local_addr != loopback {
            return Err(ListenerOwnershipError::NonLoopbackListener);
        }
        if state != MIB_TCP_STATE_LISTEN {
            return Err(ListenerOwnershipError::InvalidTable);
        }
        if candidate.is_some() {
            return Err(ListenerOwnershipError::AmbiguousListeners);
        }
        candidate = Some(owning_pid);
    }
    match candidate {
        None => Err(ListenerOwnershipError::PortNotFound),
        Some(owner) if owner == pid => Ok(()),
        Some(_) => Err(ListenerOwnershipError::ForeignProcess),
    }
}

const ROW_HEADER_BYTES: usize = 4;
const ROW_BYTES: usize = 24;
const MIB_TCP_STATE_LISTEN: i32 = 2;

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    let array: [u8; 4] = slice.try_into().ok()?;
    Some(u32::from_ne_bytes(array))
}

#[cfg(windows)]
mod windows_impl {
    use std::ffi::c_void;
    use std::mem::size_of;

    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_INSUFFICIENT_BUFFER, NO_ERROR, STILL_ACTIVE, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
        TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows_sys::Win32::Networking::WinSock::AF_INET;
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE,
    };

    use super::{validate_ipv4_listener_table, ListenerOwnershipError};

    const MAX_TCP_TABLE_BYTES: u32 = 16 * 1024 * 1024;
    /// `GetExtendedTcpTable` añade hasta 8 bytes de relleno cero al final de
    /// la tabla en Windows 10/11 (`used = 4 + n * 24 + 8` observado). Se
    /// normaliza ese relleno antes de aplicar el parser estricto.
    const MAX_TABLE_ZERO_PADDING: usize = 8;

    pub(super) fn verify(port: u16, pid: u32) -> Result<(), ListenerOwnershipError> {
        debug_assert_eq!(
            size_of::<MIB_TCPTABLE_OWNER_PID>(),
            super::ROW_HEADER_BYTES + super::ROW_BYTES
        );
        debug_assert_eq!(size_of::<MIB_TCPROW_OWNER_PID>(), super::ROW_BYTES);
        if !process_alive(pid)? {
            return Err(ListenerOwnershipError::ProcessNotAlive);
        }
        let table = query_table()?;
        let result = validate_ipv4_listener_table(&table, port, pid);
        if !process_alive(pid)? {
            return Err(ListenerOwnershipError::ProcessNotAlive);
        }
        result
    }

    fn process_alive(pid: u32) -> Result<bool, ListenerOwnershipError> {
        let handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        if handle.is_null() {
            let error = unsafe { GetLastError() };
            return Err(ListenerOwnershipError::ApiFailure(error));
        }
        let mut exit_code = 0u32;
        let ok = unsafe { GetExitCodeProcess(handle, &mut exit_code) };
        if ok == 0 {
            let error = unsafe { GetLastError() };
            unsafe {
                CloseHandle(handle);
            }
            return Err(ListenerOwnershipError::ApiFailure(error));
        }
        let wait = unsafe { WaitForSingleObject(handle, 0) };
        unsafe {
            CloseHandle(handle);
        }
        Ok(wait == WAIT_TIMEOUT && exit_code == STILL_ACTIVE as u32)
    }

    fn query_table() -> Result<Vec<u8>, ListenerOwnershipError> {
        let mut size = 0u32;
        let result = unsafe {
            GetExtendedTcpTable(
                std::ptr::null_mut(),
                &mut size,
                0,
                u32::from(AF_INET),
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if result != ERROR_INSUFFICIENT_BUFFER && result != NO_ERROR {
            return Err(ListenerOwnershipError::ApiFailure(result));
        }
        for _ in 0..4 {
            if size == 0 || size > MAX_TCP_TABLE_BYTES {
                return Err(ListenerOwnershipError::InvalidTable);
            }
            let mut buffer = vec![0u8; size as usize];
            let mut used = size;
            let result = unsafe {
                GetExtendedTcpTable(
                    buffer.as_mut_ptr().cast::<c_void>(),
                    &mut used,
                    0,
                    u32::from(AF_INET),
                    TCP_TABLE_OWNER_PID_LISTENER,
                    0,
                )
            };
            if result == NO_ERROR {
                if used == 0 || used > size || used as usize > buffer.len() {
                    return Err(ListenerOwnershipError::InvalidTable);
                }
                let used = used as usize;
                let count = super::read_u32(&buffer[..used], 0)
                    .ok_or(ListenerOwnershipError::InvalidTable)?
                    as usize;
                let expected = count
                    .checked_mul(super::ROW_BYTES)
                    .and_then(|rows| super::ROW_HEADER_BYTES.checked_add(rows))
                    .ok_or(ListenerOwnershipError::InvalidTable)?;
                if expected > used || used - expected > MAX_TABLE_ZERO_PADDING {
                    return Err(ListenerOwnershipError::InvalidTable);
                }
                if buffer[expected..used].iter().any(|&byte| byte != 0) {
                    return Err(ListenerOwnershipError::InvalidTable);
                }
                buffer.truncate(expected);
                return Ok(buffer);
            }
            if result == ERROR_INSUFFICIENT_BUFFER {
                if used <= size || used > MAX_TCP_TABLE_BYTES {
                    return Err(ListenerOwnershipError::InvalidTable);
                }
                size = used;
                continue;
            }
            return Err(ListenerOwnershipError::ApiFailure(result));
        }
        Err(ListenerOwnershipError::ApiFailure(
            ERROR_INSUFFICIENT_BUFFER,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loopback_addr() -> u32 {
        u32::from_ne_bytes([127, 0, 0, 1])
    }

    fn table(rows: &[(i32, u32, u16, u32)]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(rows.len() as u32).to_ne_bytes());
        for &(state, address, port, owner) in rows {
            out.extend_from_slice(&(state as u32).to_ne_bytes());
            out.extend_from_slice(&address.to_ne_bytes());
            let raw_port = u32::from(port.to_be());
            out.extend_from_slice(&raw_port.to_ne_bytes());
            out.extend_from_slice(&0u32.to_ne_bytes());
            out.extend_from_slice(&0u32.to_ne_bytes());
            out.extend_from_slice(&owner.to_ne_bytes());
        }
        out
    }

    #[test]
    fn table_validation_rejects_wildcard_foreign_ambiguous_nonloopback_and_invalid() {
        let port = 4040;
        let pid = 1234;
        assert_eq!(
            validate_ipv4_listener_table(&table(&[(2, loopback_addr(), port, pid)]), port, pid),
            Ok(())
        );
        assert_eq!(
            validate_ipv4_listener_table(&table(&[(2, loopback_addr(), 4041, pid)]), port, pid),
            Err(ListenerOwnershipError::PortNotFound)
        );
        assert_eq!(
            validate_ipv4_listener_table(&table(&[(2, loopback_addr(), port, pid + 1)]), port, pid),
            Err(ListenerOwnershipError::ForeignProcess)
        );
        assert_eq!(
            validate_ipv4_listener_table(&table(&[(2, 0, port, pid)]), port, pid),
            Err(ListenerOwnershipError::WildcardListener)
        );
        assert_eq!(
            validate_ipv4_listener_table(
                &table(&[(2, u32::from_ne_bytes([10, 0, 0, 1]), port, pid)]),
                port,
                pid
            ),
            Err(ListenerOwnershipError::NonLoopbackListener)
        );
        assert_eq!(
            validate_ipv4_listener_table(
                &table(&[
                    (2, loopback_addr(), port, pid),
                    (2, loopback_addr(), port, pid + 1),
                ]),
                port,
                pid
            ),
            Err(ListenerOwnershipError::AmbiguousListeners)
        );
        assert_eq!(
            validate_ipv4_listener_table(&table(&[(8, loopback_addr(), port, pid)]), port, pid),
            Err(ListenerOwnershipError::InvalidTable)
        );
        assert_eq!(
            validate_ipv4_listener_table(&table(&[]), port, pid),
            Err(ListenerOwnershipError::PortNotFound)
        );
        let mut truncated = table(&[(2, loopback_addr(), port, pid)]);
        truncated.pop();
        assert_eq!(
            validate_ipv4_listener_table(&truncated, port, pid),
            Err(ListenerOwnershipError::InvalidTable)
        );
        let mut trailing = table(&[(2, loopback_addr(), port, pid)]);
        trailing.push(0);
        assert_eq!(
            validate_ipv4_listener_table(&trailing, port, pid),
            Err(ListenerOwnershipError::InvalidTable)
        );
        assert_eq!(
            validate_ipv4_listener_table(&table(&[]), 0, pid),
            Err(ListenerOwnershipError::InvalidArguments)
        );
        assert_eq!(
            validate_ipv4_listener_table(&table(&[]), port, 0),
            Err(ListenerOwnershipError::InvalidArguments)
        );
    }

    #[cfg(windows)]
    #[test]
    fn real_windows_loopback_listener_owner_is_verified_and_wildcard_rejected() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("listener loopback");
        let port = listener.local_addr().expect("addr").port();
        let pid = std::process::id();
        assert_eq!(verify_ipv4_loopback_listener_owner(port, pid), Ok(()));
        assert!(matches!(
            verify_ipv4_loopback_listener_owner(port, pid.wrapping_add(299_999)),
            Err(ListenerOwnershipError::ApiFailure(_))
                | Err(ListenerOwnershipError::ProcessNotAlive)
        ));
        assert_eq!(
            verify_ipv4_loopback_listener_owner(port, 0),
            Err(ListenerOwnershipError::InvalidArguments)
        );
        let wildcard =
            std::net::TcpListener::bind(("0.0.0.0", 0)).expect("listener wildcard de prueba");
        let wildcard_port = wildcard.local_addr().expect("addr wildcard").port();
        assert_eq!(
            verify_ipv4_loopback_listener_owner(wildcard_port, pid),
            Err(ListenerOwnershipError::WildcardListener)
        );
        drop(listener);
        assert_eq!(
            verify_ipv4_loopback_listener_owner(port, pid),
            Err(ListenerOwnershipError::PortNotFound)
        );
        assert_eq!(
            ListenerOwnershipError::ForeignProcess.code(),
            "foreign_process"
        );
    }
}
