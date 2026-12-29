//! Transporte loopback experimental para el supervisor OpenCode que verifica
//! la propiedad del extremo servidor de la conexión TCP ya establecida antes
//! de permitir la primera escritura HTTP.
//!
//! Usa el cliente HTTP/1 de `hyper` 1.13.1 y `tokio` (ya presentes en el
//! grafo de dependencias de `reqwest`) para serializar y parsear HTTP, sin
//! parser artesanal. El conector TCP es propio: conecta a `127.0.0.1:<puerto>`
//! y, antes de entregar el socket a `hyper`, consulta la tabla TCP de Windows y
//! exige que la tupla inversa de la conexión establecida pertenezca al PID
//! esperado y que ese proceso siga vivo. Si la verificación falla, el socket se
//! cierra sin escribir cabeceras, autenticación ni evidencias.
//!
//! Este módulo solo se compila en pruebas (`#[cfg(test)]`); el supervisor sigue
//! deshabilitado en producción. No usa proxies, TLS, redirecciones ni pool
//! persistente: cada envío abre y cierra su propia conexión HTTP/1 acotada.

use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::task::Poll;
use std::time::Instant;

use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::body::Bytes;
use hyper::client::conn::http1;
use hyper::header;
use hyper::{Method, Request};
use hyper_util::rt::TokioIo;

use crate::error::RunnerError;
use crate::opencode_flow::{OpenCodeHttpRequest, OpenCodeHttpResponse, OpenCodeHttpTransport};
use crate::process::CancellationToken;

pub(crate) type ConnectionVerifier = fn(SocketAddrV4, SocketAddrV4, u32) -> Result<(), RunnerError>;

pub(crate) struct PreWriteVerifiedTransport {
    runtime: tokio::runtime::Runtime,
    port: u16,
    pid: u32,
    verify_connection: ConnectionVerifier,
}

impl PreWriteVerifiedTransport {
    pub(crate) fn new(
        port: u16,
        pid: u32,
        verify_connection: ConnectionVerifier,
    ) -> Result<Self, RunnerError> {
        if port == 0 || pid == 0 {
            return Err(connection_error("connection_identity"));
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()
            .map_err(|_| RunnerError::OpenCodeFlowTransportFailed)?;
        Ok(Self {
            runtime,
            port,
            pid,
            verify_connection,
        })
    }
}

impl OpenCodeHttpTransport for PreWriteVerifiedTransport {
    fn send(
        &mut self,
        request: OpenCodeHttpRequest,
        cancel: &CancellationToken,
    ) -> Result<OpenCodeHttpResponse, RunnerError> {
        if cancel.is_cancelled() {
            return Err(RunnerError::OpenCodeFlowCancelled);
        }
        let method = match request.method() {
            "GET" => Method::GET,
            "POST" => Method::POST,
            "DELETE" => Method::DELETE,
            _ => {
                return Err(RunnerError::OpenCodeFlowInvalid { reason: "method" });
            }
        };
        let expected_prefix = format!("http://127.0.0.1:{}", self.port);
        let path = request
            .url()
            .strip_prefix(&expected_prefix)
            .filter(|path| valid_api_path(path))
            .ok_or(RunnerError::OpenCodeFlowInvalid {
                reason: "destination",
            })?
            .to_owned();
        let timeout = request.timeout();
        let max_response_bytes = request.max_response_bytes();
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or(RunnerError::OpenCodeFlowTransportFailed)?;

        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(RunnerError::OpenCodeFlowTimedOut);
        }
        let destination = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.port));
        let std_stream =
            std::net::TcpStream::connect_timeout(&destination, remaining).map_err(|error| {
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) {
                    RunnerError::OpenCodeFlowTimedOut
                } else {
                    RunnerError::OpenCodeFlowTransportFailed
                }
            })?;

        let local = std_stream
            .local_addr()
            .map_err(|_| connection_error("connection_identity"))?;
        let peer = std_stream
            .peer_addr()
            .map_err(|_| connection_error("connection_identity"))?;
        let (SocketAddr::V4(local), SocketAddr::V4(peer)) = (local, peer) else {
            return Err(connection_error("connection_owner"));
        };
        if local.ip() != &Ipv4Addr::LOCALHOST
            || peer.ip() != &Ipv4Addr::LOCALHOST
            || local.port() == 0
            || peer.port() != self.port
        {
            return Err(connection_error("connection_owner"));
        }
        // Verificación de la conexión TCP ya establecida antes de entregarla a
        // hyper: ninguna cabecera, auth ni cuerpo puede escribirse si falla.
        (self.verify_connection)(local, peer, self.pid)?;

        if cancel.is_cancelled() {
            return Err(RunnerError::OpenCodeFlowCancelled);
        }
        let request = build_request(self.port, method, &path, request)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(RunnerError::OpenCodeFlowTimedOut);
        }
        if cancel.is_cancelled() {
            return Err(RunnerError::OpenCodeFlowCancelled);
        }
        std_stream
            .set_nonblocking(true)
            .map_err(|_| RunnerError::OpenCodeFlowTransportFailed)?;
        self.runtime.block_on(async move {
            let exchange = async move {
                let stream = tokio::net::TcpStream::from_std(std_stream)
                    .map_err(|_| RunnerError::OpenCodeFlowTransportFailed)?;
                exchange_http(stream, request, max_response_bytes).await
            };
            match tokio::time::timeout(remaining, exchange).await {
                Ok(result) => result,
                Err(_) => Err(RunnerError::OpenCodeFlowTimedOut),
            }
        })
    }
}

