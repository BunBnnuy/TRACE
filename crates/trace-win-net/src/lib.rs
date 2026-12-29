//! Verificación acotada de propiedad de un listener TCP IPv4 loopback en
//! Windows mediante la API soportada `GetExtendedTcpTable` de `iphlpapi.dll`.
//!
//! Sus dos finalidades son: responder si un puerto TCP IPv4 está escuchando
//! exactamente en `127.0.0.1:<puerto>`, sin wildcard ni filas ambiguas, y si
//! el PID propietario es un proceso vivo concreto; y comprobar, para una
//! conexión TCP IPv4 loopback ya establecida, que la fila del extremo servidor
//! (tupla inversa `local = peer`, `remote = local`) está en `ESTABLISHED` y
//! pertenece al PID vivo esperado. No abre conexiones ni envía datos. El crate
//! aísla la llamada FFI mínima para que `trace-runner` conserve
//! `#![forbid(unsafe_code)]`.
//!
//! La consulta es una fotografía de la tabla TCP: existe una ventana de
//! carrera entre la comprobación y la conexión o primera escritura posterior.
//! El llamador debe revalidar el listener antes de cada conexión, verificar la
//! conexión establecida antes de escribir datos y tratar cualquier error,
//! ausencia, wildcard, tupla/estado no esperado, ambigüedad, proceso no vivo o
//! identidad no comprobable como fallo cerrado.

use std::fmt;
use std::net::{Ipv4Addr, SocketAddrV4};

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

/// Motivo estático y seguro de rechazo de la comprobación de conexión TCP
/// establecida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionOwnershipError {
    /// La plataforma actual no ofrece la comprobación Windows requerida.
    UnsupportedPlatform,
    /// Tupla inválida, fuera de `127.0.0.1` o PID nulo.
    InvalidArguments,
    /// La API de Windows devolvió un código distinto de éxito.
    ApiFailure(u32),
    /// La tabla devuelta no tiene el tamaño o estructura esperados.
    InvalidTable,
    /// El PID indicado no corresponde a un proceso vivo verificable.
    ProcessNotAlive,
    /// No existe una fila con la tupla inversa del extremo servidor.
    ConnectionNotFound,
    /// Hay más de una fila para la misma tupla TCP.
    AmbiguousConnections,
    /// La fila existe pero no está en estado `ESTABLISHED`.
    InvalidState,
    /// La conexión establecida pertenece a un PID distinto del esperado.
    ForeignProcess,
}

impl ConnectionOwnershipError {
    /// Código ASCII estático para diagnóstico y pruebas.
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnsupportedPlatform => "unsupported_platform",
            Self::InvalidArguments => "invalid_arguments",
            Self::ApiFailure(_) => "api_failure",
            Self::InvalidTable => "invalid_table",
            Self::ProcessNotAlive => "process_not_alive",
            Self::ConnectionNotFound => "connection_not_found",
            Self::AmbiguousConnections => "ambiguous_connections",
            Self::InvalidState => "invalid_state",
            Self::ForeignProcess => "foreign_process",
        }
    }
}

impl fmt::Display for ConnectionOwnershipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for ConnectionOwnershipError {}

/// Comprueba que la conexión TCP IPv4 loopback ya establecida desde
/// `client_local` hacia `client_peer` tiene su extremo servidor (tupla inversa
/// `local = client_peer`, `remote = client_local`) en estado `ESTABLISHED`,
/// pertenece a `pid` y que `pid` sigue vivo antes y después de consultar la
/// tabla. Solo acepta ambos extremos en `127.0.0.1` con puertos no nulos.
pub fn verify_ipv4_loopback_connection_peer_owner(
    client_local: SocketAddrV4,
    client_peer: SocketAddrV4,
    pid: u32,
) -> Result<(), ConnectionOwnershipError> {
    validate_connection_tuple(client_local, client_peer, pid)?;
    #[cfg(windows)]
    {
        windows_impl::verify_connection(client_local, client_peer, pid)
    }
    #[cfg(not(windows))]
    {
        let _ = (client_local, client_peer, pid);
        Err(ConnectionOwnershipError::UnsupportedPlatform)
    }
}

