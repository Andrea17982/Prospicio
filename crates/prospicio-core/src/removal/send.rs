//! Invio dalla casella collegata e disiscrizione dalle newsletter. Parte solo dopo un clic.

use std::time::Duration;

use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use url::Url;

use super::templates::Draft;
use crate::net::{Net, Request};
use crate::sources::mailbox::Hosts;

/// L'indirizzo è già stato filtrato da `safe_https` durante la lettura della posta.
pub async fn one_click(net: &Net, url: &str) -> bool {
    let request = Request {
        url,
        post: Some("List-Unsubscribe=One-Click".into()),
        headers: vec![("content-type", "application/x-www-form-urlencoded".into())],
        limit: Some(16 * 1024),
        no_retry: true,
    };
    net.send(request).await.is_ok_and(|r| (200..300).contains(&r.status))
}

/// Trasforma un collegamento `mailto:` di disiscrizione in un messaggio. Ignora cc, bcc e altri campi.
pub fn draft_from_mailto(link: &str) -> Option<Draft> {
    let url = Url::parse(link).ok()?;
    let to = Url::parse(&format!("https://x/?t={}", url.path().replace('+', "%2B"))).ok()?;
    let to = to.query_pairs().next()?.1.into_owned();
    crate::identity::normalize(crate::identity::Kind::Email, &to)?;
    let field = |name: &str| {
        let query = url.query()?.replace('+', "%2B");
        let parsed = Url::parse(&format!("https://x/?{query}")).ok()?;
        parsed.query_pairs().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.into_owned())
    };
    Some(Draft {
        to,
        subject: field("subject").unwrap_or_else(|| "unsubscribe".into()),
        body: field("body").unwrap_or_else(|| "unsubscribe".into()),
    })
}

pub async fn smtp(hosts: &Hosts, user: &str, password: &str, draft: &Draft) -> Result<(), String> {
    let message = draft.message(user)?;
    let builder = if hosts.smtp_port == 465 {
        AsyncSmtpTransport::<Tokio1Executor>::relay(&hosts.smtp)
    } else {
        AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&hosts.smtp)
    };
    let transport = builder
        .map_err(|e| e.to_string())?
        .port(hosts.smtp_port)
        .credentials(Credentials::new(user.to_string(), password.to_string()))
        .timeout(Some(Duration::from_secs(30)))
        .build();
    transport.send(message).await.map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mailto_becomes_a_draft_without_extra_recipients() {
        let d = draft_from_mailto("mailto:esci+abc@news.esempio.it?subject=Esci%20ora&bcc=altro@esempio.it")
            .unwrap();
        assert_eq!((d.to.as_str(), d.subject.as_str()), ("esci+abc@news.esempio.it", "Esci ora"));
        assert!(draft_from_mailto("mailto:a@b.it,c@d.it").is_none());
        assert!(draft_from_mailto("mailto:a@b.it%0D%0ABcc:c@d.it").is_none());
    }
}
