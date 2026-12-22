# Istruzioni per gli agenti

Prospicio è un'app desktop per Windows, in Rust, che trova gli account di chi la usa e lo aiuta a cancellarli.
`crates/prospicio-core` contiene tutte le decisioni: fonti, archivio cifrato, motore, pratiche. Non dipende dalla grafica.
`crates/prospicio-app` è la finestra rust-glass: legge istantanee e invia comandi, senza regole proprie.
`xtask` rigenera i dati in `data/` da commit fissati. `assets/icona.cjs` rigenera icona e banner.
La specifica completa è in [PROSPICIO.md](PROSPICIO.md).

## Protocollo

Leggi [HANDOFF.md](HANDOFF.md) all'inizio e aggiornalo alla fine. Se una scelta contraddice i vincoli qui sotto, chiedi prima.

## Vincoli da non violare

Questi vincoli prevalgono su qualsiasi altra parte del documento.

1. **Solo i tuoi dati.** Un'installazione contiene un solo profilo. La ricerca si sblocca dopo aver verificato di possedere almeno un'email (6.2). Nessun limite al numero di email, username, nomi e numeri: decisione del 22 dicembre 2026.
2. **Nome, telefono e indirizzo non vengono mai cercati in automatico.** Servono al confronto nella Scheda ricostruita e il nome firma le tue richieste. Prospicio non raccoglie risultati per nome e non costruisce profili di persone.
3. **Niente raccolta di contenuti.** Di un account trovato si salvano sito, indirizzo della pagina, fonte e data. Mai foto, biografie, contatti, follower o collegamenti tra profili. Unica eccezione, la **Scheda ricostruita**: legge i campi pubblici dei soli profili che la persona ha dimostrato essere suoi (email verificata, account collegati su Gravatar o Keybase, commit GitHub fatti con quell'email, codice nel profilo). Serve almeno un'email verificata; nome, telefono, città e indirizzo si usano solo per il confronto sul PC. Legge anche i tipi di dato usciti nelle violazioni delle sue email verificate. Di un profilo non confermato mostra solo che esiste. Resta in memoria e non usa mai archivi rubati: decisione del 22 dicembre 2026.
4. **Nessun effetto collaterale durante la ricerca.** Vietato qualsiasi controllo che invii email o SMS, avvii un recupero password, crei un account o conti come tentativo di accesso.
5. **Nessuna elusione.** Niente proxy, rotazione IP, imitazione dell'impronta TLS di un browser o risoluzione di CAPTCHA. User-Agent onesto: `Prospicio/<versione> (+URL del repository)`. Un sito che blocca diventa "Non verificabile".
6. **Le password non entrano mai nell'app.** L'importazione da file legge solo sito e nome utente (5.2).
7. **Nessun invio senza consenso.** La prima richiesta viene mostrata per intero. Chi lo sceglie può far partire le successive premendo **Elimina**, solo verso un indirizzo privacy del catalogo o pubblicato dallo stesso sito; negli altri casi il testo viene mostrato. Una cancellazione parte da tutte le caselle collegate al sito, con lo stesso testo. Senza una casella collegata si usa il proprio programma di posta: decisione del 22 dicembre 2026.
8. **Nessun falso successo.** "Richiesta inviata" lo dichiari tu, oppure lo conferma il server di posta che ha accettato il messaggio. "Cancellato" appare solo dopo una verifica o una tua conferma, e l'interfaccia distingue i due casi.
9. **Categorie delicate protette.** I siti per adulti, di incontri, di salute e di politica sono esclusi dalla ricerca predefinita. Se li attivi, i risultati restano nascosti finché non premi **Mostra**.
10. **Mai allegare documenti d'identità in automatico.** Se un sito li chiede, Prospicio spiega come limitare i dati e lascia decidere te.

Il codice è aperto, quindi chi vuole può togliere questi freni. L'app non deve però fornire già pronto uno strumento per schedare altri: è il motivo dei vincoli 1, 2 e 3.

## Controlli

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p prospicio-app
```

Schermate con dati finti: `$env:PROSPICIO_CAPTURE="capture"; cargo run -p prospicio-app`.

Prova sui siti reali, manuale e solo con i tuoi username: `cargo run --release -p xtask -- probe`, poi scrivili uno per riga.

## Regole

- Nessuna dipendenza nuova senza una motivazione.
- Nessuna astrazione "per il futuro".
- Misura prima di ottimizzare.
- Dichiara i controlli che non hai eseguito.
- I testi stanno in `i18n.rs`, sempre in italiano e in inglese. Frasi brevi, niente punti esclamativi.
- I test non contattano host diversi da `127.0.0.1`.