fn validate_connection_tuple(
    client_local: SocketAddrV4,
    client_peer: SocketAddrV4,
    pid: u32,
) -> Result<(), ConnectionOwnershipError> {
    if pid == 0
        || client_local.port() == 0
        || client_peer.port() == 0
        || *client_local.ip() != Ipv4Addr::LOCALHOST
        || *client_peer.ip() != Ipv4Addr::LOCALHOST
    {
        return Err(ConnectionOwnershipError::InvalidArguments);
    }
    Ok(())
}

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
    let rows = parse_table(table).map_err(|_| ListenerOwnershipError::InvalidTable)?;
    let loopback = u32::from_ne_bytes([127, 0, 0, 1]);
    let mut candidate: Option<u32> = None;
    for row in rows {
        if row.local_port != port {
            continue;
        }
        if row.local_addr == 0 {
            return Err(ListenerOwnershipError::WildcardListener);
        }
        if row.local_addr != loopback {
            return Err(ListenerOwnershipError::NonLoopbackListener);
        }
        if row.state != MIB_TCP_STATE_LISTEN {
            return Err(ListenerOwnershipError::InvalidTable);
        }
        if candidate.is_some() {
            return Err(ListenerOwnershipError::AmbiguousListeners);
        }
        candidate = Some(row.owning_pid);
    }
    match candidate {
        None => Err(ListenerOwnershipError::PortNotFound),
        Some(owner) if owner == pid => Ok(()),
        Some(_) => Err(ListenerOwnershipError::ForeignProcess),
    }
}

/// Valida una fotografía cruda de `MIB_TCPTABLE_OWNER_PID` para una conexión
/// TCP IPv4 loopback ya establecida. Expuesta para pruebas deterministas de
/// tupla inversa, estado, ambigüedad, PID ajeno y tablas inválidas.
pub fn validate_ipv4_connection_table(
    table: &[u8],
    client_local: SocketAddrV4,
    client_peer: SocketAddrV4,
    pid: u32,
) -> Result<(), ConnectionOwnershipError> {
    validate_connection_tuple(client_local, client_peer, pid)?;
    let rows = parse_table(table).map_err(|_| ConnectionOwnershipError::InvalidTable)?;
    let server_addr = u32::from_ne_bytes(client_peer.ip().octets());
    let server_port = client_peer.port();
    let client_addr = u32::from_ne_bytes(client_local.ip().octets());
    let client_port = client_local.port();
    let mut matched: Option<TcpRow> = None;
    for row in rows {
        if row.local_addr == server_addr
            && row.local_port == server_port
            && row.remote_addr == client_addr
            && row.remote_port == client_port
        {
            if matched.is_some() {
                return Err(ConnectionOwnershipError::AmbiguousConnections);
            }
            matched = Some(row);
        }
    }
    let row = matched.ok_or(ConnectionOwnershipError::ConnectionNotFound)?;
    if row.state != MIB_TCP_STATE_ESTAB {
        return Err(ConnectionOwnershipError::InvalidState);
    }
    if row.owning_pid != pid {
        return Err(ConnectionOwnershipError::ForeignProcess);
    }
    Ok(())
}

const ROW_HEADER_BYTES: usize = 4;
const ROW_BYTES: usize = 24;
const MIB_TCP_STATE_LISTEN: i32 = 2;
const MIB_TCP_STATE_ESTAB: i32 = 5;

#[derive(Clone, Copy)]
struct TcpRow {
    state: i32,
    local_addr: u32,
    local_port: u16,
    remote_addr: u32,
    remote_port: u16,
    owning_pid: u32,
}

