//! Máquina de estados de una sesión de grabación y manejo de pausas.
//!
//! Dos piezas independientes y 100 % testeables sin tocar el sistema:
//!
//! * [`State`]: qué transiciones son válidas (no se puede pausar en `Idle`).
//! * [`PauseClock`]: remapea los timestamps (PTS) del stream para que los
//!   tramos pausados desaparezcan del video final, sin huecos ni saltos.

use std::time::Duration;

use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Countdown { remaining: u8 },
    Recording,
    Paused,
    Finalizing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Start { countdown_secs: u8 },
    Tick,
    Pause,
    Resume,
    Stop,
    Finalized,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("transición inválida: {command:?} estando en {state:?}")]
pub struct TransitionError {
    pub state: State,
    pub command: Command,
}

impl State {
    /// Aplica un comando y devuelve el nuevo estado. Es una función pura:
    /// no muta nada, no hace IO. Los efectos los dispara quien la llama.
    pub fn apply(self, command: Command) -> Result<State, TransitionError> {
        use Command as C;
        use State::*;

        match (self, command) {
            (Idle, C::Start { countdown_secs: 0 }) => Ok(Recording),
            (Idle, C::Start { countdown_secs }) => Ok(Countdown {
                remaining: countdown_secs,
            }),
            (Countdown { remaining: 0 | 1 }, C::Tick) => Ok(Recording),
            (Countdown { remaining }, C::Tick) => Ok(Countdown {
                remaining: remaining - 1,
            }),
            // Cancelar durante la cuenta regresiva no genera archivo.
            (Countdown { .. }, C::Stop) => Ok(Idle),
            (Recording, C::Pause) => Ok(Paused),
            (Paused, C::Resume) => Ok(Recording),
            (Recording | Paused, C::Stop) => Ok(Finalizing),
            (Finalizing, C::Finalized) => Ok(Idle),
            (state, command) => Err(TransitionError { state, command }),
        }
    }

    pub fn is_capturing(self) -> bool {
        matches!(self, State::Recording | State::Paused)
    }
}

/// Remapea PTS de captura a PTS de salida descontando los tramos pausados.
///
/// Guardamos los *gaps* cerrados `[inicio, fin)` más el gap abierto (si hay
/// pausa en curso). Un frame cuyo PTS cae dentro de un gap se descarta; el
/// resto se corre hacia atrás la suma de los gaps que terminaron antes.
///
/// Por qué por intervalos y no un simple contador: los buffers de SCK llegan
/// con latencia. Un frame capturado ANTES de pausar puede llegar DESPUÉS de
/// llamar a `pause()`; con el PTS real lo clasificamos bien igual.
#[derive(Debug, Default, Clone)]
pub struct PauseClock {
    closed: Vec<(Duration, Duration)>,
    open_since: Option<Duration>,
}

impl PauseClock {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_paused(&self) -> bool {
        self.open_since.is_some()
    }

    /// `now` en la misma línea de tiempo que los PTS del stream.
    pub fn pause(&mut self, now: Duration) {
        if self.open_since.is_none() {
            self.open_since = Some(now);
        }
    }

    pub fn resume(&mut self, now: Duration) {
        if let Some(start) = self.open_since.take() {
            self.closed.push((start, now.max(start)));
        }
    }

    /// `None` si el frame cae en un tramo pausado y hay que descartarlo.
    pub fn adjust(&self, pts: Duration) -> Option<Duration> {
        if self.open_since.is_some_and(|start| pts >= start) {
            return None;
        }

        let mut removed = Duration::ZERO;
        for &(start, end) in &self.closed {
            if pts >= end {
                removed += end - start;
            } else if pts >= start {
                return None;
            }
        }
        Some(pts - removed)
    }

