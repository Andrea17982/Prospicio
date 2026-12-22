//! Pagine esterne che la persona apre nel browser. Prospicio non ne legge il contenuto.

pub const GOOGLE_REMOVAL: &str = "https://support.google.com/websearch/troubleshooter/3111061";
pub const GARANTE: &str =
    "https://www.garanteprivacy.it/home/diritti/come-agire-per-tutelare-i-tuoi-dati-personali";
/// Rubriche condivise: qui si chiede di togliere il proprio numero.
pub const PHONE_BOOKS: [(&str, &str); 3] = [
    ("Truecaller", "https://www.truecaller.com/unlisting"),
    ("Getcontact", "https://getcontact.com/manage"),
    ("Sync.me", "https://sync.me/unsubscribe/"),
];
pub const XPOSED_SITE: &str = "https://xposedornot.com/";
pub const HIBP_SITE: &str = "https://haveibeenpwned.com/";