fn parse_table(table: &[u8]) -> Result<Vec<TcpRow>, ()> {
    let count = read_u32(table, 0).ok_or(())? as usize;
    let rows_bytes = count.checked_mul(ROW_BYTES).ok_or(())?;
    let expected = ROW_HEADER_BYTES.checked_add(rows_bytes).ok_or(())?;
    if table.len() != expected {
        return Err(());
    }
    let mut rows = Vec::with_capacity(count);
    for index in 0..count {
        let base = ROW_HEADER_BYTES + index * ROW_BYTES;
        let local_port_raw = read_u32(table, base + 8).ok_or(())?;
        let remote_port_raw = read_u32(table, base + 16).ok_or(())?;
        rows.push(TcpRow {
            state: read_u32(table, base).ok_or(())? as i32,
            local_addr: read_u32(table, base + 4).ok_or(())?,
            local_port: u16::from_be((local_port_raw & 0xffff) as u16),
            remote_addr: read_u32(table, base + 12).ok_or(())?,
            remote_port: u16::from_be((remote_port_raw & 0xffff) as u16),
            owning_pid: read_u32(table, base + 20).ok_or(())?,
        });
    }
    Ok(rows)
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    let array: [u8; 4] = slice.try_into().ok()?;
    Some(u32::from_ne_bytes(array))
}