fn build_request(
    port: u16,
    method: Method,
    path: &str,
    request: OpenCodeHttpRequest,
) -> Result<Request<Full<Bytes>>, RunnerError> {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, format!("127.0.0.1:{port}"));
    for (name, value) in request.headers() {
        builder = builder.header(name, value);
    }
    let body = Full::new(Bytes::from(request.into_body()));
    builder
        .body(body)
        .map_err(|_| RunnerError::OpenCodeFlowTransportFailed)
}

async fn exchange_http(
    stream: tokio::net::TcpStream,
    request: Request<Full<Bytes>>,
    max_response_bytes: usize,
) -> Result<OpenCodeHttpResponse, RunnerError> {
    let io = TokioIo::new(stream);
    let mut builder = http1::Builder::new();
    builder.writev(false);
    let (mut sender, connection) = builder
        .handshake::<_, Full<Bytes>>(io)
        .await
        .map_err(|_| RunnerError::OpenCodeFlowTransportFailed)?;
    let operation = async {
        sender
            .ready()
            .await
            .map_err(|_| RunnerError::OpenCodeFlowTransportFailed)?;
        let response = sender
            .send_request(request)
            .await
            .map_err(|_| RunnerError::OpenCodeFlowTransportFailed)?;
        let status = response.status().as_u16();
        let mut body = Limited::new(response.into_body(), max_response_bytes);
        let mut bytes = Vec::new();
        while let Some(frame) = body.frame().await {
            match frame {
                Ok(frame) => {
                    if let Ok(data) = frame.into_data() {
                        bytes.extend_from_slice(&data);
                    }
                }
                Err(error) => {
                    if error.downcast_ref::<LengthLimitError>().is_some() {
                        return Err(RunnerError::ResponseTooLarge {
                            max: max_response_bytes,
                        });
                    }
                    return Err(RunnerError::OpenCodeFlowTransportFailed);
                }
            }
        }
        Ok(OpenCodeHttpResponse::new(status, bytes))
    };
    let mut operation = Box::pin(operation);
    let mut connection = Box::pin(connection);
    std::future::poll_fn(|cx| {
        if let Poll::Ready(result) = operation.as_mut().poll(cx) {
            return Poll::Ready(result);
        }
        match connection.as_mut().poll(cx) {
            Poll::Ready(Ok(())) => match operation.as_mut().poll(cx) {
                Poll::Ready(result) => Poll::Ready(result),
                Poll::Pending => Poll::Ready(Err(RunnerError::OpenCodeFlowTransportFailed)),
            },
            Poll::Ready(Err(_)) => Poll::Ready(Err(RunnerError::OpenCodeFlowTransportFailed)),
            Poll::Pending => Poll::Pending,
        }
    })
    .await
}

fn valid_api_path(path: &str) -> bool {
    path.starts_with("/api/")
        && !path.contains("//")
        && !path.contains("..")
        && path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'_' | b'-'))
}

fn connection_error(reason: &'static str) -> RunnerError {
    RunnerError::OpenCodeSupervisorInvalid { reason }
}
