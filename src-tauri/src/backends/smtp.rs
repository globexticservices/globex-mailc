//! Envío por SMTP (cuentas IMAP y POP3): STARTTLS o TLS directo, AUTH PLAIN o LOGIN.
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use base64::Engine;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::net::{self, Security, Stream};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const STEP: Duration = Duration::from_secs(60);

pub struct SmtpServer<'a> {
    pub host: &'a str,
    pub port: u16,
    pub security: Security,
    pub verify: bool,
    pub username: &'a str,
    pub password: &'a str,
    /// `password` es un token de acceso de Google (AUTH XOAUTH2)
    pub xoauth2: bool,
}

struct Conn {
    io: BufReader<Stream>,
    host: String,
}

impl Conn {
    /// Lee una respuesta (varias líneas «250-…» hasta la «250 …»).
    async fn reply(&mut self) -> Result<(u16, String)> {
        let mut text = String::new();
        loop {
            let mut line = String::new();
            let n = tokio::time::timeout(STEP, self.io.read_line(&mut line))
                .await
                .map_err(|_| anyhow!("El servidor de correo saliente {} no responde.", self.host))??;
            if n == 0 {
                bail!("El servidor de correo saliente {} cerró la conexión.", self.host);
            }
            let code: u16 = line.get(..3).and_then(|c| c.parse().ok()).ok_or_else(|| anyhow!("Respuesta SMTP no válida: {line}"))?;
            text.push_str(line.get(4..).unwrap_or("").trim_end());
            text.push('\n');
            if line.as_bytes().get(3) != Some(&b'-') {
                return Ok((code, text));
            }
        }
    }

    async fn cmd(&mut self, line: &str, ok: &[u16]) -> Result<String> {
        self.io.get_mut().write_all(format!("{line}\r\n").as_bytes()).await?;
        self.io.get_mut().flush().await?;
        let (code, text) = self.reply().await?;
        if !ok.contains(&code) {
            let shown = if line.starts_with("AUTH") || !line.is_ascii() || line.len() > 60 { "AUTH" } else { line };
            bail!("El servidor de correo saliente rechazó «{shown}»: {code} {}", text.trim());
        }
        Ok(text)
    }
}

fn ehlo_name() -> String {
    // Nombre del equipo solo con caracteres válidos; si no, un literal de dirección
    let h = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default();
    let h: String = h.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '.').collect();
    if h.is_empty() { "[127.0.0.1]".into() } else { h.to_lowercase() }
}

/// Sustituye los saltos de línea sueltos por CRLF y duplica los puntos al inicio de línea.
fn dot_stuff(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 1024);
    let mut bol = true;
    let mut prev = 0u8;
    for &c in data {
        if c == b'\n' && prev != b'\r' {
            out.push(b'\r');
        }
        if bol && c == b'.' {
            out.push(b'.');
        }
        out.push(c);
        bol = c == b'\n';
        prev = c;
    }
    if !out.ends_with(b"\r\n") {
        out.extend_from_slice(b"\r\n");
    }
    out
}

pub async fn send(srv: &SmtpServer<'_>, from: &str, rcpts: &[String], data: &[u8]) -> Result<()> {
    if rcpts.is_empty() {
        bail!("El mensaje no tiene destinatarios.");
    }
    if srv.host.trim().is_empty() {
        bail!("Falta el servidor de correo saliente (SMTP) en la configuración de la cuenta.");
    }
    let s = net::connect(srv.host, srv.port, srv.security, srv.verify).await?;
    let mut c = Conn { io: BufReader::new(s), host: srv.host.to_string() };
    let (code, text) = c.reply().await?;
    if code != 220 {
        bail!("El servidor de correo saliente no acepta la conexión: {code} {}", text.trim());
    }
    let me = ehlo_name();
    let mut caps = c.cmd(&format!("EHLO {me}"), &[250]).await?;
    if srv.security == Security::StartTls {
        c.cmd("STARTTLS", &[220]).await?;
        let plain = c.io.into_inner();
        let tls = net::upgrade(plain, srv.host, srv.verify).await?;
        c = Conn { io: BufReader::new(tls), host: srv.host.to_string() };
        caps = c.cmd(&format!("EHLO {me}"), &[250]).await?;
    }
    if !srv.password.is_empty() {
        let auth = caps.lines().find(|l| l.to_ascii_uppercase().starts_with("AUTH")).unwrap_or("").to_ascii_uppercase();
        let user = if srv.username.is_empty() { from } else { srv.username };
        if srv.xoauth2 {
            c.cmd(&format!("AUTH XOAUTH2 {}", super::google::xoauth2_b64(user, srv.password)), &[235])
                .await
                .map_err(|_| anyhow!("Google no acepta el inicio de sesión para enviar. Vuelva a conectar la cuenta de Gmail."))?;
        }
        let res = if srv.xoauth2 {
            Ok(String::new())
        } else if auth.contains("PLAIN") || !auth.contains("LOGIN") {
            c.cmd(&format!("AUTH PLAIN {}", B64.encode(format!("\0{user}\0{}", srv.password))), &[235]).await
        } else {
            c.cmd("AUTH LOGIN", &[334]).await?;
            c.cmd(&B64.encode(user), &[334]).await?;
            c.cmd(&B64.encode(srv.password), &[235]).await
        };
        res.map_err(|e| anyhow!("El servidor de correo saliente no acepta el usuario o la contraseña. ({e})"))?;
    }
    c.cmd(&format!("MAIL FROM:<{from}>"), &[250]).await?;
    for r in rcpts {
        c.cmd(&format!("RCPT TO:<{r}>"), &[250, 251]).await?;
    }
    c.cmd("DATA", &[354]).await?;
    let mut body = dot_stuff(data);
    body.extend_from_slice(b".\r\n");
    c.io.get_mut().write_all(&body).await?;
    c.io.get_mut().flush().await?;
    let (code, text) = tokio::time::timeout(Duration::from_secs(300), c.reply()).await.map_err(|_| anyhow!("El servidor de correo saliente no confirma el envío."))??;
    if code != 250 {
        bail!("El servidor de correo saliente no aceptó el mensaje: {code} {}", text.trim());
    }
    let _ = c.cmd("QUIT", &[221, 250]).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn dot_stuffing() {
        assert_eq!(super::dot_stuff(b"a\n.b\r\n.\r\nc"), b"a\r\n..b\r\n..\r\nc\r\n".to_vec());
    }
}
