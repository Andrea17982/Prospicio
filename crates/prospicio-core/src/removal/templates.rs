//! Testi delle richieste. Un aiuto pratico, non una consulenza legale.

use lettre::Message;
use lettre::message::header::ContentType;

use super::cases::CaseKind;
use crate::net::encode;

/// Oltre questa lunghezza alcuni programmi di posta tagliano un indirizzo `mailto:`.
const MAX_MAILTO: usize = 1900;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    pub to: String,
    pub subject: String,
    pub body: String,
}

pub struct Facts<'a> {
    pub site: &'a str,
    pub identifiers: &'a [String],
    pub name: &'a str,
    pub page: Option<&'a str>,
    /// Data del primo invio già formattata, solo per il sollecito.
    pub reminder_of: Option<&'a str>,
    pub english: bool,
}

pub fn draft(kind: CaseKind, f: &Facts, to: &str) -> Draft {
    let ids = f.identifiers.iter().map(|i| format!("- {i}")).collect::<Vec<_>>().join("\n");
    let (subject, body) = match (kind, f.english) {
        (CaseKind::Delete, false) => (
            "Richiesta di cancellazione dei dati personali (art. 17 GDPR)",
            format!(
                "vi chiedo di cancellare l'account su {} e i dati personali collegati a:\n{ids}\n\n\
                La richiesta si basa sull'art. 17 del Regolamento (UE) 2016/679. Dove il trattamento \
                si fonda sul mio consenso, con questa email lo revoco.\n\n\
                Vi chiedo inoltre di:\n\
                - informare della cancellazione i destinatari a cui avete comunicato i dati (art. 19);\n\
                - indicarmi quali dati dovete eventualmente conservare, per quale motivo e per quanto tempo.",
                f.site
            ),
        ),
        (CaseKind::Delete, true) => (
            "Request for erasure of personal data (Art. 17 GDPR)",
            format!(
                "please delete my account on {} and the personal data linked to:\n{ids}\n\n\
                This request is based on Article 17 of Regulation (EU) 2016/679. Where processing \
                relies on my consent, I hereby withdraw it.\n\n\
                Please also:\n\
                - notify the recipients to whom you disclosed the data of this erasure (Art. 19);\n\
                - tell me which data you may have to keep, for what reason and for how long.",
                f.site
            ),
        ),
        (CaseKind::Access, false) => (
            "Richiesta di accesso ai dati personali (art. 15 GDPR)",
            format!(
                "vi chiedo se trattate dati personali collegati a:\n{ids}\n\n\
                In caso affermativo, vi chiedo:\n\
                - una copia dei dati;\n\
                - le finalità del trattamento e il periodo di conservazione;\n\
                - da dove avete ottenuto i dati, se non li ho forniti io;\n\
                - a quali destinatari li avete comunicati o ceduti, indicandoli per nome."
            ),
        ),
        (CaseKind::Access, true) => (
            "Request for access to personal data (Art. 15 GDPR)",
            format!(
                "please confirm whether you process personal data linked to:\n{ids}\n\n\
                If you do, please provide:\n\
                - a copy of the data;\n\
                - the purposes of processing and the retention period;\n\
                - the source of the data, if I did not provide them;\n\
                - the recipients to whom you disclosed or sold them, identified by name."
            ),
        ),
        (CaseKind::Page, false) => (
            "Richiesta di rimozione di una pagina con dati personali (art. 17 GDPR)",
            format!(
                "vi chiedo di rimuovere i miei dati personali da questa pagina:\n{}\n\n\
                La richiesta si basa sull'art. 17 del Regolamento (UE) 2016/679 e vale anche come \
                opposizione al trattamento ai sensi dell'art. 21.",
                f.page.unwrap_or_default()
            ),
        ),
        (CaseKind::Page, true) => (
            "Request to remove a page containing personal data (Art. 17 GDPR)",
            format!(
                "please remove my personal data from this page:\n{}\n\n\
                This request is based on Article 17 of Regulation (EU) 2016/679 and is also an \
                objection to processing under Article 21.",
                f.page.unwrap_or_default()
            ),
        ),
    };
    let (hello, close, bye) = if f.english {
        (
            "Hello,",
            "I expect a reply within one month of receipt, as required by Art. 12(3). \
            If you need to verify my identity, please tell me the least intrusive way to do so.",
            "Kind regards,",
        )
    } else {
        (
            "Buongiorno,",
            "Attendo riscontro entro un mese dal ricevimento, come previsto dall'art. 12, par. 3. \
            Se vi serve verificare la mia identità, indicatemi il modo meno invasivo.",
            "Cordiali saluti,",
        )
    };
    let (subject, intro) = match (f.reminder_of, f.english) {
        (Some(d), false) => (
            format!("Sollecito: {subject}"),
            format!(
                "il {d} vi ho inviato la richiesta riportata qui sotto e non ho ricevuto riscontro \
                nei termini previsti. Vi chiedo di rispondere senza ulteriore ritardo. In mancanza, \
                potrò rivolgermi al Garante per la protezione dei dati personali.\n\n"
            ),
        ),
        (Some(d), true) => (
            format!("Reminder: {subject}"),
            format!(
                "on {d} I sent you the request below and received no reply within the legal time \
                limit. Please answer without further delay. Otherwise I may lodge a complaint with \
                the supervisory authority.\n\n"
            ),
        ),
        (None, _) => (subject.to_string(), String::new()),
    };
    Draft {
        to: to.to_string(),
        subject,
        body: format!("{hello}\n\n{intro}{body}\n\n{close}\n\n{bye}\n{}", f.name).trim_end().to_string(),
    }
}

