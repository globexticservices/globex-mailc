//! Autenticación NTLMv2 (MS-NLMP) para Exchange on-premise sobre HTTP.
use anyhow::{bail, Result};
use hmac::{Hmac, Mac};
use md4::{Digest, Md4};

type HmacMd5 = Hmac<md5::Md5>;

const NEG_UNICODE: u32 = 0x0000_0001;
const NEG_OEM: u32 = 0x0000_0002;
const REQ_TARGET: u32 = 0x0000_0004;
const NEG_NTLM: u32 = 0x0000_0200;
const ALWAYS_SIGN: u32 = 0x0000_8000;
const EXT_SESSION_SEC: u32 = 0x0008_0000;
const TARGET_INFO: u32 = 0x0080_0000;
const NEG_128: u32 = 0x2000_0000;
const NEG_56: u32 = 0x8000_0000;

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect()
}

fn hmac_md5(key: &[u8], parts: &[&[u8]]) -> [u8; 16] {
    let mut mac = <HmacMd5 as Mac>::new_from_slice(key).expect("hmac");
    for p in parts {
        mac.update(p);
    }
    mac.finalize().into_bytes().into()
}

/// Mensaje NEGOTIATE (tipo 1).
pub fn negotiate() -> Vec<u8> {
    let flags = NEG_UNICODE | NEG_OEM | REQ_TARGET | NEG_NTLM | ALWAYS_SIGN | EXT_SESSION_SEC | NEG_128 | NEG_56;
    let mut m = b"NTLMSSP\0".to_vec();
    m.extend(1u32.to_le_bytes());
    m.extend(flags.to_le_bytes());
    m.extend([0u8; 16]); // dominio y estación vacíos
    m
}

pub struct Challenge {
    flags: u32,
    server_challenge: [u8; 8],
    target_info: Vec<u8>,
}

/// Analiza el mensaje CHALLENGE (tipo 2).
pub fn parse_challenge(b: &[u8]) -> Result<Challenge> {
    if b.len() < 32 || &b[..8] != b"NTLMSSP\0" || u32::from_le_bytes(b[8..12].try_into()?) != 2 {
        bail!("respuesta NTLM no válida del servidor");
    }
    let flags = u32::from_le_bytes(b[20..24].try_into()?);
    let mut server_challenge = [0u8; 8];
    server_challenge.copy_from_slice(&b[24..32]);
    let mut target_info = vec![];
    if b.len() >= 48 {
        let len = u16::from_le_bytes(b[40..42].try_into()?) as usize;
        let off = u32::from_le_bytes(b[44..48].try_into()?) as usize;
        if off + len <= b.len() {
            target_info = b[off..off + len].to_vec();
        }
    }
    Ok(Challenge { flags, server_challenge, target_info })
}

fn av_timestamp(ti: &[u8]) -> Option<[u8; 8]> {
    let mut i = 0;
    while i + 4 <= ti.len() {
        let id = u16::from_le_bytes([ti[i], ti[i + 1]]);
        let len = u16::from_le_bytes([ti[i + 2], ti[i + 3]]) as usize;
        if id == 0 {
            break;
        }
        if id == 7 && len == 8 && i + 12 <= ti.len() {
            let mut t = [0u8; 8];
            t.copy_from_slice(&ti[i + 4..i + 12]);
            return Some(t);
        }
        i += 4 + len;
    }
    None
}

fn now_filetime() -> [u8; 8] {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let ft = (secs.as_secs() + 11_644_473_600) * 10_000_000 + u64::from(secs.subsec_nanos() / 100);
    ft.to_le_bytes()
}

/// Separa "DOMINIO\usuario". Con un UPN (usuario@dominio) el dominio va vacío.
pub fn split_user(username: &str) -> (String, String) {
    match username.split_once('\\') {
        Some((d, u)) => (d.to_string(), u.to_string()),
        None => (String::new(), username.to_string()),
    }
}

/// NTOWFv2 = HMAC_MD5(MD4(UNICODE(password)), UNICODE(UPPER(user) + domain))
pub fn ntowf_v2(user: &str, password: &str, domain: &str) -> [u8; 16] {
    let nt_hash = Md4::digest(utf16(password));
    let user_dom: Vec<u8> = [utf16(&user.to_uppercase()), utf16(domain)].concat();
    hmac_md5(&nt_hash, &[&user_dom])
}

