# Dati e componenti di terze parti

## Dati

- **WhatsMyName**, di Micah Hoffman e collaboratori, [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Il file derivato `data/whatsmyname.bin` mantiene la stessa licenza. [Modifiche](data/README.md).
- **JustDeleteMe**, licenza MIT. [Testo della licenza](data/LICENSE-justdeleteme.txt).
- **Have I Been Pwned**: i dati sulle violazioni sono CC BY 4.0, di [haveibeenpwned.com](https://haveibeenpwned.com/). Prospicio li richiede solo con la tua chiave e non li distribuisce.
- **XposedOrNot**: violazioni mostrate nella Scheda ricostruita, da [xposedornot.com](https://xposedornot.com/). Prospicio usa l'API gratuita per uso personale e non ne distribuisce i dati.

## Codice

L'interfaccia usa [rust-glass](https://github.com/MasterKPG/rust-glass) (MIT o Apache-2.0). L'elenco completo delle dipendenze è in `Cargo.lock`; le licenze ammesse sono in `deny.toml` e vengono controllate a ogni modifica.

Palette e struttura della finestra riprendono [Lumen](https://github.com/Andrea17982/Lumen) e [Tergo](https://github.com/Andrea17982/tergo).

Prospicio è indipendente dai progetti e dai servizi citati.
