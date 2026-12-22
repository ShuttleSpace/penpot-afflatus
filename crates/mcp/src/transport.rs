//! Authenticated stdio and loopback-only TCP transports.
//! The token is supplied by the host process environment and never logged.
use crate::auth::TransportAuth;
use crate::server::McpServer;
use di_application::RightsPort;
use rmcp::service::ServiceExt;
use rmcp::transport::async_rw::AsyncRwTransport;
use rmcp::RoleServer;
use std::io;
use tokio::io::{self as tokio_io, AsyncRead, AsyncWrite};
use tokio::net::TcpListener;

/// Serve one stdio client. The host must set `DI_MCP_TOKEN` in the child env.
pub async fn serve_stdio<S, E>(
    server: McpServer<S, E>,
    auth: TransportAuth,
    token: &str,
) -> Result<(), io::Error>
where
    S: RightsPort + 'static,
    E: crate::ToolExecutor + 'static,
{
    auth.authenticate(token, true).map_err(io::Error::other)?;
    let transport =
        AsyncRwTransport::<RoleServer, _, _>::new_server(tokio_io::stdin(), tokio_io::stdout());
    let running = server.serve(transport).await.map_err(io::Error::other)?;
    running.waiting().await.map_err(io::Error::other)?;
    Ok(())
}

/// Bind a loopback-only TCP listener and serve one authenticated client.
pub async fn serve_loopback<S, E>(
    server: McpServer<S, E>,
    auth: TransportAuth,
    token: &str,
    port: u16,
) -> Result<(), io::Error>
where
    S: RightsPort + 'static,
    E: crate::ToolExecutor + 'static,
{
    auth.authenticate(token, true).map_err(io::Error::other)?;
    let listener = TcpListener::bind(("127.0.0.1", port)).await?;
    let (stream, peer) = listener.accept().await?;
    if !peer.ip().is_loopback() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "non-loopback peer",
        ));
    }
    serve_stream(server, auth, token, stream).await
}

async fn serve_stream<S, E, T>(
    server: McpServer<S, E>,
    auth: TransportAuth,
    token: &str,
    stream: T,
) -> Result<(), io::Error>
where
    S: RightsPort + 'static,
    E: crate::ToolExecutor + 'static,
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    auth.authenticate(token, true).map_err(io::Error::other)?;
    let (read, write) = tokio_io::split(stream);
    let transport = AsyncRwTransport::<RoleServer, _, _>::new_server(read, write);
    let running = server.serve(transport).await.map_err(io::Error::other)?;
    running.waiting().await.map_err(io::Error::other)?;
    Ok(())
}
