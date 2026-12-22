//! Pratiche: stati, transizioni e scadenze. Nessuna pratica si conclude senza una verifica
//! automatica o una conferma della persona, e i due casi restano distinti.

use serde::{Deserialize, Serialize};

use crate::dates::{DAY, add_months};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CaseKind {
    Delete,
    Access,
    /// Non si crea più: resta per le pratiche già in archivio.
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum State {
    Todo,
    InProgress,
    Sent,
    Waiting,
    Expired,
    Refused,
    ToVerify,
    StillPresent,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClosedBy {
    Check,
    User,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Start,
    /// Inviata: lo dichiara la persona, oppure il server di posta ha accettato il messaggio.
    MarkSent,
    AskedMoreTime,
    Refused,
    /// Il sito dice di aver cancellato, o la persona ha completato la procedura.
    SaysDone,
    CheckGone,
    CheckPresent,
    /// Conferma della persona, quando la fonte non si può ricontrollare.
    ConfirmDone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    YourTurn,
    Waiting,
    Closed,
}

/// Dati della pratica che contengono informazioni personali: salvati cifrati.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseData {
    pub url: Option<String>,
    pub address: Option<String>,
    pub english: bool,
    pub extended: bool,
    /// Caselle da cui il server di posta ha accettato l'ultima richiesta.
    #[serde(default)]
    pub sent_from: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    pub id: i64,
    pub site_key: String,
    pub kind: CaseKind,
    pub state: State,
    pub sent_at: Option<i64>,
    pub due_at: Option<i64>,
    pub closed_at: Option<i64>,
    pub closed_by: Option<ClosedBy>,
    pub data: CaseData,
}

impl State {
    pub const ALL: [State; 9] = [
        State::Todo,
        State::InProgress,
        State::Sent,
        State::Waiting,
        State::Expired,
        State::Refused,
        State::ToVerify,
        State::StillPresent,
        State::Done,
    ];

    pub fn group(self) -> Group {
        match self {
            State::Sent | State::Waiting => Group::Waiting,
            State::Done => Group::Closed,
            _ => Group::YourTurn,
        }
    }
}

impl Case {
    pub fn new(site_key: String, kind: CaseKind, data: CaseData) -> Case {
        Case {
            id: 0,
            site_key,
            kind,
            state: State::Todo,
            sent_at: None,
            due_at: None,
            closed_at: None,
            closed_by: None,
            data,
        }
    }

    /// Applica un'azione. `false` se non è ammessa nello stato attuale: la pratica non cambia.
    pub fn apply(&mut self, action: Action, now: i64) -> bool {
        use State::*;
        let open_request = matches!(self.state, Sent | Waiting | Expired);
        let next = match (action, self.state) {
            (Action::Start, Todo | Expired | Refused | StillPresent) => InProgress,
            (Action::MarkSent, Todo | InProgress | Expired | Refused | StillPresent) => {
                self.sent_at = Some(now);
                self.due_at = Some(add_months(now, 1));
                self.data.extended = false;
                self.data.sent_from.clear();
                Sent
            }
            (Action::AskedMoreTime, _) if open_request && !self.data.extended => {
                // Un mese più la proroga di altri due, dall'invio (art. 12, par. 3).
                self.due_at = self.sent_at.map(|s| add_months(s, 3));
                self.data.extended = true;
                Waiting
            }
            (Action::Refused, _) if open_request => Refused,
            (Action::SaysDone, Todo | InProgress | Sent | Waiting | Expired | Refused | StillPresent) => {
                ToVerify
            }
            (Action::CheckGone, ToVerify) => self.close(ClosedBy::Check, now),
            (Action::CheckPresent, ToVerify) => StillPresent,
            (Action::ConfirmDone, ToVerify) => self.close(ClosedBy::User, now),
            _ => return false,
        };
        self.state = next;
        true
    }

    fn close(&mut self, by: ClosedBy, now: i64) -> State {
        self.closed_at = Some(now);
        self.closed_by = Some(by);
        State::Done
    }

    /// Avanza con il passare del tempo. Un orologio tornato indietro non produce scadenze.
    pub fn tick(&mut self, now: i64) -> bool {
        let before = self.state;
        if matches!(self.state, State::Sent | State::Waiting) {
            if self.due_at.is_some_and(|due| now > due) {
                self.state = State::Expired;
            } else if self.sent_at.is_some_and(|s| now >= s + DAY) {
                self.state = State::Waiting;
            }
        }
        self.state != before
    }

    /// La richiesta è partita e si aspetta la risposta.
    pub fn is_waiting(&self) -> bool {
        self.state.group() == Group::Waiting
    }

    pub fn days_left(&self, now: i64) -> i64 {
        self.due_at.map_or(0, |d| ((d - now) / DAY).max(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::{civil, timestamp};

    fn case() -> Case {
        Case::new("esempio.it".into(), CaseKind::Delete, CaseData::default())
    }

    #[test]
    fn full_journey_with_extension_and_expiry() {
        let t0 = timestamp(2027, 1, 31);
        let mut c = case();
        assert!(c.apply(Action::Start, t0));
        assert!(c.apply(Action::MarkSent, t0));
        assert_eq!(civil(c.due_at.unwrap()), (2027, 2, 28));
        assert!(c.tick(t0 + DAY));
        assert_eq!(c.state, State::Waiting);
        assert!(c.apply(Action::AskedMoreTime, t0 + 2 * DAY));
        assert_eq!(civil(c.due_at.unwrap()), (2027, 4, 30));
        assert!(!c.apply(Action::AskedMoreTime, t0 + 3 * DAY), "una sola proroga");
        assert!(!c.tick(timestamp(2027, 3, 15)));
        assert!(c.tick(timestamp(2027, 5, 2)));
        assert_eq!(c.state, State::Expired);
        assert!(c.apply(Action::MarkSent, timestamp(2027, 5, 2)), "sollecito");
        assert!(c.apply(Action::SaysDone, timestamp(2027, 5, 9)));
        assert!(c.apply(Action::CheckPresent, timestamp(2027, 5, 9)));
        assert_eq!(c.state, State::StillPresent);
        assert!(c.apply(Action::Start, timestamp(2027, 5, 9)));
        assert!(c.apply(Action::SaysDone, timestamp(2027, 5, 10)));
        assert!(c.apply(Action::CheckGone, timestamp(2027, 5, 11)));
        assert_eq!((c.state, c.closed_by), (State::Done, Some(ClosedBy::Check)));
    }

    #[test]
    fn never_done_without_verification() {
        for state in State::ALL {
            for action in [Action::CheckGone, Action::ConfirmDone] {
                let mut c = case();
                c.state = state;
                let moved = c.apply(action, 0);
                assert_eq!(moved, state == State::ToVerify, "{state:?} {action:?}");
            }
            for action in [
                Action::Start,
                Action::MarkSent,
                Action::AskedMoreTime,
                Action::Refused,
                Action::SaysDone,
                Action::CheckPresent,
            ] {
                let mut c = case();
                c.state = state;
                if c.apply(action, 0) {
                    assert_ne!(c.state, State::Done);
                }
            }
        }
    }

    #[test]
    fn wrong_clock_is_harmless() {
        let t0 = timestamp(2027, 1, 10);
        let mut c = case();
        c.apply(Action::MarkSent, t0);
        assert!(!c.tick(t0 - 400 * DAY));
        assert_eq!(c.days_left(t0 + 400 * DAY), 0);
    }
}
