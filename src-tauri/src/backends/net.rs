//! Conexiones TCP, con o sin TLS, para IMAP, POP3 y SMTP.
//!
//! TLS con rustls: los certificados raíz del sistema (incluidas las CA de la empresa) más los de
//! Mozilla. Con «Verificar el certificado SSL» desactivado se acepta cualquier certificado, como en
//! las cuentas de Exchange con certificado autofirmado.
use std::fmt;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};
use std::time::Duration;

use anyhow::{anyhow, Result};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// Seguridad de la conexión: TLS desde el principio, STARTTLS o sin cifrar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Security {
    Tls,
    StartTls,
    None,
}

impl Security {
    pub fn parse(s: &str) -> Self {
        match s {
            "starttls" => Security::StartTls,
            "none" => Security::None,
            _ => Security::Tls,
        }
    }
}

pub enum Stream {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}

impl fmt::Debug for Stream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Stream::Plain(_) => "Stream::Plain",
            Stream::Tls(_) => "Stream::Tls",
        })
    }
}

impl AsyncRead for Stream {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Stream {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_flush(cx),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
        }
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }
}

#[allow(deprecated)] // ring basta: el correo no necesita cifrado poscuántico
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn tls_config(verify: bool) -> Arc<ClientConfig> {
    static STRICT: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    static LOOSE: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    let cell = if verify { &STRICT } else { &LOOSE };
    cell.get_or_init(|| {
        let builder = ClientConfig::builder_with_provider(provider()).with_safe_default_protocol_versions().expect("TLS");
        let cfg = if verify {
            let mut roots = RootCertStore::empty();
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            for c in rustls_native_certs::load_native_certs().certs {
                let _ = roots.add(c);
            }
            builder.with_root_certificates(roots).with_no_client_auth()
        } else {
            builder.dangerous().with_custom_certificate_verifier(Arc::new(AcceptAll(provider()))).with_no_client_auth()
        };
        Arc::new(cfg)
    })
    .clone()
}

/// Acepta cualquier certificado (solo si el usuario desactiva la verificación).
#[derive(Debug)]
struct AcceptAll(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for AcceptAll {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }
    fn verify_tls13_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

fn tls_err(host: &str, e: std::io::Error) -> anyhow::Error {
    let d = format!("{e:?}").to_lowercase();
    if d.contains("certificate") || d.contains("unknownissuer") {
        anyhow!(
            "El certificado de {host} no es de confianza. Si el servidor usa un certificado autofirmado, \
             desactive «Verificar el certificado SSL» en la cuenta."
        )
    } else {
        anyhow!("No se pudo establecer la conexión cifrada con {host}: {e}. Compruebe el puerto y el tipo de seguridad.")
    }
}

/// Conecta con `host:port`; con `Security::Tls`, ya cifrado.
pub async fn connect(host: &str, port: u16, security: Security, verify: bool) -> Result<Stream> {
    let tcp = match tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect((host, port))).await {
        Err(_) => return Err(anyhow!("{host}:{port} no responde (tiempo de espera agotado). Trabajando sin conexión.")),
        Ok(Err(e)) => {
            let d = e.to_string().to_lowercase();
            return Err(if d.contains("lookup") || d.contains("no such host") || d.contains("11001") || d.contains("name") {
                anyhow!("No se encuentra el servidor {host}. Compruebe el nombre o la conexión de red. Trabajando sin conexión.")
            } else {
                anyhow!("No se puede conectar con {host}:{port} ({e}). Trabajando sin conexión.")
            });
        }
        Ok(Ok(s)) => s,
    };
    let _ = tcp.set_nodelay(true);
    let s = Stream::Plain(tcp);
    if security == Security::Tls {
        upgrade(s, host, verify).await
    } else {
        Ok(s)
    }
}

/// Cifra una conexión abierta (tras STARTTLS / STLS).
pub async fn upgrade(s: Stream, host: &str, verify: bool) -> Result<Stream> {
    let Stream::Plain(tcp) = s else { return Ok(s) };
    let name = ServerName::try_from(host.to_string()).map_err(|_| anyhow!("Nombre de servidor no válido: {host}"))?;
    let tls = tokio::time::timeout(CONNECT_TIMEOUT, TlsConnector::from(tls_config(verify)).connect(name, tcp))
        .await
        .map_err(|_| anyhow!("{host} no responde al iniciar la conexión cifrada."))?
        .map_err(|e| tls_err(host, e))?;
    Ok(Stream::Tls(Box::new(tls)))
}
