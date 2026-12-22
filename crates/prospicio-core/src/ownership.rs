//! Verifica che un'email appartenga a chi usa Prospicio. Senza almeno un'email verificata la
//! ricerca non parte.
//!
//! - Accesso IMAP con una password per app, valido per quasi tutte le caselle.
//! - Accesso con Google (OAuth con PKCE), disponibile se l'app è compilata con
//!   `PROSPICIO_GOOGLE_CLIENT_ID` e `PROSPICIO_GOOGLE_CLIENT_SECRET`.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::net::{Net, Request, encode};
use crate::sources::mailbox::{self, Hosts, MailError};

pub async fn by_imap(hosts: &Hosts, email: &str, password: &str) -> Result<(), MailError> {
    let mut imap = mailbox::connect(&hosts.imap).await?;
    imap.login(email, password).await?;
    imap.logout().await;
    Ok(())
}

#[derive(Clone)]
pub struct Google {
    pub client_id: String,
    pub client_secret: String,
    pub auth_url: String,
    pub token_url: String,
}

/// Configurazione inserita durante la compilazione, se presente.
pub fn google() -> Option<Google> {
    Some(Google {
        client_id: option_env!("PROSPICIO_GOOGLE_CLIENT_ID")?.to_string(),
        client_secret: option_env!("PROSPICIO_GOOGLE_CLIENT_SECRET").unwrap_or_default().to_string(),
        auth_url: "https://accounts.google.com/o/oauth2/v2/auth".into(),
        token_url: "https://oauth2.googleapis.com/token".into(),
    })
}

fn random_token() -> String {
    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw).expect("generatore casuale di sistema");
    URL_SAFE_NO_PAD.encode(raw)
}

const DONE_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Prospicio</title>\
<body style=\"font:16px system-ui;margin:20vh auto;max-width:24em\">Fatto. Puoi tornare a Prospicio.</body>";

/// Attende il ritorno dal browser sulla porta locale e restituisce il codice di accesso.
async fn wait_code(listener: TcpListener, state: &str) -> Option<String> {
    loop {
        let (mut stream, _) = listener.accept().await.ok()?;
        let mut buf = vec![0u8; 8192];
        let read = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf)).await;
        let Ok(Ok(n)) = read else { continue };
        let request = String::from_utf8_lossy(&buf[..n]).into_owned();
        let Some(path) = request.strip_prefix("GET ").and_then(|r| r.split(' ').next()) else {
            continue;
        };
        let Ok(url) = url::Url::parse(&format!("http://127.0.0.1{path}")) else { continue };
        let get = |k: &str| url.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned());
        // Solo il ritorno che porta il nostro valore casuale chiude l'attesa.
        if get("state").as_deref() != Some(state) {
            let _ = stream
                .write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
                .await;
            continue;
        }
        let head = "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\nconnection: close\r\n";
        let reply = format!("{head}content-length: {}\r\n\r\n{DONE_PAGE}", DONE_PAGE.len());
        let _ = stream.write_all(reply.as_bytes()).await;
        let _ = stream.shutdown().await;
        return get("code");
    }
}

/// Apre il browser con `open` e restituisce l'email che Google dichiara verificata.
pub async fn by_google(net: &Net, app: &Google, open: impl FnOnce(String)) -> Result<String, MailError> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let (state, nonce, verifier) = (random_token(), random_token(), random_token());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    open(format!(
        "{}?response_type=code&scope=openid%20email&client_id={}&redirect_uri={}&state={state}&nonce={nonce}\
        &code_challenge={challenge}&code_challenge_method=S256",
        app.auth_url,
        encode(&app.client_id),
        encode(&redirect),
    ));
    let code = tokio::time::timeout(Duration::from_secs(300), wait_code(listener, &state))
        .await
        .ok()
        .flatten()
        .ok_or(MailError::Login)?;
    let form = format!(
        "grant_type=authorization_code&code={}&client_id={}&client_secret={}&redirect_uri={}&code_verifier={verifier}",
        encode(&code),
        encode(&app.client_id),
        encode(&app.client_secret),
        encode(&redirect),
    );
    let reply = net
        .send(Request {
            url: &app.token_url,
            post: Some(form),
            headers: vec![("content-type", "application/x-www-form-urlencoded".into())],
            no_retry: true,
            ..Request::default()
        })
        .await
        .map_err(|_| MailError::Network)?;
    let answer: Value = serde_json::from_slice(&reply.body).map_err(|_| MailError::Protocol)?;
    let token = answer["id_token"].as_str().ok_or(MailError::Login)?;
    verified_email(token, &app.client_id, &nonce, crate::dates::now()).ok_or(MailError::Login)
}

/// Il token arriva dal server di Google via TLS, quindi OpenID Connect consente di non ricontrollare
/// la firma. Restano obbligatori destinatario, emittente, scadenza e valore casuale.
fn verified_email(token: &str, client_id: &str, nonce: &str, now: i64) -> Option<String> {
    let payload = token.split('.').nth(1)?;
    let c: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).ok()?).ok()?;
    let issuer = c["iss"].as_str()?;
    let valid = c["aud"].as_str() == Some(client_id)
        && ["https://accounts.google.com", "accounts.google.com"].contains(&issuer)
        && c["nonce"].as_str() == Some(nonce)
        && c["exp"].as_i64()? > now - 60
        && c["email_verified"] == Value::Bool(true);
    valid.then(|| c["email"].as_str().map(str::to_lowercase)).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(claims: Value) -> String {
        format!("x.{}.y", URL_SAFE_NO_PAD.encode(claims.to_string()))
    }

    #[test]
    fn accepts_only_verified_email_for_this_app() {
        let good = serde_json::json!({
            "aud": "app", "iss": "https://accounts.google.com", "nonce": "n", "exp": 1000,
            "email": "Prova@esempio.it", "email_verified": true
        });
        assert_eq!(verified_email(&token(good.clone()), "app", "n", 500), Some("prova@esempio.it".into()));
        for (key, value) in [
            ("aud", Value::from("altra")),
            ("iss", Value::from("https://altro.it")),
            ("nonce", Value::from("z")),
            ("exp", Value::from(100)),
            ("email_verified", Value::from("true")),
        ] {
            let mut bad = good.clone();
            bad[key] = value;
            assert_eq!(verified_email(&token(bad), "app", "n", 500), None, "{key}");
        }
    }
}