/// Verificación del lado servidor (solo para pruebas): comprueba la respuesta NTLMv2 de un tipo 3.
#[cfg(test)]
pub fn verify(t3: &[u8], server_challenge: &[u8; 8], password: &str) -> bool {
    let field = |off: usize| -> &[u8] {
        let len = u16::from_le_bytes([t3[off], t3[off + 1]]) as usize;
        let o = u32::from_le_bytes(t3[off + 4..off + 8].try_into().unwrap()) as usize;
        &t3[o..o + len]
    };
    let from16 = |b: &[u8]| String::from_utf16_lossy(&b.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
    let nt = field(20);
    let domain = from16(field(28));
    let user = from16(field(36));
    if nt.len() < 32 {
        return false;
    }
    let v2 = ntowf_v2(&user, password, &domain);
    hmac_md5(&v2, &[server_challenge, &nt[16..]]) == nt[..16]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    /// Vectores de MS-NLMP 4.2.4 (NTLMv2).
    #[test]
    fn ms_nlmp_ntlmv2_vectors() {
        let v2 = ntowf_v2("User", "Password", "Domain");
        assert_eq!(hex(&v2), "0c868a403bfd7a93a3001ef22ef02e3f");
        let server_challenge = [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef];
        let mut ti = vec![0x02, 0x00, 0x0c, 0x00];
        ti.extend(utf16("Domain"));
        ti.extend([0x01, 0x00, 0x0c, 0x00]);
        ti.extend(utf16("Server"));
        ti.extend([0u8; 4]);
        let mut blob = vec![1u8, 1, 0, 0, 0, 0, 0, 0];
        blob.extend([0u8; 8]);
        blob.extend([0xaa; 8]);
        blob.extend([0u8; 4]);
        blob.extend(&ti);
        blob.extend([0u8; 4]);
        let proof = hmac_md5(&v2, &[&server_challenge, &blob]);
        assert_eq!(hex(&proof), "68cd0ab851e51c96aabc927bebef6a1c");
    }

    #[test]
    fn verify_roundtrip() {
        let mut ch = b"NTLMSSP\0".to_vec();
        ch.extend(2u32.to_le_bytes());
        ch.extend([0u8; 8]);
        ch.extend(0xE2898215u32.to_le_bytes());
        ch.extend([9, 8, 7, 6, 5, 4, 3, 2]);
        ch.extend([0u8; 16]);
        let c = parse_challenge(&ch).unwrap();
        let t3 = authenticate(&c, "GLOBEX\\pedro", "secreto", None).unwrap();
        assert!(verify(&t3, &[9, 8, 7, 6, 5, 4, 3, 2], "secreto"));
        assert!(!verify(&t3, &[9, 8, 7, 6, 5, 4, 3, 2], "otra"));
        let t3 = authenticate(&c, "GLOBEX\\pedro", "secreto", Some([7; 16])).unwrap();
        assert!(verify(&t3, &[9, 8, 7, 6, 5, 4, 3, 2], "secreto"), "con enlace de canal");
    }

    #[test]
    fn channel_binding_av_pair() {
        let mut ti = vec![0x02, 0x00, 0x04, 0x00, b'G', 0, b'X', 0];
        ti.extend([0x0A, 0x00, 0x10, 0x00]);
        ti.extend([1u8; 16]); // enlace previo: se sustituye
        ti.extend([0u8; 4]);
        let out = with_channel_bindings(&ti, &[9; 16]);
        assert_eq!(&out[..8], &ti[..8]);
        assert_eq!(&out[8..12], &[0x0A, 0x00, 0x10, 0x00]);
        assert_eq!(&out[12..28], &[9u8; 16]);
        assert_eq!(&out[28..], &[0u8; 4]);
        assert_eq!(out.len(), 32);
        // Sin lista previa
        assert_eq!(with_channel_bindings(&[], &[9; 16]).len(), 24);
    }

    #[test]
    fn channel_binding_hash_algorithm() {
        // Certificado mínimo: SEQUENCE { tbs SEQUENCE{}, AlgorithmIdentifier { OID sha384WithRSA } , BIT STRING }
        let oid384 = [0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0c];
        let mut alg = vec![0x30, oid384.len() as u8];
        alg.extend(oid384);
        let mut inner = vec![0x30, 0x00];
        inner.extend(&alg);
        inner.extend([0x03, 0x01, 0x00]);
        let mut cert = vec![0x30, inner.len() as u8];
        cert.extend(&inner);
        assert_eq!(cert_sig_hash(&cert), 384);
        assert_eq!(cert_sig_hash(b"basura"), 256);
        assert_ne!(channel_bindings(&cert), channel_bindings(b"otro"));
    }

    #[test]
    fn type3_layout() {
        let mut ch = b"NTLMSSP\0".to_vec();
        ch.extend(2u32.to_le_bytes());
        ch.extend([0u8; 8]);
        ch.extend(0xE2898215u32.to_le_bytes());
        ch.extend([1, 2, 3, 4, 5, 6, 7, 8]);
        ch.extend([0u8; 8]);
        ch.extend([0u8; 8]); // target info vacío
        let c = parse_challenge(&ch).unwrap();
        let m = authenticate(&c, "GLOBEX\\pedro", "secreto", None).unwrap();
        assert_eq!(&m[..8], b"NTLMSSP\0");
        assert_eq!(u32::from_le_bytes(m[8..12].try_into().unwrap()), 3);
        let user_len = u16::from_le_bytes([m[36], m[37]]) as usize;
        let user_off = u32::from_le_bytes(m[40..44].try_into().unwrap()) as usize;
        assert_eq!(&m[user_off..user_off + user_len], utf16("pedro").as_slice());
    }
}

/// Hash de enlace de canal (Extended Protection, RFC 5929 «tls-server-end-point»):
/// MD5 de la estructura gss_channel_bindings con el hash del certificado del servidor.
pub fn channel_bindings(cert_der: &[u8]) -> [u8; 16] {
    use md5::Md5;
    use sha2::{Sha256, Sha384, Sha512};
    let cert_hash: Vec<u8> = match cert_sig_hash(cert_der) {
        384 => Sha384::digest(cert_der).to_vec(),
        512 => Sha512::digest(cert_der).to_vec(),
        _ => Sha256::digest(cert_der).to_vec(), // SHA-256 también para MD5/SHA-1 (RFC 5929 §4.1)
    };
    let mut app = b"tls-server-end-point:".to_vec();
    app.extend(cert_hash);
    let mut s = vec![0u8; 16]; // tipos y longitudes de direcciones del iniciador y del aceptor, a cero
    s.extend((app.len() as u32).to_le_bytes());
    s.extend(app);
    Md5::digest(&s).into()
}

/// Algoritmo de hash de la firma del certificado (256, 384 o 512) leyendo su DER.
fn cert_sig_hash(der: &[u8]) -> u32 {
    // Lee una cabecera TLV y devuelve (inicio del contenido, longitud del contenido)
    fn tlv(b: &[u8], i: usize) -> Option<(usize, usize)> {
        let l0 = *b.get(i + 1)? as usize;
        if l0 < 0x80 {
            return Some((i + 2, l0));
        }
        let n = l0 & 0x7f;
        let mut len = 0usize;
        for k in 0..n {
            len = (len << 8) | *b.get(i + 2 + k)? as usize;
        }
        Some((i + 2 + n, len))
    }
    let parse = || -> Option<u32> {
        let (c0, _) = tlv(der, 0)?; // Certificate SEQUENCE
        let (tbs_c, tbs_l) = tlv(der, c0)?; // tbsCertificate
        let alg = tbs_c + tbs_l; // signatureAlgorithm SEQUENCE
        let (alg_c, _) = tlv(der, alg)?;
        let (oid_c, oid_l) = tlv(der, alg_c)?;
        let oid = der.get(oid_c..oid_c + oid_l)?;
        Some(match oid {
            // sha384WithRSAEncryption, ecdsa-with-SHA384
            [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0c] | [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x03] => 384,
            // sha512WithRSAEncryption, ecdsa-with-SHA512
            [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0d] | [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x04] => 512,
            _ => 256,
        })
    };
    parse().unwrap_or(256)
}

/// Añade MsvAvChannelBindings (0x000A) a la lista AV_PAIR, delante de MsvAvEOL.
fn with_channel_bindings(ti: &[u8], cbt: &[u8; 16]) -> Vec<u8> {
    let mut out = vec![];
    let mut i = 0;
    while i + 4 <= ti.len() {
        let id = u16::from_le_bytes([ti[i], ti[i + 1]]);
        let len = u16::from_le_bytes([ti[i + 2], ti[i + 3]]) as usize;
        if id == 0 || i + 4 + len > ti.len() {
            break; // MsvAvEOL o lista truncada
        }
        if id != 0x000A {
            out.extend(&ti[i..i + 4 + len]); // se copian todos menos un enlace de canal previo
        }
        i += 4 + len;
    }
    out.extend(0x000Au16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(cbt);
    out.extend([0u8; 4]); // MsvAvEOL
    out
}

/// Mensaje AUTHENTICATE (tipo 3) con respuesta NTLMv2.
/// `cbt`: enlace de canal TLS, necesario si el servidor exige Extended Protection.
pub fn authenticate(ch: &Challenge, username: &str, password: &str, cbt: Option<[u8; 16]>) -> Result<Vec<u8>> {
    let (domain, user) = split_user(username);
    let workstation = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "CORREO".into())
        .to_uppercase();

    let v2_hash = ntowf_v2(&user, password, &domain);

    let mut client_challenge = [0u8; 8];
    getrandom::getrandom(&mut client_challenge).map_err(|e| anyhow::anyhow!("{e}"))?;
    let server_ts = av_timestamp(&ch.target_info);
    let ts = server_ts.unwrap_or_else(now_filetime);
    let target_info = match cbt {
        Some(c) => with_channel_bindings(&ch.target_info, &c),
        None => ch.target_info.clone(),
    };

    let mut blob = vec![1u8, 1, 0, 0, 0, 0, 0, 0];
    blob.extend(ts);
    blob.extend(client_challenge);
    blob.extend([0u8; 4]);
    blob.extend(&target_info);
    blob.extend([0u8; 4]);

    let nt_proof = hmac_md5(&v2_hash, &[&ch.server_challenge, &blob]);
    let mut nt_resp = nt_proof.to_vec();
    nt_resp.extend(&blob);
    let lm_resp: Vec<u8> = if server_ts.is_some() {
        vec![0u8; 24]
    } else {
        let mut v = hmac_md5(&v2_hash, &[&ch.server_challenge, &client_challenge]).to_vec();
        v.extend(client_challenge);
        v
    };

    let mask = NEG_UNICODE | REQ_TARGET | NEG_NTLM | ALWAYS_SIGN | EXT_SESSION_SEC | TARGET_INFO | NEG_128 | NEG_56;
    let flags = (ch.flags & mask) | NEG_UNICODE | NEG_NTLM;

    let dom_b = utf16(&domain);
    let user_b = utf16(&user);
    let ws_b = utf16(&workstation);
    let header_len = 64u32;
    let mut payload: Vec<u8> = vec![];
    let secbuf =|data: &[u8], payload: &mut Vec<u8>| -> [u8; 8] {
        let off = header_len + payload.len() as u32;
        payload.extend(data);
        let mut b = [0u8; 8];
        b[0..2].copy_from_slice(&(data.len() as u16).to_le_bytes());
        b[2..4].copy_from_slice(&(data.len() as u16).to_le_bytes());
        b[4..8].copy_from_slice(&off.to_le_bytes());
        b
    };
    let dom_sb = secbuf(&dom_b, &mut payload);
    let user_sb = secbuf(&user_b, &mut payload);
    let ws_sb = secbuf(&ws_b, &mut payload);
    let lm_sb = secbuf(&lm_resp, &mut payload);
    let nt_sb = secbuf(&nt_resp, &mut payload);
    let sk_sb = secbuf(&[], &mut payload);

    let mut m = b"NTLMSSP\0".to_vec();
    m.extend(3u32.to_le_bytes());
    m.extend(lm_sb);
    m.extend(nt_sb);
    m.extend(dom_sb);
    m.extend(user_sb);
    m.extend(ws_sb);
    m.extend(sk_sb);
    m.extend(flags.to_le_bytes());
    debug_assert_eq!(m.len() as u32, header_len);
    m.extend(payload);
    Ok(m)
}