#[cfg(windows)]
mod windows_impl {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::net::SocketAddrV4;

    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_INSUFFICIENT_BUFFER, NO_ERROR, STILL_ACTIVE, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_CLASS,
        TCP_TABLE_OWNER_PID_ALL, TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows_sys::Win32::Networking::WinSock::AF_INET;
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE,
    };

    use super::{
        validate_ipv4_connection_table, validate_ipv4_listener_table, ConnectionOwnershipError,
        ListenerOwnershipError,
    };

    const MAX_TCP_TABLE_BYTES: u32 = 16 * 1024 * 1024;
    /// `GetExtendedTcpTable` añade hasta 8 bytes de relleno cero al final de
    /// la tabla en Windows 10/11 (`used = 4 + n * 24 + 8` observado). Se
    /// normaliza ese relleno antes de aplicar el parser estricto.
    const MAX_TABLE_ZERO_PADDING: usize = 8;

    enum QueryError {
        ApiFailure(u32),
        InvalidTable,
    }

    impl QueryError {
        fn into_listener(self) -> ListenerOwnershipError {
            match self {
                Self::ApiFailure(code) => ListenerOwnershipError::ApiFailure(code),
                Self::InvalidTable => ListenerOwnershipError::InvalidTable,
            }
        }

        fn into_connection(self) -> ConnectionOwnershipError {
            match self {
                Self::ApiFailure(code) => ConnectionOwnershipError::ApiFailure(code),
                Self::InvalidTable => ConnectionOwnershipError::InvalidTable,
            }
        }
    }

    pub(super) fn verify(port: u16, pid: u32) -> Result<(), ListenerOwnershipError> {
        debug_assert_eq!(
            size_of::<MIB_TCPTABLE_OWNER_PID>(),
            super::ROW_HEADER_BYTES + super::ROW_BYTES
        );
        debug_assert_eq!(size_of::<MIB_TCPROW_OWNER_PID>(), super::ROW_BYTES);
        if !process_alive(pid).map_err(ListenerOwnershipError::ApiFailure)? {
            return Err(ListenerOwnershipError::ProcessNotAlive);
        }
        let table = query_table(TCP_TABLE_OWNER_PID_LISTENER).map_err(QueryError::into_listener)?;
        let result = validate_ipv4_listener_table(&table, port, pid);
        if !process_alive(pid).map_err(ListenerOwnershipError::ApiFailure)? {
            return Err(ListenerOwnershipError::ProcessNotAlive);
        }
        result
    }

    pub(super) fn verify_connection(
        client_local: SocketAddrV4,
        client_peer: SocketAddrV4,
        pid: u32,
    ) -> Result<(), ConnectionOwnershipError> {
        if !process_alive(pid).map_err(ConnectionOwnershipError::ApiFailure)? {
            return Err(ConnectionOwnershipError::ProcessNotAlive);
        }
        let table = query_table(TCP_TABLE_OWNER_PID_ALL).map_err(QueryError::into_connection)?;
        let result = validate_ipv4_connection_table(&table, client_local, client_peer, pid);
        if !process_alive(pid).map_err(ConnectionOwnershipError::ApiFailure)? {
            return Err(ConnectionOwnershipError::ProcessNotAlive);
        }
        result
    }

    fn process_alive(pid: u32) -> Result<bool, u32> {
        let handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        if handle.is_null() {
            let error = unsafe { GetLastError() };
            return Err(error);
        }
        let mut exit_code = 0u32;
        let ok = unsafe { GetExitCodeProcess(handle, &mut exit_code) };
        if ok == 0 {
            let error = unsafe { GetLastError() };
            unsafe {
                CloseHandle(handle);
            }
            return Err(error);
        }
        let wait = unsafe { WaitForSingleObject(handle, 0) };
        unsafe {
            CloseHandle(handle);
        }
        Ok(wait == WAIT_TIMEOUT && exit_code == STILL_ACTIVE as u32)
    }

    fn query_table(table_class: TCP_TABLE_CLASS) -> Result<Vec<u8>, QueryError> {
        let mut size = 0u32;
        let result = unsafe {
            GetExtendedTcpTable(
                std::ptr::null_mut(),
                &mut size,
                0,
                u32::from(AF_INET),
                table_class,
                0,
            )
        };
        if result != ERROR_INSUFFICIENT_BUFFER && result != NO_ERROR {
            return Err(QueryError::ApiFailure(result));
        }
        for _ in 0..4 {
            if size == 0 || size > MAX_TCP_TABLE_BYTES {
                return Err(QueryError::InvalidTable);
            }
            let mut buffer = vec![0u8; size as usize];
            let mut used = size;
            let result = unsafe {
                GetExtendedTcpTable(
                    buffer.as_mut_ptr().cast::<c_void>(),
                    &mut used,
                    0,
                    u32::from(AF_INET),
                    table_class,
                    0,
                )
            };
            if result == NO_ERROR {
                if used == 0 || used > size || used as usize > buffer.len() {
                    return Err(QueryError::InvalidTable);
                }
                let used = used as usize;
                let count =
                    super::read_u32(&buffer[..used], 0).ok_or(QueryError::InvalidTable)? as usize;
                let expected = count
                    .checked_mul(super::ROW_BYTES)
                    .and_then(|rows| super::ROW_HEADER_BYTES.checked_add(rows))
                    .ok_or(QueryError::InvalidTable)?;
                if expected > used || used - expected > MAX_TABLE_ZERO_PADDING {
                    return Err(QueryError::InvalidTable);
                }
                if buffer[expected..used].iter().any(|&byte| byte != 0) {
                    return Err(QueryError::InvalidTable);
                }
                buffer.truncate(expected);
                return Ok(buffer);
            }
            if result == ERROR_INSUFFICIENT_BUFFER {
                if used <= size || used > MAX_TCP_TABLE_BYTES {
                    return Err(QueryError::InvalidTable);
                }
                size = used;
                continue;
            }
            return Err(QueryError::ApiFailure(result));
        }
        Err(QueryError::ApiFailure(ERROR_INSUFFICIENT_BUFFER))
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

    fn connection_table(rows: &[(i32, u32, u16, u32, u16, u32)]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(rows.len() as u32).to_ne_bytes());
        for &(state, local_addr, local_port, remote_addr, remote_port, owner) in rows {
            out.extend_from_slice(&(state as u32).to_ne_bytes());
            out.extend_from_slice(&local_addr.to_ne_bytes());
            out.extend_from_slice(&u32::from(local_port.to_be()).to_ne_bytes());
            out.extend_from_slice(&remote_addr.to_ne_bytes());
            out.extend_from_slice(&u32::from(remote_port.to_be()).to_ne_bytes());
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

    #[test]
    fn connection_table_requires_unique_established_reverse_tuple_and_owner() {
        let local = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 51_000);
        let peer = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 4040);
        let loopback = loopback_addr();
        let pid = 1234;
        let server_row = (5, loopback, peer.port(), loopback, local.port(), pid);
        assert_eq!(
            validate_ipv4_connection_table(&connection_table(&[server_row]), local, peer, pid),
            Ok(())
        );
        let client_row = (5, loopback, local.port(), loopback, peer.port(), pid);
        assert_eq!(
            validate_ipv4_connection_table(&connection_table(&[client_row]), local, peer, pid),
            Err(ConnectionOwnershipError::ConnectionNotFound)
        );
        let foreign_row = (5, loopback, peer.port(), loopback, local.port(), pid + 1);
        assert_eq!(
            validate_ipv4_connection_table(&connection_table(&[foreign_row]), local, peer, pid),
            Err(ConnectionOwnershipError::ForeignProcess)
        );
        let time_wait_row = (11, loopback, peer.port(), loopback, local.port(), pid);
        assert_eq!(
            validate_ipv4_connection_table(&connection_table(&[time_wait_row]), local, peer, pid),
            Err(ConnectionOwnershipError::InvalidState)
        );
        assert_eq!(
            validate_ipv4_connection_table(
                &connection_table(&[server_row, server_row]),
                local,
                peer,
                pid
            ),
            Err(ConnectionOwnershipError::AmbiguousConnections)
        );
        assert_eq!(
            validate_ipv4_connection_table(&connection_table(&[]), local, peer, pid),
            Err(ConnectionOwnershipError::ConnectionNotFound)
        );
        let mut truncated = connection_table(&[server_row]);
        truncated.pop();
        assert_eq!(
            validate_ipv4_connection_table(&truncated, local, peer, pid),
            Err(ConnectionOwnershipError::InvalidTable)
        );
        let mut trailing = connection_table(&[server_row]);
        trailing.push(0);
        assert_eq!(
            validate_ipv4_connection_table(&trailing, local, peer, pid),
            Err(ConnectionOwnershipError::InvalidTable)
        );
        let other_loopback = SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 2), local.port());
        assert_eq!(
            validate_ipv4_connection_table(
                &connection_table(&[server_row]),
                other_loopback,
                peer,
                pid
            ),
            Err(ConnectionOwnershipError::InvalidArguments)
        );
        let zero_port = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
        assert_eq!(
            validate_ipv4_connection_table(&connection_table(&[server_row]), local, zero_port, pid),
            Err(ConnectionOwnershipError::InvalidArguments)
        );
        assert_eq!(
            validate_ipv4_connection_table(&connection_table(&[server_row]), local, peer, 0),
            Err(ConnectionOwnershipError::InvalidArguments)
        );
        assert_eq!(
            ConnectionOwnershipError::ForeignProcess.code(),
            "foreign_process"
        );
    }

    #[cfg(windows)]
    #[test]
    fn real_windows_established_connection_peer_owner_is_verified_and_foreign_rejected() {
        use std::net::{TcpListener, TcpStream};

        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listener loopback");
        let port = listener.local_addr().expect("addr").port();
        let client = TcpStream::connect(("127.0.0.1", port)).expect("cliente loopback");
        let (server_stream, _) = listener.accept().expect("aceptar conexión loopback");
        let local = match client.local_addr().expect("local") {
            std::net::SocketAddr::V4(addr) => addr,
            std::net::SocketAddr::V6(_) => panic!("se esperaba IPv4 local"),
        };
        let peer = match client.peer_addr().expect("peer") {
            std::net::SocketAddr::V4(addr) => addr,
            std::net::SocketAddr::V6(_) => panic!("se esperaba IPv4 remoto"),
        };
        let pid = std::process::id();
        assert_eq!(
            verify_ipv4_loopback_connection_peer_owner(local, peer, pid),
            Ok(())
        );
        assert!(matches!(
            verify_ipv4_loopback_connection_peer_owner(local, peer, pid.wrapping_add(299_999)),
            Err(ConnectionOwnershipError::ApiFailure(_))
                | Err(ConnectionOwnershipError::ProcessNotAlive)
        ));
        assert_eq!(
            verify_ipv4_loopback_connection_peer_owner(local, peer, 0),
            Err(ConnectionOwnershipError::InvalidArguments)
        );
        let non_loopback = SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 2), local.port());
        assert_eq!(
            verify_ipv4_loopback_connection_peer_owner(non_loopback, peer, pid),
            Err(ConnectionOwnershipError::InvalidArguments)
        );
        drop(client);
        drop(server_stream);
        assert!(verify_ipv4_loopback_connection_peer_owner(local, peer, pid).is_err());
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
