//! Le cinque pagine. Leggono l'istantanea e restituiscono azioni: nessuna regola sta qui.

pub mod accounts;
pub mod breaches;
pub mod cases;
pub mod dossier;
pub mod search;
pub mod web;

use prospicio_core::engine::Snapshot;

use crate::app::{Act, View};
use crate::i18n::Text;
use crate::theme::Ink;

pub struct Page<'a> {
    pub s: &'a Snapshot,
    pub t: &'static Text,
    pub ink: &'a Ink,
    pub view: &'a mut View,
    pub acts: &'a mut Vec<Act>,
}
