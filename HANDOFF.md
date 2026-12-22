# Prospicio, stato del lavoro

Ultimo aggiornamento: 22 dicembre 2026.

## Stato

Versione 1.4.1. Le tappe da 0 a 5 della specifica sono scritte, con le differenze elencate qui sotto.

## Decisioni prese dopo la specifica

- Nessun limite al numero di email, username e nomi.
- Icona: l'investigatore della navigazione in incognito.
- **Elimina** prova prima da solo: cerca l'indirizzo privacy (catalogo, poi informativa del sito) e prepara o invia la richiesta. Se non può, guida la persona; se il sito è guasto, elenca le alternative.
- L'invio senza chiedere è spento finché la persona non lo attiva, e vale solo per indirizzi sicuri (`Contact::sure`).
- I domini che spediscono newsletter per altri (`RELAYS` in `contact.rs`) non sono account. Caso di partenza: `vresp.com`, che risponde con l'errore Cloudflare 1014.
- Accesso Microsoft non incluso: non è stata trovata una conferma affidabile che l'email restituita sia verificata. Chi usa Outlook verifica un altro indirizzo.
- Accesso Google disponibile solo se si compila con `PROSPICIO_GOOGLE_CLIENT_ID` e `PROSPICIO_GOOGLE_CLIENT_SECRET`.
- I controlli email sono 12 e non 30: sono entrati solo quelli provati uno per uno.
- **Scheda ricostruita** (`sources/dossier.rs`): richiesta che partiva da nome, città e username di chiunque. Limitata a email verificate e profili confermati, perché altrimenti servirebbe a schedare altre persone. Dalla 1.3.0 è un modulo che si riempie da solo. Niente archivi rubati e niente accesso non ufficiale alle rubriche condivise.
- **Verifica del telefono**: scartata. Un SMS richiede un servizio a pagamento con un server, e le fonti sulle violazioni non offrono una ricerca per numero. Il telefono si confronta soltanto.
- **Email su GitHub**: il profilo pubblico la nasconde a chi non accede. Si usano i commit pubblici, che GitHub collega all'account proprietario dell'email.

- **Sul web** rimossa il 22 dicembre 2026 perché inutile a chi usa l'app: niente più ricerche pronte, link di Google o rimozione di pagine. `CaseKind::Page` resta solo per leggere le pratiche già in archivio.
- **Cancellazione da più caselle**: parte da ogni email collegata al sito che ha una casella collegata, con lo stesso testo che le elenca tutte. `CaseData::sent_from` ricorda da dove è partita, così un invio riuscito a metà si completa senza doppioni. Le richieste di accesso partono da una casella sola.
- **I tuoi dati** è diviso in gruppi. Chiusi e nascosti si salvano nell'archivio (`Groups`).
- **Schermi larghi**: da 1100 punti di spazio libero (`WIDE` in `widgets.rs`) le pagine passano a due colonne, fino a 1520 punti. Le schermate comprendono anche 2560 × 1400.

## Misure

PC di sviluppo, Windows 11, versione release, 22 dicembre 2026.

| Cosa | Risultato | Obiettivo |
| --- | --- | --- |
| Eseguibile | 15,4 MB | 25 MB |
| Comparsa della finestra | circa 0,1 s, 1,6 s al primo avvio | 0,5 s |
| CPU a finestra ferma | da 16 a 63 ms in 15 s | 0% |
| Memoria a riposo | circa 150 MB, 199 MB al primo avvio | 150 MB |
| Interfaccia con 10.000 righe | 0,53 ms per fotogramma, build di debug | 2 ms |
| Ricerca, username inventato | 551 controlli in 12,9 s, 0 falsi positivi, 250 senza risposta | 45 s |
| Ricerca, username comune | 28,2 s | 45 s |

Le due ricerche precedono l'esclusione delle copie d'archivio da WhatsMyName.

Ricerca del contatto privacy, 29 siti reali: trovato in 18, di cui 11 sicuri. Di solito meno di 3 secondi, fino a 24 se il sito non risponde.

Scheda ricostruita: circa 2,5 secondi con un'email di prova.

## Non verificato

- Accesso IMAP, invio SMTP (anche da più caselle) e disiscrizione con una casella reale.
- Precisione con username reali del proprietario (obiettivo 90%).
- Have I Been Pwned con una chiave reale.
- Conferma di un profilo con il codice su un sito reale.
- Lettore di schermo e scala DPI diversa dal 100%.
- Revisione legale dei testi GDPR.

## Prossimo passo

Provare il percorso completo con una casella reale: verifica, newsletter, disiscrizione, invio di una richiesta a un proprio indirizzo.

Mai dati personali o risultati di ricerche reali in questo file.

## Documentazione GitHub · 22 dicembre 2026

README bilingue con schermate di esempio, ricerca e verifica di cancellazione. Entrambe le versioni usano assets/hero.svg con l’investigatore di assets/prospicio.svg e senza numero di versione.

## Lingue e schermate · 1.4.1

La preferenza esplicita salvata nell’archivio ha la precedenza. In sua assenza l’interfaccia e le nuove pratiche usano la lingua di Windows (IT oppure EN). Le pratiche esistenti conservano la propria lingua. Con `PROSPICIO_CAPTURE` e `PROSPICIO_README=1` si generano le quattro schermate Account in italiano e inglese, chiare e scure, con dati fittizi. Convertire i BMP in PNG per docs/.
