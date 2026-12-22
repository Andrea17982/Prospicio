# Dati incorporati

| File | Origine | Licenza |
| --- | --- | --- |
| `whatsmyname.bin` | [WhatsMyName](https://github.com/WebBreacher/WhatsMyName), commit `abcb19d` | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) |
| `justdeleteme.bin` | [JustDeleteMe](https://github.com/jdm-contrib/jdm), commit `1badf09` | [MIT](LICENSE-justdeleteme.txt) |
| `email/*.toml` | Scritti per Prospicio | MIT |

**Modifiche a WhatsMyName**: formato binario, scartate le voci disattivate, non HTTPS e le copie d'archivio, tolti gli username di esempio, aggiunto il segnale per le categorie delicate. Il file derivato resta sotto CC BY-SA 4.0.

**Modifiche a JustDeleteMe**: formato binario, conservati solo i campi usati e le note in italiano e inglese, scartate le voci senza un indirizzo HTTPS.

Per rigenerarli: `cargo run -p xtask -- data`.

## Controlli email

Un controllo entra in `email/` solo se il sito risponde senza inviare messaggi, creare account o contare un tentativo di accesso. Ogni voce riporta la data di revisione. Le voci attuali sono state provate il 22 dicembre 2026 con indirizzi `example.com` e indirizzi inventati. Per Gravatar e keys.openpgp.org è stata osservata solo la risposta "assente"; quella "presente" segue la documentazione.
