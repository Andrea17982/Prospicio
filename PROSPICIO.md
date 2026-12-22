# Prospicio: specifica di sviluppo

> Trova gli account e le tracce che hai lasciato online, ti aiuta a cancellarli e segue ogni richiesta fino alla fine.

App desktop nativa in Rust, interfaccia `rust-glass`, Windows x64 come piattaforma principale. Open source con licenza MIT. Documentazione, interfaccia e commenti in italiano; catalogo delle stringhe predisposto anche per l'inglese.

Specifica del 22 dicembre 2026. I dati sulle fonti esterne sono stati verificati in quella data, salvo dove indicato.

---

## 0. Come usare questo file

1. Crea una cartella `prospicio`, copia qui dentro questo file come `PROSPICIO.md` e inizializza Git.
2. Apri Claude Code o Codex nella cartella e incolla il messaggio qui sotto.
3. Procedi una milestone alla volta (capitolo 14). Non passare alla successiva finché i criteri di accettazione non sono soddisfatti.

```text
Leggi PROSPICIO.md per intero prima di scrivere codice. È la fonte di verità del progetto.
Come riferimento di stile clona in sola lettura, fuori da questa cartella:
- https://github.com/Andrea17982/tergo (struttura della UI: src/gui/main.rs)
- https://github.com/Andrea17982/Lumen (palette: src/design/tokens.css; testi: src/i18n/it.ts)
Realizza solo la milestone M0. Crea anche AGENTS.md e HANDOFF.md come descritto nel capitolo 13.
Alla fine esegui i controlli del capitolo 12, mostrami l'esito reale dei comandi e le schermate
prodotte con PROSPICIO_CAPTURE. Se un controllo non è stato eseguito, dillo.
Se una scelta contraddice il capitolo 2, fermati e chiedi.
```

---

## 1. Il prodotto

### 1.1 Promessa

Inserisci i tuoi dati, premi **Cerca**, ottieni un elenco leggibile. Per ogni voce c'è **un solo pulsante principale**, che fa la cosa migliore possibile per quel sito:

| Situazione | Pulsante | Cosa succede |
| --- | --- | --- |
| C'è una pagina di cancellazione | **Elimina** | Apre la pagina giusta e mostra i passaggi |
| Il sito accetta richieste via email | **Richiedi** | Prepara l'email, che rivedi e invii tu |
| La cancellazione non è prevista | **Come fare** | Spiega cosa si può fare: svuotare il profilo, disattivarlo, scrivere al titolare |
| È una pagina web che parla di te | **Rimuovi** | Guida verso il sito e verso la rimozione dai risultati di Google |

### 1.2 Cosa vuol dire "trovare tutto"

Nessun programma può trovare tutto. Prospicio usa più fonti complementari e **dichiara sempre cosa non ha potuto controllare**. È un requisito dell'interfaccia: ogni ricerca finisce con "Controllati N siti, M non hanno risposto", mai con "Non sei su nessun altro sito".

### 1.3 Obiettivi e non obiettivi

Obiettivi:

- prima ricerca avviata in meno di un minuto dall'apertura;
- nessun server di Prospicio, nessun account, nessuna telemetria;
- ogni pratica seguita fino alla verifica finale.

Non obiettivi:

- cercare informazioni su altre persone;
- aggirare CAPTCHA, blocchi, limiti di frequenza o login;
- cancellare qualcosa senza conferma;
- scoprire con certezza chi ha venduto un dato (vedi 5.7).

---

## 2. Vincoli da non violare

Questi vincoli prevalgono su qualsiasi altra parte del documento.