    /// Tiempo total descartado por pausas ya cerradas.
    pub fn total_paused(&self) -> Duration {
        self.closed.iter().map(|&(s, e)| e - s).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn start_without_countdown_goes_straight_to_recording() {
        let s = State::Idle.apply(Command::Start { countdown_secs: 0 });
        assert_eq!(s, Ok(State::Recording));
    }

    #[test]
    fn countdown_ticks_down_then_records() {
        let mut s = State::Idle
            .apply(Command::Start { countdown_secs: 3 })
            .unwrap();
        assert_eq!(s, State::Countdown { remaining: 3 });
        s = s.apply(Command::Tick).unwrap();
        assert_eq!(s, State::Countdown { remaining: 2 });
        s = s.apply(Command::Tick).unwrap();
        s = s.apply(Command::Tick).unwrap();
        assert_eq!(s, State::Recording);
    }

    #[test]
    fn stopping_during_countdown_cancels_without_finalizing() {
        let s = State::Countdown { remaining: 2 };
        assert_eq!(s.apply(Command::Stop), Ok(State::Idle));
    }

    #[test]
    fn pause_resume_stop_full_cycle() {
        let mut s = State::Recording;
        s = s.apply(Command::Pause).unwrap();
        assert_eq!(s, State::Paused);
        s = s.apply(Command::Resume).unwrap();
        s = s.apply(Command::Stop).unwrap();
        assert_eq!(s, State::Finalizing);
        s = s.apply(Command::Finalized).unwrap();
        assert_eq!(s, State::Idle);
    }

    #[test]
    fn can_stop_while_paused() {
        assert_eq!(State::Paused.apply(Command::Stop), Ok(State::Finalizing));
    }

    #[test]
    fn invalid_transitions_are_rejected() {
        assert!(State::Idle.apply(Command::Pause).is_err());
        assert!(State::Idle.apply(Command::Stop).is_err());
        assert!(State::Recording.apply(Command::Resume).is_err());
        assert!(State::Finalizing.apply(Command::Pause).is_err());
        assert!(State::Recording
            .apply(Command::Start { countdown_secs: 0 })
            .is_err());
    }

    #[test]
    fn clock_without_pauses_is_identity() {
        let c = PauseClock::new();
        assert_eq!(c.adjust(secs(7)), Some(secs(7)));
    }

    #[test]
    fn frames_inside_pause_are_dropped_and_later_ones_shifted() {
        let mut c = PauseClock::new();
        c.pause(secs(10));
        c.resume(secs(15));

        assert_eq!(c.adjust(secs(9)), Some(secs(9)));
        assert_eq!(c.adjust(secs(12)), None);
        assert_eq!(c.adjust(secs(15)), Some(secs(10)));
        assert_eq!(c.adjust(secs(20)), Some(secs(15)));
    }

    #[test]
    fn multiple_pauses_accumulate() {
        let mut c = PauseClock::new();
        c.pause(secs(5));
        c.resume(secs(8)); // 3 s fuera
        c.pause(secs(20));
        c.resume(secs(22)); // 2 s fuera

        assert_eq!(c.total_paused(), secs(5));
        assert_eq!(c.adjust(secs(10)), Some(secs(7)));
        assert_eq!(c.adjust(secs(30)), Some(secs(25)));
    }

    #[test]
    fn open_pause_drops_everything_from_its_start() {
        let mut c = PauseClock::new();
        c.pause(secs(4));
        assert!(c.is_paused());
        assert_eq!(c.adjust(secs(3)), Some(secs(3)));
        assert_eq!(c.adjust(secs(4)), None);
        assert_eq!(c.adjust(secs(100)), None);
    }

    #[test]
    fn late_frame_captured_before_pause_is_still_kept() {
        // pause() se llamó en t=10, pero llega un buffer con PTS=9.8.
        let mut c = PauseClock::new();
        c.pause(secs(10));
        assert_eq!(
            c.adjust(Duration::from_millis(9_800)),
            Some(Duration::from_millis(9_800))
        );
    }

    #[test]
    fn double_pause_and_stray_resume_are_harmless() {
        let mut c = PauseClock::new();
        c.resume(secs(1)); // sin pausa previa: no-op
        c.pause(secs(2));
        c.pause(secs(3)); // ignorado, conserva el inicio original
        c.resume(secs(5));
        assert_eq!(c.total_paused(), secs(3));
    }
}
