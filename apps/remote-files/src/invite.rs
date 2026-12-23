//! L'invitation : une machine en invite une autre, l'autre accepte ou
//! refuse, et en cas d'accord chacune reçoit le code de l'autre.
//!
//! Ce qui protège :
//! - une invitation ne donne rien tant qu'elle n'est pas acceptée : le code de
//!   la machine invitée ne part qu'en réponse à un « Accepter » explicite, et
//!   celui de la machine qui invite seulement après, dans une requête qui
//!   porte déjà le code reçu ;
//! - une adresse n'a qu'une invitation en attente à la fois, et pas plus de
//!   [`PER_WINDOW`] par [`WINDOW`] ; au plus [`MAX_PENDING`] attendent en même
//!   temps, toutes adresses confondues ;
//! - sans réponse en [`TIMEOUT`], l'invitation tombe, comme un refus.

use std::net::IpAddr;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Le temps laissé pour répondre.
pub const TIMEOUT: Duration = Duration::from_secs(60);
/// Invitations permises par adresse, sur la fenêtre [`WINDOW`].
pub const PER_WINDOW: usize = 3;
pub const WINDOW: u64 = 600;
/// Invitations qui attendent en même temps, toutes adresses confondues.
pub const MAX_PENDING: usize = 3;

/// La réponse à une invitation : donnée une fois, par la notification ou
/// par la fenêtre, la première qui parle.
#[derive(Clone, Default)]
pub struct Answer(Arc<(Mutex<Option<bool>>, Condvar)>);

impl Answer {
    /// Répondre ; sans effet si c'est déjà fait ou si le temps est passé.
    pub fn give(&self, accepted: bool) {
        let mut a = self.0.0.lock().unwrap();
        if a.is_none() {
            *a = Some(accepted);
            self.0.1.notify_all();
        }
    }

    /// Attendre la réponse ; passé `limit`, c'est un refus, et une réponse
    /// tardive n'y change plus rien.
    pub fn wait(&self, limit: Duration) -> Option<bool> {
        let guard = self.0.0.lock().unwrap();
        let (mut guard, _) = self
            .0
            .1
            .wait_timeout_while(guard, limit, |a| a.is_none())
            .unwrap();
        let got = *guard;
        if got.is_none() {
            *guard = Some(false);
        }
        got
    }
}

/// Une invitation reçue, telle qu'on la présente à l'utilisateur.
#[derive(Clone)]
pub struct Invitation {
    pub id: u64,
    /// Le nom que la machine qui invite se donne.
    pub name: String,
    pub email: String,
    /// `ip:port` de la machine qui invite.
    pub addr: String,
    pub answer: Answer,
}

/// Les invitations reçues, par adresse : quand, et si l'une attend encore.
#[derive(Default, Debug)]
pub struct Limit {
    at: Vec<(IpAddr, u64)>,
    pending: Vec<IpAddr>,
}

impl Limit {
    /// Une invitation de `ip` peut-elle être présentée maintenant (`now` en
    /// secondes) ? Si oui, elle compte, et attend jusqu'à [`Limit::done`].
    pub fn allow(&mut self, ip: IpAddr, now: u64) -> bool {
        self.at.retain(|(_, t)| now < t + WINDOW);
        if self.pending.contains(&ip)
            || self.pending.len() >= MAX_PENDING
            || self.at.iter().filter(|(i, _)| *i == ip).count() >= PER_WINDOW
        {
            return false;
        }
        self.at.push((ip, now));
        self.pending.push(ip);
        true
    }

    /// L'invitation de `ip` a eu sa réponse.
    pub fn done(&mut self, ip: IpAddr) {
        self.pending.retain(|i| *i != ip);
    }
}

/// Les invitations acceptées dont on attend le code en retour : de quelle
/// adresse, quand. Chacune ne sert qu'une fois.
#[derive(Default, Debug)]
pub struct Accepted(Vec<(IpAddr, u64)>);

impl Accepted {
    pub fn add(&mut self, ip: IpAddr, now: u64) {
        self.0.retain(|(i, _)| *i != ip);
        self.0.push((ip, now));
    }

    /// Prendre l'acceptation de `ip`, si elle a moins de deux minutes.
    pub fn take(&mut self, ip: IpAddr, now: u64) -> bool {
        let fresh = self.0.iter().any(|(i, t)| *i == ip && now < t + 120);
        self.0.retain(|(i, _)| *i != ip);
        fresh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_cannot_flood_invitations() {
        let mut limit = Limit::default();
        let (a, b) = (IpAddr::from([10, 0, 0, 2]), IpAddr::from([10, 0, 0, 3]));
        assert!(limit.allow(a, 1000));
        // Une seule à la fois par adresse.
        assert!(!limit.allow(a, 1001));
        limit.done(a);
        assert!(limit.allow(a, 1002));
        limit.done(a);
        assert!(limit.allow(a, 1003));
        limit.done(a);
        // Trois en dix minutes, pas une de plus…
        assert!(!limit.allow(a, 1004));
        // … mais une autre adresse n'en pâtit pas.
        assert!(limit.allow(b, 1004));
        limit.done(b);
        // La fenêtre passée, `a` peut de nouveau.
        assert!(limit.allow(a, 1000 + WINDOW + 1));
    }

    #[test]
    fn few_invitations_wait_at_once() {
        let mut limit = Limit::default();
        for i in 0..MAX_PENDING as u8 {
            assert!(limit.allow(IpAddr::from([10, 0, 1, i]), 5));
        }
        assert!(!limit.allow(IpAddr::from([10, 0, 1, 200]), 5));
        limit.done(IpAddr::from([10, 0, 1, 0]));
        assert!(limit.allow(IpAddr::from([10, 0, 1, 200]), 5));
    }

    #[test]
    fn the_first_answer_wins_and_silence_is_no() {
        let a = Answer::default();
        let b = a.clone();
        std::thread::spawn(move || b.give(true));
        assert_eq!(a.wait(Duration::from_secs(5)), Some(true));
        a.give(false);
        assert_eq!(*a.0.0.lock().unwrap(), Some(true));
        let late = Answer::default();
        assert_eq!(late.wait(Duration::from_millis(20)), None);
        late.give(true);
        assert_eq!(*late.0.0.lock().unwrap(), Some(false));
    }

    #[test]
    fn an_acceptance_serves_once() {
        let mut ok = Accepted::default();
        let ip = IpAddr::from([10, 0, 0, 2]);
        ok.add(ip, 100);
        assert!(!ok.take(IpAddr::from([10, 0, 0, 3]), 101));
        assert!(ok.take(ip, 101));
        assert!(!ok.take(ip, 102));
        ok.add(ip, 100);
        assert!(!ok.take(ip, 300));
    }
}