1. **Solo i tuoi dati.** Un'installazione contiene un solo profilo. La ricerca si sblocca dopo aver verificato di possedere almeno un'email (6.2). Nessun limite al numero di email, username, nomi e numeri: decisione del 22 dicembre 2026.
2. **Nome, telefono e indirizzo non vengono mai cercati in automatico.** Servono a preparare ricerche che apri tu nel browser e a compilare le tue richieste. Prospicio non raccoglie risultati per nome e non costruisce profili di persone.
3. **Niente raccolta di contenuti.** Di un account trovato si salvano sito, indirizzo della pagina, fonte e data. Mai foto, biografie, contatti, follower o collegamenti tra profili. Unica eccezione, la **Scheda ricostruita**: legge i campi pubblici dei soli profili che la persona ha dimostrato essere suoi (email verificata, account collegati su Gravatar o Keybase, commit GitHub fatti con quell'email, codice nel profilo). Serve almeno un'email verificata; nome, telefono, città e indirizzo si usano solo per il confronto sul PC. Legge anche i tipi di dato usciti nelle violazioni delle sue email verificate. Di un profilo non confermato mostra solo che esiste. Resta in memoria e non usa mai archivi rubati: decisione del 22 dicembre 2026.
4. **Nessun effetto collaterale durante la ricerca.** Vietato qualsiasi controllo che invii email o SMS, avvii un recupero password, crei un account o conti come tentativo di accesso.
5. **Nessuna elusione.** Niente proxy, rotazione IP, imitazione dell'impronta TLS di un browser o risoluzione di CAPTCHA. User-Agent onesto: `Prospicio/<versione> (+URL del repository)`. Un sito che blocca diventa "Non verificabile".
6. **Le password non entrano mai nell'app.** L'importazione da file legge solo sito e nome utente (5.2).
7. **Nessun invio senza consenso.** La prima richiesta viene mostrata per intero. Chi lo sceglie può far partire le successive premendo **Elimina**, solo verso un indirizzo privacy del catalogo o pubblicato dallo stesso sito; negli altri casi il testo viene mostrato. Senza una casella collegata si usa il proprio programma di posta: decisione del 22 dicembre 2026.
8. **Nessun falso successo.** "Richiesta inviata" lo dichiari tu, oppure lo conferma il server di posta che ha accettato il messaggio. "Cancellato" appare solo dopo una verifica o una tua conferma, e l'interfaccia distingue i due casi.
9. **Categorie delicate protette.** I siti per adulti, di incontri, di salute e di politica sono esclusi dalla ricerca predefinita. Se li attivi, i risultati restano nascosti finché non premi **Mostra**.
10. **Mai allegare documenti d'identità in automatico.** Se un sito li chiede, Prospicio spiega come limitare i dati e lascia decidere te.

Il codice è aperto, quindi chi vuole può togliere questi freni. L'app non deve però fornire già pronto uno strumento per schedare altri: è il motivo dei vincoli 1, 2 e 3.

---

## 3. Esperienza d'uso

### 3.1 Principio

Una persona che non sa cosa sia il GDPR deve riuscire a usare Prospicio senza leggere una guida. Una decisione per schermata, un pulsante principale, dettagli visibili solo su richiesta.

### 3.2 Pagine

Barra laterale in vetro come in Tergo, cinque voci:

| Chiave `--tab=` | Icona rust-glass | Titolo | Contenuto |
| --- | --- | --- | --- |
| `search` | `Search` | Cerca | Dati inseriti, fonti, avvio e avanzamento |
| `accounts` | `User` | Account | Tutto ciò che è stato trovato |
| `breaches` | `Warning` | Violazioni | Fughe di dati che ti riguardano |
| `web` | `Link` | Sul web | Pagine e ricerche per nome, telefono, indirizzo |
| `cases` | `Layers` | Pratiche | Richieste in corso, scadenze, esiti |

Impostazioni dal pulsante `Gear` in fondo alla barra laterale, in un `modal`.

### 3.3 Primo avvio

1. **"Da quale email partiamo?"**: un solo campo.
2. **Verifica che sia tua**: Google, Microsoft oppure "Altra casella" (6.2).
3. **"Vuoi aggiungere altro?"**: username, nome, telefono, città. Tutto facoltativo, con **Salta**.
4. **Cerca**.

Il primo risultato compare appena arriva, senza aspettare la fine.

### 3.4 Pagina Cerca

- Scheda "I tuoi dati" con righe in stile Impostazioni e pulsante **Aggiungi**. Tipi ammessi: email, username, nome e cognome, soprannome, telefono, città, indirizzo, sito personale, nota libera.
- Accanto a ogni dato, una frase dice **come viene usato**. Esempio per il telefono: "Usato solo nelle ricerche che apri tu e nelle tue richieste."
- Scheda "Dove cercare" con interruttori: Username, Email, Violazioni, Password salvate, Casella di posta.
- Durante la ricerca: barra di avanzamento, contatore dei trovati, **Ferma**. I risultati già arrivati restano.

### 3.5 Pagina Account

In alto un numero grande ("38 account trovati") e il dettaglio "12 da controllare · 4 pratiche aperte".

Elenco virtualizzato con filtro testuale e segmenti: **Da controllare**, **Miei**, **Non miei**, **Cancellati**.

Ogni riga mostra nome del sito, perché è stato trovato, livello di certezza e un solo pulsante. Un risultato da username chiede prima **È mio / Non è mio**, perché può appartenere a un omonimo.

Selezione multipla per creare più pratiche insieme. Le email restano comunque da rivedere una per una.

### 3.6 Scheda di un sito

`sheet` con: cosa è stato trovato e da quale fonte, difficoltà (Facile, Media, Difficile, Non prevista), passaggi numerati, pulsante principale e link "Altre possibilità". Mai più di sei passaggi visibili.

### 3.7 Pagina Pratiche

Raggruppate in **Tocca a te**, **In attesa**, **Concluse**. Ogni pratica mostra il prossimo passo, non lo storico. Lo storico si apre con un tocco.

---

## 4. Design

### 4.1 Da dove viene

**Struttura da Tergo, colori e tono da Lumen.** Tergo ha già una UI rust-glass con barra laterale in vetro, righe stile Impostazioni e barra d'azione flottante. Lumen definisce il marchio Ink: carta calda, accento brace usato con parsimonia, minimalismo in stile Apple.

L'accento blu di Tergo viene quindi sostituito con la brace di Lumen. Se preferisci il blu, basta cambiare un valore nel tema.

### 4.2 Misure, riprese da Tergo

| Elemento | Valore |
| --- | --- |
| Finestra | 1120 × 760, minimo 860 × 600 |
| Barra laterale | x 14, y 14, larga 236, alta quanto la finestra meno 28, padding 16 |
| Colonna contenuti | larghezza disponibile meno 64, tra 420 e 760 |
| `ScrollArea` | `insets(36.0, 120.0)`, `fade(18.0, 90.0)` |
| Barra d'azione | capsula alta 64, larga da 320 a 620, centro a 52 dal fondo |
| Titolo pagina | 30, `Weight::Bold`, sottotitolo secondario, spazio 6 |
| Numero in evidenza | 44, `Weight::Bold` |
| Conferma, avanzamento, esito | `modal` larghi 460, 400, 480 |
| Testo base | 14 |
| Vetro | `glass_tint = 0.3` |

### 4.3 Colori Ink

Convertiti da OKLCH a sRGB partendo da `tokens.css` di Lumen.

| Ruolo | Chiaro | Scuro |
| --- | --- | --- |
| Finestra | `#F1EEEA` | `#0E0C0A` |
| Superficie | `#FCFBF8` | `#12100E` |
| Testo | `#1A1512` | `#EAE7E2` |
| Testo secondario | `#58514C` | `#A8A49E` |
| Accento | `#C24700` | `#EF8F51` |
| Riuscito | `#36884D` | `#6CBD7F` |
| Attenzione | `#C08000` | `#E8B45E` |
| Pericolo | `#C93029` | `#F17264` |

Contrasti calcolati da rispettare:

- testo bianco sull'accento chiaro: 5,0:1, va bene;
- testo bianco sull'accento scuro `#EF8F51`: 2,4:1, **non basta**. In tema scuro il testo del pulsante principale deve essere scuro (`#1A1512`). Se `rust-glass` non permette di sceglierlo, usa come tinta del pulsante `#C24700` anche nel tema scuro;
- "Riuscito" e "Attenzione" in tema chiaro (4,2:1 e 3,2:1) vanno bene per le icone, non per il testo piccolo.

L'accento va solo su pulsante principale, focus e selezione. Lo stato non è mai comunicato dal solo colore: sempre icona o testo.

### 4.4 Tema pronto

Questo codice compila con `rust-glass 0.4.0`. La resa visiva va controllata sul PC nella milestone M0.

```rust
use rust_glass::prelude::*;

/// Palette Ink di Lumen (src/design/tokens.css), convertita da OKLCH a sRGB.
pub struct Ink {
    pub window: Color,
    pub canvas: Color,
    pub accent: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
}

impl Ink {
    pub fn new(dark: bool) -> Self {
        if dark {
            Ink {
                window: Color::hex(0x0E0C0A),
                canvas: Color::hex(0x12100E),
                accent: Color::hex(0xEF8F51),
                success: Color::hex(0x6CBD7F),
                warning: Color::hex(0xE8B45E),
                danger: Color::hex(0xF17264),
            }
        } else {
            Ink {
                window: Color::hex(0xF1EEEA),
                canvas: Color::hex(0xFCFBF8),
                accent: Color::hex(0xC24700),
                success: Color::hex(0x36884D),
                warning: Color::hex(0xC08000),
                danger: Color::hex(0xC93029),
            }
        }
    }
}

pub fn apply(ctx: &mut Context, dark: bool) {
    ctx.theme.dark = dark;
    ctx.theme.accent = Ink::new(dark).accent;
    ctx.theme.glass_tint = 0.3;
    ctx.theme.body_size = 14.0;
}

/// Come `paint_wallpaper` di Tergo, con i toni caldi di Ink: il vetro ha bisogno di qualcosa dietro.
pub fn wallpaper(ctx: &mut Context, dark: bool) {
    let ink = Ink::new(dark);
    let s = ctx.screen;
    let glow = if dark { 0.22 } else { 0.16 };
    let near = Rect::from_center_size(
        vec2(s.min.x + s.width() * 0.22, s.min.y + s.height() * 0.18),
        vec2(460.0, 460.0),
    );
    let far = Rect::from_center_size(
        vec2(s.min.x + s.width() * 0.85, s.min.y + s.height() * 0.88),
        vec2(520.0, 520.0),
    );
    let mut p = ctx.background();
    p.gradient(s.expand(64.0), 0.0, ink.window, ink.canvas, vec2(1.0, 1.0));
    p.shadow(near, Corner::Capsule, 220.0, ink.accent.alpha(glow));
    p.shadow(far, Corner::Capsule, 240.0, ink.warning.alpha(glow));
}
```

### 4.5 Marchio

L'investigatore della navigazione in incognito: cappello, occhiali e impermeabile chiari su fondo Ink, con gli occhiali color brace. Sorgente: `assets/prospicio.svg`. Decisione del 22 dicembre 2026, al posto dell'asta con il punto.

### 4.6 Linguaggio

Italiano semplice, frasi brevi, "tu", verbi all'imperativo sui pulsanti. Niente punti esclamativi, allarmismo o gergo.

| Sì | No |
| --- | --- |
| "Ho trovato 38 account." | "ATTENZIONE! La tua privacy è a rischio!" |
| "Questo sito non ha risposto. Riprova più tardi." | "HTTP 429 Too Many Requests" |
| "Elimina" | "Esercita il diritto all'oblio" |
| "Potrebbe essere un'altra persona con lo stesso nome utente." | "Falso positivo possibile" |
| "Dovrebbero risponderti entro il 21 gennaio." | "SLA: 30 giorni" |

Il dettaglio tecnico resta disponibile sotto "Dettagli".

### 4.7 Accessibilità

- Tutto utilizzabile da tastiera, focus sempre visibile.
- Nome accessibile per ogni controllo senza testo, con `ui.ctx.access_label`.
- Rispetto delle impostazioni di Windows per tema, movimento, trasparenza e contrasto (`reduce_motion`, `reduce_transparency`, `increase_contrast`).
- Contrasto del testo almeno 4,5:1, controllato da un test sui colori.

---

## 5. Fonti di ricerca

Ogni fonte implementa la stessa interfaccia e può fallire senza bloccare le altre.

### 5.1 Riepilogo

| Fonte | Cosa trova | Affidabilità | Milestone |
| --- | --- | --- | --- |
| Password salvate | Siti in cui hai salvato un accesso | Alta | M1 |
| Username pubblici | Profili pubblici con il tuo username | Media, da confermare | M2 |
| Violazioni | Servizi da cui sono usciti i tuoi dati | Alta | M3 |
| Email registrata | Siti che dichiarano l'email già in uso | Media | M4 |
| Casella di posta | Iscrizioni, newsletter, ricevute | Alta se la posta è conservata | M5 |
| Ricerche guidate | Pagine con nome, telefono, indirizzo | Le valuti tu | M3 |

La prima fonte è quella con il miglior rapporto tra risultati e lavoro. È anche adatta a chi tiene la casella molto pulita, caso in cui la posta trova poco.

### 5.2 Password salvate

Importazione dei CSV esportati da Chrome, Edge, Firefox e Bitwarden.

- Il parser riconosce le colonne e copia **solo** sito e nome utente. La colonna della password non entra in nessuna struttura, log o errore.
- Il buffer di lettura viene azzerato alla fine (`zeroize`).
- Si importano solo le righe il cui utente coincide con un'email o uno username del profilo. Per le altre si mostra soltanto il numero, senza dettagli: potrebbero essere di un familiare.
- Finita l'importazione, l'app ricorda che il file contiene password in chiaro e propone di eliminarlo, con conferma.

### 5.3 Username pubblici

Dati di partenza: [WhatsMyName](https://github.com/WebBreacher/WhatsMyName), `wmn-data.json`, 691 siti (690 attivi). Ogni voce indica indirizzo da controllare e segnali di presenza e assenza:

```json
{
  "name": "Esempio",
  "uri_check": "https://esempio.com/u/{account}",
  "e_code": 200, "e_string": "profile-header",
  "m_code": 404, "m_string": "Not found",
  "cat": "social"
}
```

Regole:

1. **Trovato** solo se codice e stringa di presenza coincidono e la stringa di assenza manca.
2. **Assente** solo se coincidono codice e stringa di assenza.
3. In ogni altro caso **Non verificabile**.
4. Prima di mostrare un trovato, ripeti il controllo con uno username casuale di 16 caratteri. Se anche quello risulta trovato, il sito è inaffidabile e il risultato viene scartato.
5. I 65 siti che dichiarano una protezione (`protection`) non vengono interrogati: offri il link da aprire a mano.
6. Escludi in partenza `xx NSFW xx`, `dating`, `health` e `political` (vincolo 9).
7. Il campo `known` contiene username di persone reali: non mostrarlo e non usarlo nei test automatici.

### 5.4 Violazioni

[Have I Been Pwned](https://haveibeenpwned.com/API/v3), API v3.

- Il catalogo delle violazioni è gratuito e senza chiave. La ricerca per email richiede un abbonamento, che nel listino consultato parte da circa 4,39 $ al mese con fatturazione annuale.
- **Senza chiave**: pulsante "Controlla sul sito", che apre haveibeenpwned.com.
- **Con chiave tua**: ricerca automatica. La chiave sta nel Gestore credenziali di Windows. Header `hibp-api-key` e `user-agent` obbligatori, `truncateResponse=false`.
- Rispetta `Retry-After` in caso di risposta 429.
- Attribuzione obbligatoria con link ben visibile: i dati sono CC BY 4.0.
- Mai mostrare, scaricare o cercare password o dati trafugati veri e propri. Si mostrano solo servizio, data e tipi di dato coinvolti.
- Per ogni violazione proponi: cambia password, attiva la verifica in due passaggi, valuta la cancellazione.

### 5.5 Email registrata

È la fonte più fragile: i siti cambiano spesso e bloccano. Riferimento da studiare: [user-scanner](https://github.com/kaifcodec/user-scanner), licenza MIT, 220 moduli email.

- **Non integrarlo così com'è.** Usa l'imitazione dei browser, vietata dal vincolo 5, e almeno 36 moduli citano flussi di recupero o reset, che vanno esclusi o verificati per il vincolo 4.
- Riscrivi in forma dichiarativa solo i controlli di disponibilità dell'email in fase di registrazione, dopo averne verificato a mano l'assenza di effetti.
- Obiettivo iniziale: 30 siti affidabili, scelti tra i più usati in Italia. Meglio 30 corretti che 200 incerti.
- Fonte disattivata in partenza, con spiegazione: "I siti scelti riceveranno la tua email per dire se è già registrata."
- Conserva la nota di licenza MIT per ogni parte adattata.

```toml
# data/email/esempio.toml
name = "Esempio"
domain = "esempio.com"
method = "POST"
url = "https://esempio.com/api/email-disponibile"
json = { email = "{email}" }
taken = { status = 200, contains = "\"available\":false" }
free = { status = 200, contains = "\"available\":true" }
reviewed = "2026-12-22"
side_effects = "none"
```

Il caricamento rifiuta le voci senza `side_effects = "none"` e senza data di revisione.

### 5.6 Casella di posta

IMAP in sola lettura (`EXAMINE`), solo intestazioni: `From`, `Date`, `Subject`, `List-Unsubscribe`, `List-Unsubscribe-Post`. Mai il corpo dei messaggi.

- Riconosce registrazioni, ricevute e newsletter e li raggruppa per dominio.
- Disiscrizione con un clic solo dove esiste `List-Unsubscribe-Post` (RFC 8058), dopo conferma e solo verso HTTPS.
- È anche l'unica fonte che può suggerire gli **abbonamenti a pagamento**, tramite le ricevute. Il risultato va presentato come "Possibile abbonamento".

Prima di scrivere codice verifica i requisiti attuali di Google e Microsoft per l'accesso alla posta: gli ambiti più ampi possono richiedere una revisione dell'app.

### 5.7 "Qualcuno ha venduto i miei dati?"

Non esiste un controllo diretto. Prospicio offre tre strumenti concreti:

1. **Chiedi l'origine**: richiesta di accesso (art. 15 GDPR) per sapere da dove arrivano i dati e a chi sono stati comunicati (8.4).
2. **Indizi**: se un'email risulta in una violazione, lo mostra. Va scritto chiaramente che una fuga di dati e una vendita sono cose diverse.
3. **Alias per il futuro**: suggerisce indirizzi come `nome+negozio@gmail.com`. Se arriva spam su quell'alias, hai un forte indizio sull'origine. Non tutti i siti accettano il `+`.

### 5.8 Ricerche guidate

Pagina **Sul web**. Prospicio prepara le ricerche e le apre nel browser, non legge i risultati:

- `"Nome Cognome"` da solo, con città, con username;
- numero di telefono nei formati più comuni;
- email tra virgolette.

Prima di aprire, l'app avvisa che i dati compariranno nell'indirizzo della ricerca e nella cronologia del browser.

Accanto:

- **Risultati su di te** di Google. Le fonti consultate non concordano sulla disponibilità in Italia: prevedi come alternativa la normale pagina di rimozione di Google.
- **Registro pubblico delle opposizioni**, contro le chiamate commerciali: https://registrodelleopposizioni.it
- **Aggiungi una pagina**: incolli il link trovato e nasce una pratica di rimozione.

---

## 6. Dati e sicurezza

### 6.1 Archivio

SQLite in `%LOCALAPPDATA%\Prospicio\prospicio.db`, modalità WAL. I campi personali sono cifrati con XChaCha20-Poly1305. La chiave casuale a 256 bit sta nel Gestore credenziali di Windows.

```sql
CREATE TABLE identity (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,           -- email, username, name, phone, city, address, site, note
  value_enc BLOB NOT NULL,
  verified_at INTEGER           -- solo per le email
);

CREATE TABLE finding (
  id INTEGER PRIMARY KEY,
  site_key TEXT NOT NULL,       -- dominio normalizzato
  source TEXT NOT NULL,         -- passwords, username, breach, email, mailbox, manual
  identity_id INTEGER REFERENCES identity(id) ON DELETE CASCADE,
  url_enc BLOB,
  certainty TEXT NOT NULL,      -- certain, likely, to_check
  ownership TEXT NOT NULL DEFAULT 'unknown',  -- unknown, mine, not_mine
  sensitive INTEGER NOT NULL DEFAULT 0,
  first_seen INTEGER NOT NULL,
  last_seen INTEGER NOT NULL,
  UNIQUE (site_key, source, identity_id)
);

CREATE TABLE removal_case (
  id INTEGER PRIMARY KEY,
  site_key TEXT NOT NULL,
  kind TEXT NOT NULL,           -- delete, access, page, unsubscribe
  state TEXT NOT NULL,
  sent_at INTEGER,
  due_at INTEGER,
  closed_at INTEGER,
  closed_by TEXT                -- check, user
);

CREATE TABLE case_event (
  id INTEGER PRIMARY KEY,
  case_id INTEGER NOT NULL REFERENCES removal_case(id) ON DELETE CASCADE,
  at INTEGER NOT NULL,
  what TEXT NOT NULL,
  note_enc BLOB
);
```

I risultati dello stesso sito provenienti da fonti diverse compaiono in una sola riga.

### 6.2 Verifica dell'email

Prospicio non ha un server, quindi non può spedire un codice. Metodi:

- **Google**: OAuth per app desktop con PKCE, porta locale temporanea, solo `openid email`. Accetta solo `email_verified = true`.
- **Microsoft**: stesso flusso, limitato agli account personali. Non considerare il solo claim `email` come prova: verifica sulla documentazione aggiornata quale identificativo è affidabile.
- **Altra casella**: accesso IMAP con password per app, usata una volta e mai salvata.

Per Google e Microsoft devi registrare tu un'app nelle rispettive console. Gli identificativi pubblici possono stare nel codice, eventuali segreti no.

Per la milestone M1 basta IMAP. Google e Microsoft arrivano in M4, prima della versione pubblica.

### 6.3 Regole

- Nessun dato personale in log, errori, argomenti da riga di comando o nomi di file.
- TLS sempre verificato. Nessuna opzione per disattivarlo.
- I link esterni si aprono solo se `https`. Mai comporre comandi di shell con testo proveniente da fuori.
- Testi e link provenienti da liste esterne sono dati non affidabili: niente HTML, lunghezza massima, dominio mostrato prima di aprire.
- **Elimina tutti i miei dati** nelle Impostazioni rimuove database, chiave e credenziali.
- Esportazione delle pratiche in Markdown, solo su richiesta.

---

## 7. Database delle cancellazioni

Fonte: [JustDeleteMe](https://github.com/jdm-contrib/jdm), `_data/sites.json`, licenza MIT, 2.698 voci.

| Difficoltà | Voci | Etichetta | Azione principale |
| --- | --- | --- | --- |
| `easy` | 1.374 | Facile | Apri la pagina |
| `medium` | 275 | Media | Apri la pagina con i passaggi |
| `hard` | 857 | Difficile | Prepara l'email, altrimenti passaggi |
| `impossible` | 178 | Non prevista | Spiega e prepara la richiesta GDPR |
| `limited` | 14 | Limitata | Spiega il limite |

Dettagli utili:

- 482 voci hanno già un indirizzo `email`;
- 117 hanno le note in italiano (`notes_it`), le altre in gran parte in inglese. Mostra l'italiano se c'è, altrimenti l'originale con l'etichetta "Istruzioni in inglese";
- 258 dei 691 siti WhatsMyName corrispondono per dominio a una voce JustDeleteMe. Per gli altri serve il percorso generico.

**Percorso generico**, quando il sito non è in elenco: apri il sito, spiega di cercare Impostazioni, Account, Elimina; poi offri la richiesta GDPR. L'indirizzo privacy lo inserisci tu dopo averlo letto nell'informativa del sito. Prospicio non inventa mai un indirizzo.

### 7.1 Come distribuire i dati

`cargo run -p xtask -- data` scarica le liste da un commit fissato, le valida, le normalizza e genera un unico file binario compatto.

- WhatsMyName è **CC BY-SA 4.0**: tieni i dati derivati in un file separato dal codice, con attribuzione, link, indicazione delle modifiche e stessa licenza. Il codice resta MIT.
- JustDeleteMe è MIT: conserva la nota di copyright.
- Raccogli tutto in `THIRD_PARTY_NOTICES.md` e nella schermata Informazioni.
- Gli aggiornamenti dei dati arrivano con una nuova versione dell'app. In 1.0 nessun download automatico.

---

## 8. Pratiche

### 8.1 Stati

```text
Da fare ──> In corso ──> Inviata ──> In attesa ──> Da verificare ──> Conclusa
                                        │                │
                                        ├──> Scaduta     └──> Ancora presente ──> In corso
                                        └──> Rifiutata
```

- **Inviata**: la imposti tu con "L'ho inviata". Aprire il programma di posta non basta.
- **Scadenza**: un mese dalla ricezione, calcolato prudentemente dalla data di invio. Il sito può comunicare una proroga di altri due mesi: pulsante "Hanno chiesto più tempo".
- **Scaduta**: Prospicio prepara un sollecito e mostra il link al Garante per la protezione dei dati personali.
- **Da verificare**: ripete il controllo della fonte. Se il profilo non risponde più come presente, diventa "Conclusa, verificata". Per le fonti non ripetibili chiede a te e scrive "Conclusa, confermata da te".
- Un sito non raggiungibile non è una prova di cancellazione.

### 8.2 Preparazione dell'email

Anteprima completa e modificabile, poi tre possibilità: **Apri nella posta** (`mailto:`), **Copia**, **Salva .eml**. Se il testo è troppo lungo per `mailto:`, usa copia o `.eml`.

La richiesta contiene solo i dati necessari a riconoscere l'account: email o username. Telefono e indirizzo si aggiungono a mano.

### 8.3 Modello: cancellazione

```text
Oggetto: Richiesta di cancellazione dei dati personali (art. 17 GDPR)

Buongiorno,

vi chiedo di cancellare l'account e i dati personali collegati a:
{identificativi}

La richiesta si basa sull'art. 17 del Regolamento (UE) 2016/679. Dove il trattamento
si fonda sul mio consenso, con questa email lo revoco.

Vi chiedo inoltre di:
- informare della cancellazione i destinatari a cui avete comunicato i dati (art. 19);
- indicarmi quali dati dovete eventualmente conservare, per quale motivo e per quanto tempo.

Attendo riscontro entro un mese dal ricevimento, come previsto dall'art. 12, par. 3.
Se vi serve verificare la mia identità, indicatemi il modo meno invasivo.

Cordiali saluti,
{nome}
```

### 8.4 Modello: origine e destinatari

```text
Oggetto: Richiesta di accesso ai dati personali (art. 15 GDPR)

Buongiorno,

vi chiedo se trattate dati personali collegati a:
{identificativi}

In caso affermativo, vi chiedo:
- una copia dei dati;
- le finalità del trattamento e il periodo di conservazione;
- da dove avete ottenuto i dati, se non li ho forniti io;
- a quali destinatari li avete comunicati o ceduti, indicandoli per nome.

Attendo riscontro entro un mese dal ricevimento, come previsto dall'art. 12, par. 3.

Cordiali saluti,
{nome}
```

I modelli sono un aiuto pratico, non una consulenza legale. Falli rileggere da una persona competente prima della versione pubblica. Prevedi le versioni in inglese e la scelta della lingua per ogni pratica.

---

## 9. Architettura

### 9.1 Workspace

```text
prospicio/
├─ Cargo.toml
├─ AGENTS.md  CLAUDE.md  HANDOFF.md  README.md  LICENSE  SECURITY.md  THIRD_PARTY_NOTICES.md
├─ crates/
│  ├─ prospicio-core/      nessuna dipendenza grafica
│  │  └─ src/
│  │     ├─ identity.rs    dati inseriti, normalizzazione, limiti
│  │     ├─ ownership.rs   verifica dell'email
│  │     ├─ scan/          motore, limiti, esiti
│  │     ├─ sources/       passwords, username, breaches, email, mailbox
│  │     ├─ removal/       catalogo, pratiche, modelli, scadenze
│  │     ├─ store/         SQLite, cifratura, migrazioni
│  │     └─ net.rs         client HTTP unico
│  └─ prospicio-app/       finestra rust-glass
│     └─ src/
│        ├─ main.rs        avvio, --tab, cattura schermate
│        ├─ app.rs         stato, messaggi, sovrapposizioni
│        ├─ theme.rs       palette Ink e sfondo
│        ├─ widgets.rs     righe, titoli, barra d'azione
│        ├─ i18n/          it.rs, en.rs
│        └─ pages/         search, accounts, breaches, web, cases
├─ data/                   liste normalizzate con le loro licenze
├─ xtask/                  aggiornamento e validazione dei dati
└─ tests/                  server HTTP locale e fixture
```

La UI non contiene regole di business. Tutto ciò che decide sta in `prospicio-core` ed è testabile senza finestra.

### 9.2 Dipendenze previste

Le versioni indicate sono quelle stabili pubblicate il 22 dicembre 2026. Verificale all'avvio.

| Crate | Versione | Uso |
| --- | --- | --- |
| `rust-glass` | 0.4.0 | Interfaccia |
| `tokio` | 1.55 | Rete asincrona, solo funzioni necessarie |
| `reqwest` | 0.13 | HTTP con rustls |
| `rusqlite` | 0.44 | Archivio, funzione `bundled` |
| `keyring` | 4.2 | Gestore credenziali |
| `serde`, `serde_json`, `toml`, `csv` | attuali | Dati |
| `chacha20poly1305`, `zeroize` | attuali | Cifratura e pulizia della memoria |
| `memchr` | attuale | Ricerca delle stringhe nelle risposte |

`rust-glass` è un progetto giovane: blocca la versione esatta (`=0.4.0`) e isola l'uso in `widgets.rs` e `theme.rs`, così un aggiornamento tocca pochi file. Richiede Rust 1.90 o successivo e una GPU con DirectX 12 o Vulkan.

Niente Tauri, WebView, Node o Python nel prodotto.

### 9.3 Flusso

```text
UI (thread grafico) ──Command──> motore (thread dedicato con runtime Tokio)
UI <──Event + Waker──────────────┘        ├─ rete
                                          └─ SQLite (un solo scrittore)
```

- Il thread grafico non fa mai rete, disco o cifratura.
- Come in Tergo, il motore invia messaggi con `mpsc` e sveglia la finestra con `Waker`. Eventi raggruppati, al massimo 20 risvegli al secondo.
- La UI legge istantanee già pronte, senza query durante il disegno.
- **Ferma** annulla le richieste in corso e conserva i risultati ottenuti.
- Un errore di una fonte diventa un esito visibile, mai un arresto dell'app.

```rust
pub enum Outcome {
    Found { certainty: Certainty },
    NotFound,
    Unverifiable(Reason), // bloccato, limite raggiunto, tempo scaduto, risposta inattesa
}
```

`Unverifiable` non viene mai trasformato in `NotFound`.

---

## 10. Prestazioni

Obiettivi da misurare sul PC di sviluppo in modalità ottimizzata. Sono traguardi, non risultati già ottenuti.

| Misura | Obiettivo |
| --- | --- |
| Avvio fino al primo fotogramma | meno di 500 ms |
| CPU a finestra ferma | 0% |
| Codice UI per fotogramma | meno di 2 ms |
| Memoria a riposo | meno di 150 MB |
| Primo risultato username | meno di 2 s |
| Ricerca username completa, connessione domestica | meno di 45 s |
| Scorrimento di 10.000 righe | nessun fotogramma oltre 16,7 ms |
| Eseguibile | meno di 25 MB, dati inclusi |

Come arrivarci:

- un solo client HTTP con riuso delle connessioni, HTTP/2, compressione;
- al massimo 48 richieste contemporanee, **1 per dominio**, tempo massimo 8 secondi, un solo nuovo tentativo e solo per errori di rete;
- lettura a flusso: ci si ferma appena l'esito è certo, massimo 512 KB per risposta;
- liste in formato binario generato in anticipo, senza JSON all'avvio;
- elenchi con sole righe visibili disegnate;
- scritture SQLite raggruppate in transazioni;
- niente `request_repaint()` continuo.

Profili di compilazione:

```toml
[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
panic = "abort"
strip = true
```

Tergo usa `target-cpu=native`, corretto per un eseguibile compilato sul proprio PC. Prospicio verrà scaricato da altri: le versioni pubblicate usano la destinazione x86-64 standard. `native` resta un'opzione per le compilazioni locali.

Con `panic = "abort"` un errore grave chiude il processo: le transazioni SQLite devono garantire che al riavvio i dati siano integri.

---

## 11. Casi da gestire

| Caso | Comportamento |
| --- | --- |
| Nessuna connessione | Messaggio unico, dati salvati consultabili |
| Molti siti bloccano | "Molti siti non hanno risposto. Riprova tra qualche ora." |
| Username molto comune | Avviso prima della ricerca: molti risultati saranno di altri |
| Username con meno di 4 caratteri | Chiede conferma |
| Sito scomparso | "Il sito non esiste più", senza pratica |
| Stesso sito da tre fonti | Una riga con tre motivi |
| Non riesci più ad accedere all'account | Percorso dedicato via email, senza promettere l'esito |
| App chiusa durante la ricerca | Alla riapertura mostra i risultati parziali e offre di riprendere |
| CSV con formato sconosciuto | Spiega i formati accettati, senza mostrare il contenuto |
| Chiave HIBP errata | "La chiave non è valida", con link alle Impostazioni |
| Orologio di sistema errato | Le scadenze usano le date registrate e non diventano negative |

---

## 12. Test e controlli

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p prospicio-app
```

Test obbligatori:

- **Riconoscimento**: server HTTP locale che simula presente, assente, blocco, 429, reindirizzamento, risposta lenta, risposta enorme e testo ambiguo.
- **Falsi positivi**: un sito che risponde sempre "presente" deve essere scartato.
- **Privacy**: importa un CSV con una password riconoscibile, poi cerca quella stringa in database, log ed errori. Non deve comparire.
- **Vincoli**: senza email verificata la ricerca viene rifiutata dal core, non solo dalla UI.
- **Rete**: i test falliscono se contattano un host diverso da `127.0.0.1`.
- **Pratiche**: tutte le transizioni, fine mese, anno bisestile, proroga.
- **Dati**: ogni voce ha indirizzi HTTPS validi, dominio coerente e campi obbligatori. Le voci non HTTPS vengono scartate con un resoconto.
- **Testi**: catalogo italiano e inglese con le stesse chiavi.
- **Schermate**: `PROSPICIO_CAPTURE=<cartella>` usa `rust_glass::headless::Headless` e salva ogni pagina con dati finti, in chiaro e scuro, a 1120 × 760 e 860 × 600.

Le prove sui siti reali sono manuali, solo con i tuoi dati, e non fanno parte della CI.

CI su GitHub Actions: Windows per compilazione e test, `cargo deny` per licenze e vulnerabilità. Le schermate richiedono una GPU: se il runner non la offre, restano un controllo locale.

---

## 13. File per gli agenti

`AGENTS.md` deve contenere, in italiano:

1. panoramica in cinque righe e struttura del workspace;
2. **il capitolo 2 di questo documento, copiato per intero**;
3. comandi del capitolo 12;
4. regole: nessuna dipendenza nuova senza motivazione, nessuna astrazione "per il futuro", misurare prima di ottimizzare, dichiarare i controlli non eseguiti;
5. protocollo: leggere `HANDOFF.md` all'inizio, aggiornarlo alla fine.

`CLAUDE.md` contiene solo il rimando ad `AGENTS.md`.

`HANDOFF.md` contiene stato attuale, decisioni prese, misure reali, problemi noti e prossimo passo. Mai dati personali o risultati di ricerche reali. Le note della macchina vanno in `HANDOFF.local.md`, ignorato da Git.

`.gitignore` include: `/target/`, `*.db`, `*.csv`, `*.eml`, `HANDOFF.local.md`, `/capture/`.

Git: un ramo per milestone, commit piccoli, unione tramite pull request.

---

## 14. Milestone

### M0: fondamenta

Workspace, tema Ink, barra laterale, cinque pagine con dati finti, cattura schermate, CI.

**Fatto quando**: l'app si apre in chiaro e scuro, le schermate mostrano la stessa famiglia visiva di Tergo e Lumen, a finestra ferma la CPU è a zero.

### M1: primi risultati veri

Archivio cifrato, dati del profilo, verifica tramite IMAP, importazione CSV, catalogo JustDeleteMe, scheda del sito.

**Fatto quando**: importi il tuo CSV, vedi i tuoi account e il pulsante apre la pagina di cancellazione corretta. Il test sulla password passa.

### M2: ricerca per username

Motore di rete, WhatsMyName, controllo dei falsi positivi, "È mio / Non è mio", interruzione e ripresa.

**Fatto quando**: con uno username inventato i risultati sono zero; con il tuo, almeno il 90% dei risultati "Trovato" porta a un profilo davvero esistente, controllato a mano. Prestazioni misurate e annotate.

### M3: pratiche, violazioni e web

Stati, scadenze, modelli, email, Have I Been Pwned, ricerche guidate, rimozione di pagine.

**Fatto quando**: una pratica percorre tutti gli stati, compresi scadenza e proroga, senza mai dichiarare una cancellazione non verificata.

### M4: email e pubblicazione

30 controlli email revisionati, accesso con Google e Microsoft, inglese, installer, README, prima versione pubblica.

**Fatto quando**: un'altra persona installa l'app e completa la prima ricerca senza aiuto. I modelli sono stati riletti.

### M5: dopo la 1.0

Casella di posta, disiscrizione, possibili abbonamenti, ricontrollo periodico su richiesta, altre piattaforme.

### Verifica preliminare, prima di M2

Prova `user-scanner` e una ricerca WhatsMyName **sui tuoi soli identificativi**. Scrivi prima un elenco di 20 account che sai di avere, poi conta quanti ne trova ogni fonte. Se username ed email insieme ne trovano meno di 8, dai priorità a password salvate e casella di posta.

---

## 15. Decisioni aperte

| Decisione | Proposta | Quando |
| --- | --- | --- |
| Visibilità del repository | Privato fino a M3, poi pubblico | M0 |
| Nome | Controllare che `prospicio` sia libero su GitHub, crates.io e come marchio | M0 |
| TrovAccount | Se esiste già codice, valutarne il riuso; altrimenti Prospicio lo sostituisce | M0 |
| Accento | Brace di Lumen al posto del blu di Tergo | M0 |
| Chiave HIBP | Facoltativa e personale | M3 |
| Firma dell'eseguibile | Senza firma Windows mostra un avviso: spiegarlo nel README | M4 |

---

## 16. Fonti

- Tergo: https://github.com/Andrea17982/tergo
- Lumen: https://github.com/Andrea17982/Lumen
- rust-glass (MIT o Apache-2.0): https://github.com/MasterKPG/rust-glass
- Guida rust-glass: https://github.com/MasterKPG/rust-glass/blob/main/crates/rust-glass/GUIDE.md
- WhatsMyName (CC BY-SA 4.0): https://github.com/WebBreacher/WhatsMyName
- JustDeleteMe (MIT): https://github.com/jdm-contrib/jdm
- user-scanner (MIT): https://github.com/kaifcodec/user-scanner
- Have I Been Pwned, API: https://haveibeenpwned.com/API/v3
- Garante, diritti degli interessati: https://www.garanteprivacy.it/Regolamentoue/diritti-degli-interessati
- Registro pubblico delle opposizioni: https://registrodelleopposizioni.it
