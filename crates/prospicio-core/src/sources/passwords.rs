//! Password salvate: dal CSV esportato si leggono solo sito e nome utente.
//! La colonna della password non viene copiata in nessuna struttura, log o errore.

use std::ops::Range;
use std::path::Path;

use zeroize::Zeroizing;

const MAX_FILE: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CsvError {
    Unreadable,
    UnknownFormat,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    pub host: String,
    pub username: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Import {
    pub logins: Vec<Login>,
    /// Righe di altri nomi utente: si mostra solo il numero, potrebbero essere di un familiare.
    pub others: usize,
}

/// Posizioni dei campi di una riga, senza copiarne il contenuto.
fn next_row(data: &[u8], pos: &mut usize) -> Option<Vec<Range<usize>>> {
    if *pos >= data.len() {
        return None;
    }
    let mut fields = Vec::new();
    loop {
        if data.get(*pos) == Some(&b'"') {
            let start = *pos + 1;
            let mut i = start;
            while i < data.len() {
                if data[i] == b'"' {
                    if data.get(i + 1) != Some(&b'"') {
                        break;
                    }
                    i += 1;
                }
                i += 1;
            }
            fields.push(start..i.min(data.len()));
            *pos = (i + 1).min(data.len());
            while *pos < data.len() && !matches!(data[*pos], b',' | b'\n') {
                *pos += 1;
            }
        } else {
            let start = *pos;
            while *pos < data.len() && !matches!(data[*pos], b',' | b'\n') {
                *pos += 1;
            }
            let end = if *pos > start && data[*pos - 1] == b'\r' { *pos - 1 } else { *pos };
            fields.push(start..end);
        }
        match data.get(*pos) {
            Some(b',') => *pos += 1,
            Some(_) => {
                *pos += 1;
                return Some(fields);
            }
            None => return Some(fields),
        }
    }
}

fn text(data: &[u8], range: &Range<usize>) -> String {
    String::from_utf8_lossy(&data[range.clone()]).replace("\"\"", "\"").trim().to_string()
}

/// `mine` riceve il nome utente in minuscolo e dice se appartiene al profilo.
pub fn parse(data: &[u8], mine: impl Fn(&str) -> bool) -> Result<Import, CsvError> {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    let mut pos = 0;
    let header = next_row(data, &mut pos).ok_or(CsvError::UnknownFormat)?;
    let column =
        |names: &[&str]| header.iter().position(|r| names.contains(&text(data, r).to_lowercase().as_str()));
    let (Some(url), Some(user)) = (column(&["url", "login_uri"]), column(&["username", "login_username"]))
    else {
        return Err(CsvError::UnknownFormat);
    };
    let mut out = Import::default();
    while let Some(row) = next_row(data, &mut pos) {
        let (Some(u), Some(n)) = (row.get(url), row.get(user)) else {
            continue;
        };
        let site = text(data, u);
        // Bitwarden può elencare più indirizzi separati da virgola.
        let Some(host) = site.split(',').next().and_then(crate::domain::host_of) else {
            continue;
        };
        let username = text(data, n);
        if username.is_empty() || !mine(&username.to_lowercase()) {
            out.others += 1;
            continue;
        }
        let login = Login { host, username };
        if !out.logins.contains(&login) {
            out.logins.push(login);
        }
    }
    Ok(out)
}

pub fn import(path: &Path, mine: impl Fn(&str) -> bool) -> Result<Import, CsvError> {
    let size = std::fs::metadata(path).map_err(|_| CsvError::Unreadable)?.len();
    if size > MAX_FILE {
        return Err(CsvError::UnknownFormat);
    }
    let data = Zeroizing::new(std::fs::read(path).map_err(|_| CsvError::Unreadable)?);
    parse(&data, mine)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_formats() {
        let files = [
            "name,url,username,password,note\r\nEsempio,https://www.esempio.it/login,Prova@esempio.it,\"a,\"\"b\n\",\r\n",
            "\"url\",\"username\",\"password\",\"httpRealm\"\n\"https://esempio.it\",\"prova@esempio.it\",\"x\",\"\"\n",
            "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n,,login,E,,,0,\"https://esempio.it,https://b.it\",prova@esempio.it,x,\n",
        ];
        for f in files {
            let r = parse(f.as_bytes(), |u| u == "prova@esempio.it").unwrap();
            assert_eq!(r.logins.len(), 1, "{f}");
            assert_eq!(r.logins[0].host, "esempio.it");
        }
    }

    #[test]
    fn other_people_are_only_counted() {
        let r =
            parse(b"url,username,password\nhttps://a.it,altro,x\nhttps://b.it,io,y", |u| u == "io").unwrap();
        assert_eq!((r.logins.len(), r.others), (1, 1));
        assert!(!format!("{r:?}").contains("altro"));
    }

    #[test]
    fn unknown_format() {
        assert_eq!(parse(b"a,b\n1,2", |_| true), Err(CsvError::UnknownFormat));
        assert_eq!(parse(b"", |_| true), Err(CsvError::UnknownFormat));
    }
}