impl Draft {
    /// `None` se il testo è troppo lungo: in quel caso si usa copia o `.eml`.
    pub fn mailto(&self) -> Option<String> {
        let body = encode(&self.body.replace('\n', "\r\n"));
        let to = encode(&self.to).replace("%40", "@");
        let link = format!("mailto:{to}?subject={}&body={body}", encode(&self.subject));
        (link.len() <= MAX_MAILTO).then_some(link)
    }

    pub fn message(&self, from: &str) -> Result<Message, String> {
        Message::builder()
            .from(from.parse().map_err(|_| "mittente non valido")?)
            .to(self.to.trim().parse().map_err(|_| "destinatario non valido")?)
            .subject(self.subject.replace(['\r', '\n'], " "))
            .header(ContentType::TEXT_PLAIN)
            .body(self.body.clone())
            .map_err(|e| e.to_string())
    }

    /// Bozza `.eml`. `X-Unsent` la fa aprire come messaggio ancora da inviare.
    pub fn eml(&self, from: &str) -> Result<Vec<u8>, String> {
        let mut out = b"X-Unsent: 1\r\n".to_vec();
        out.extend(self.message(from)?.formatted());
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(english: bool, ids: &[String]) -> Facts<'_> {
        Facts {
            site: "Esempio",
            identifiers: ids,
            name: "Maria Rossi",
            page: None,
            reminder_of: None,
            english,
        }
    }

    #[test]
    fn complete_in_both_languages() {
        let ids = vec!["prova@esempio.it".to_string()];
        for english in [false, true] {
            for kind in [CaseKind::Delete, CaseKind::Access] {
                let d = draft(kind, &facts(english, &ids), "privacy@esempio.it");
                assert!(d.body.contains("prova@esempio.it") && d.body.ends_with("Maria Rossi"));
                assert!(!d.body.contains('{') && !d.body.contains("XXX"));
            }
        }
    }

    #[test]
    fn reminder_quotes_first_request() {
        let ids = vec!["prova".to_string()];
        let mut f = facts(false, &ids);
        f.reminder_of = Some("22/12/2026");
        let d = draft(CaseKind::Delete, &f, "a@esempio.it");
        assert!(d.subject.starts_with("Sollecito") && d.body.contains("22/12/2026"));
    }

    #[test]
    fn mailto_and_eml() {
        let mut d =
            Draft { to: "a@esempio.it".into(), subject: "Città & co".into(), body: "uno\ndue".into() };
        assert_eq!(
            d.mailto().unwrap(),
            "mailto:a@esempio.it?subject=Citt%C3%A0%20%26%20co&body=uno%0D%0Adue"
        );
        assert!(d.eml("b@esempio.it").unwrap().starts_with(b"X-Unsent: 1\r\n"));
        d.to = "a@esempio.it\r\nBcc: x@y.it".into();
        assert!(d.message("b@esempio.it").is_err());
        d.body = "x".repeat(5000);
        assert!(d.mailto().is_none());
    }
}
