//! El reloj solar puede saltar al dormir. Los plazos de la simulación
//! (combate, hambre, hornos, cultivos) siempre usan el tick real.
use super::{Game, Location, Zone};

const DAWN: u16 = 6 * 60;
const DUSK: u16 = 18 * 60;
const WAKE_HOUR: u64 = 8;

impl Game {
    fn day_ticks(&self) -> u64 {
        self.state.rules.hz * self.state.rules.day_seconds
    }

    fn solar_ticks(&self) -> u64 {
        self.state.tick + self.state.skipped_ticks + self.day_ticks() * 34 / 100
    }

    pub(super) fn phase(&self) -> f32 {
        let day = self.day_ticks();
        (self.solar_ticks() % day) as f32 / day as f32
    }

    pub(super) fn clock(&self) -> (u64, u16) {
        let now = self.solar_ticks();
        let day = self.day_ticks();
        (1 + now / day, ((now % day) * 1440 / day) as u16)
    }

    fn is_night(&self) -> bool {
        !(DAWN..DUSK).contains(&self.clock().1)
    }

    pub(super) fn use_bed(&mut self, name: &str, bed: Location) {
        self.player_mut(name).spawn = bed;
        if bed.zone != Zone::Surface {
            self.session(name).notice = Some("En cuevas la cama solo fija la reaparición".into());
            return;
        }
        if !self.is_night() {
            self.session(name).notice = Some("Podrás dormir cuando anochezca".into());
            return;
        }
        let session = self.session(name);
        session.sleeping = true;
        session.work = None;
        session.chest = None;
        self.check_sleep();
        if self.online[name].sleeping {
            let (asleep, total) = self.sleep_count();
            for (n, s) in &mut self.online {
                let p = &self.state.players[n];
                if p.hp > 0 && p.loc.zone == Zone::Surface {
                    let hint = if s.sleeping {
                        "Muévete para levantarte"
                    } else {
                        "Usa una cama para saltar la noche"
                    };
                    s.notice = Some(format!("Dormidos {asleep}/{total} · {hint}"));
                }
            }
        }
    }

    fn sleep_count(&self) -> (usize, usize) {
        let mut total = 0;
        let mut asleep = 0;
        for (n, p) in self.active() {
            if p.loc.zone == Zone::Surface {
                total += 1;
                asleep += usize::from(self.online[n].sleeping);
            }
        }
        (asleep, total)
    }

    pub(super) fn wake(&mut self, name: &str, message: &str) {
        let session = self.session(name);
        session.sleeping = false;
        session.notice = Some(message.into());
    }

    pub(super) fn check_sleep(&mut self) {
        if !self.online.values().any(|s| s.sleeping) {
            return;
        }
        // Una cama puede quedar bloqueada o desmontarse mientras esperamos.
        let sleepers: Vec<_> = self
            .online
            .iter()
            .filter(|(_, s)| s.sleeping)
            .map(|(n, _)| n.clone())
            .collect();
        for n in &sleepers {
            let bed = self.player(n).spawn;
            if !self.is_night() {
                self.wake(n, "Ha amanecido");
            } else if !self.reachable(n, bed) || self.tile(bed).object.as_deref() != Some("bed") {
                self.wake(n, "Ya no puedes usar la cama");
            }
        }
        let (asleep, total) = self.sleep_count();
        if asleep == 0 || asleep != total {
            return;
        }
        let day = self.day_ticks();
        let now = self.solar_ticks() % day;
        let morning = (day * WAKE_HOUR).div_ceil(24);
        // Tras medianoche el amanecer pertenece al día que ya ha empezado.
        self.state.skipped_ticks += (day + morning - now) % day;
        for n in sleepers {
            self.wake(&n, "Has dormido hasta la mañana");
        }
    }
}
