# Sicurezza

Segnala una vulnerabilità in privato da [Security → Report a vulnerability](https://github.com/Andrea17982/prospicio/security/advisories/new). Non includere dati personali reali.

## Cosa protegge Prospicio

- **Archivio**: i campi personali sono cifrati con XChaCha20-Poly1305. La chiave a 256 bit sta nel Gestore credenziali di Windows. Domini dei siti, date e stati non sono cifrati.
- **Password salvate**: dal CSV si leggono solo sito e nome utente. Un test cerca la password nell'archivio dopo ogni importazione.
- **Posta**: accesso in sola lettura e solo alle intestazioni. La password per app viene salvata nel Gestore credenziali solo se colleghi la casella.
- **Disiscrizione**: parte da sola solo verso indirizzi HTTPS pubblici e se il server di posta ha confermato la firma DKIM del messaggio.
- **Scheda ricostruita**: il motore la rifiuta senza un'email verificata. Invia le email verificate a XposedOrNot e alla ricerca dei commit di GitHub, la loro impronta SHA-256 a Gravatar e gli username, anche quelli dei profili collegati, a nove siti pubblici. Telefono, città, indirizzo, nascita, studi e lavoro non escono dal PC. Il risultato non viene salvato; restano cifrati solo il codice di conferma e l'elenco dei profili confermati.
- **Rete**: solo HTTPS, certificati sempre verificati, nessun reindirizzamento automatico.

## Cosa non protegge

Chi usa il tuo stesso account di Windows può aprire Prospicio e leggere i dati. I siti controllati vedono il tuo indirizzo IP e il dato cercato.
