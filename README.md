# ![Prospicio · Windows](assets/hero.svg)

Prospicio trova gli account e le tracce che hai lasciato online, ti aiuta a cancellarli e segue ogni richiesta fino alla verifica finale. Tutto resta sul tuo PC: nessun server, nessun account, nessuna telemetria.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/account-scuro.png">
    <img src="docs/account.png" width="840" alt="Prospicio, elenco degli account trovati con dati di esempio">
  </picture>
</p>

## Prima ricerca

1. Scarica **Prospicio-Setup.exe** dalla [pagina delle versioni](https://github.com/Andrea17982/prospicio/releases/latest).
2. Aggiungi tutte le email, gli username e i nomi che usi. Non c'è un limite.
3. Verifica che almeno un'email sia tua, poi premi **Cerca**.

L'eseguibile non è firmato: Windows può mostrare un avviso. Scegli **Ulteriori informazioni**, poi **Esegui comunque**.

## Cosa può fare

| Se trova | Prospicio |
| --- | --- |
| Un account da cancellare | prova da solo: trova l'indirizzo privacy e invia la richiesta GDPR completa |
| Un account che devi chiudere tu | apre la pagina giusta tra oltre 2.600 siti e mostra i passaggi |
| Un sito guasto o senza contatti | ti dice cosa non va e cosa puoi ancora provare |
| Una newsletter | ti disiscrive con un clic, anche da tutte insieme |
| Una pagina che parla di te | prepara la richiesta al sito e ti guida alla rimozione da Google |

La prima richiesta la rivedi per intero. Poi puoi scegliere di farle partire subito quando premi **Elimina**.

Dopo l'invio segue le scadenze, prepara il sollecito e controlla se il profilo è sparito davvero.

## Dove cerca

Username su oltre 600 siti pubblici, password salvate esportate dal browser, casella di posta, violazioni note ed email registrate. Per nome, telefono e indirizzo prepara le ricerche e le apri tu nel browser.

Nessun programma trova tutto: a fine ricerca vedi anche quanti siti non hanno risposto.

## Scheda ricostruita

Compila i campi che vuoi e premi **Analizza e ricostruisci**. Prospicio parte dalla tua email verificata, trova i profili collegati e riempie il resto: nome, telefono, città, età, studi, lavoro. Dove non trova nulla scrive **Non rilevato**.

Se un dato online è diverso dal tuo te lo mostra, e segnala quali tipi di dato sono usciti in una violazione e in che anno. Legge solo profili che risultano tuoi e non usa archivi rubati.

## Solo per i tuoi dati

La ricerca parte dopo aver verificato una tua email. Prospicio non salva foto, contatti o biografie, non aggira blocchi e non legge mai le password. L'archivio è cifrato e la chiave resta nel Gestore credenziali di Windows.

La verifica usa una password per app, disponibile per Gmail, iCloud, Yahoo, Libero e altri. Le caselle Outlook e Hotmail non la accettano più: verifica un altro indirizzo.

## Compilazione

Servono Rust 1.90 o successivo, Windows SDK e una GPU con DirectX 12 o Vulkan.

```powershell
cargo build --release -p prospicio-app
```

Trovi l'eseguibile in `target\release\prospicio.exe`.

[Specifica](PROSPICIO.md) · [Sicurezza](SECURITY.md) · [Dati e licenze](THIRD_PARTY_NOTICES.md) · [Licenza MIT](LICENSE)
