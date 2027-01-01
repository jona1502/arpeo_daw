//! Untermenüs der Titelleiste ohne gpui: Inhalt, Auswahl, Verzögerung beim Überfahren, die
//! Toleranz beim schrägen Hinüberwandern und die Seite, auf der es aufklappt.

use std::path::PathBuf;
use std::time::Duration;

/// So lange ruht die Maus auf dem Eintrag, bis das Untermenü aufgeht.
pub const OPEN_DELAY: Duration = Duration::from_millis(150);
/// So lange bleibt es offen, wenn die Maus auf dem Weg dorthin andere Einträge streift.
pub const AIM_GRACE: Duration = Duration::from_millis(300);

/// Überlappung von Menü und Untermenü.
const OVERLAP: f32 = 4.0;
/// Spielraum über und unter dem Untermenü beim schrägen Hinüberwandern.
const AIM_SLACK: f32 = 20.0;

/// Was ein Eintrag eines Untermenüs tut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubAction {
    /// Öffnet das Projekt.
    OpenRecent(PathBuf),
    /// Meldet die fehlende Datei und bietet an, sie aus der Liste zu nehmen.
    MissingRecent(PathBuf),
    /// Leert die Liste der zuletzt benutzten Projekte.
    ClearRecent,
}

/// Eine Zeile eines Untermenüs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubRow {
    /// Erste Zeile.
    pub label: String,
    /// Zweite Zeile, gedämpft, leer ohne.
    pub detail: String,
    /// Hinweis beim Überfahren.
    pub hint: Option<String>,
    /// Grau, aber weiter anklickbar.
    pub dimmed: bool,
    /// Wirkung.
    pub action: SubAction,
}

/// Ein Eintrag eines Untermenüs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubEntry {
    /// Anklickbare Zeile.
    Row(SubRow),
    /// Trennlinie.
    Separator,
}

/// Ein Rechteck in Fenster Pixeln.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// Linke Kante.
    pub left: f32,
    /// Obere Kante.
    pub top: f32,
    /// Rechte Kante.
    pub right: f32,
    /// Untere Kante.
    pub bottom: f32,
}

impl Rect {
    /// Ob der Punkt darin liegt.
    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

/// Auf welcher Seite des Menüs das Untermenü steht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Rechts daneben, der Normalfall.
    Right,
    /// Links daneben, wenn rechts kein Platz ist.
    Left,
}

/// Linke Kante und Seite eines Untermenüs der Breite `width` neben `panel` in einem Fenster der
/// Breite `view`.
pub fn place(panel: Rect, width: f32, view: f32) -> (f32, Side) {
    let right = panel.right - OVERLAP;
    if right + width <= view {
        (right, Side::Right)
    } else {
        (panel.left + OVERLAP - width, Side::Left)
    }
}

/// Ob die Bewegung von `prev` nach `now` auf das Untermenü `sub` zielt: `now` liegt im Dreieck aus
/// `prev` und den Ecken der nahen Kante.
pub fn heading_to(prev: (f32, f32), now: (f32, f32), sub: Rect) -> bool {
    let (edge, away) = if prev.0 < sub.left {
        (sub.left, -1.0)
    } else if prev.0 > sub.right {
        (sub.right, 1.0)
    } else {
        return false;
    };
    // Ein Schritt ohne Weg nach vorn zielt nirgends hin.
    if (now.0 - prev.0) * away >= 0.0 {
        return false;
    }
    // Die Spitze etwas zurück, damit ein kleines Zittern nicht schließt.
    let apex = (prev.0 + 2.0 * away, prev.1);
    let a = (edge, sub.top - AIM_SLACK);
    let b = (edge, sub.bottom + AIM_SLACK);
    let cross =
        |p: (f32, f32), q: (f32, f32)| (q.0 - p.0) * (now.1 - p.1) - (q.1 - p.1) * (now.0 - p.0);
    let sides = [cross(apex, a), cross(a, b), cross(b, apex)];
    sides.iter().all(|s| *s >= 0.0) || sides.iter().all(|s| *s <= 0.0)
}

/// Die nächste wählbare Zeile aus `rows` ab `selected`, am Ende von vorn.
pub fn step(selected: Option<usize>, rows: &[usize], down: bool) -> Option<usize> {
    let next = match selected {
        Some(at) if down => rows.iter().find(|r| **r > at),
        Some(at) => rows.iter().rev().find(|r| **r < at),
        None => None,
    };
    let wrapped = if down { rows.first() } else { rows.last() };
    next.or(wrapped).copied()
}

#[derive(Clone, Copy, Debug)]
struct Pending {
    token: u64,
    row: usize,
    submenu: bool,
    aiming: bool,
}

/// Auswahl und offenes Untermenü eines Menüs. Zeilen sind Nummern der Menüeinträge.
#[derive(Debug, Default)]
pub struct MenuNav {
    /// Hervorgehobene Zeile des Menüs.
    pub selected: Option<usize>,
    /// Zeile, deren Untermenü offen ist.
    pub open: Option<usize>,
    /// Hervorgehobene Zeile im Untermenü.
    pub sub_selected: Option<usize>,
    pending: Option<Pending>,
    serial: u64,
    last: Option<(f32, f32)>,
}

impl MenuNav {
    /// Die Maus ist bei `at` über der Zeile `row`. Gibt einen Wecker zurück, den der Aufrufer
    /// stellt und mit [`MenuNav::expire`] abliefert.
    pub fn pointer(
        &mut self,
        row: usize,
        submenu: bool,
        at: (f32, f32),
        sub: Option<Rect>,
    ) -> Option<(u64, Duration)> {
        let prev = self.last.replace(at);
        if self.open == Some(row) {
            self.selected = Some(row);
            self.pending = None;
            return None;
        }
        let aiming = self.open.is_some()
            && matches!((prev, sub), (Some(p), Some(r)) if heading_to(p, at, r));
        if aiming {
            return self.wait(row, submenu, true, AIM_GRACE);
        }
        self.selected = Some(row);
        self.close_open();
        if submenu {
            self.wait(row, true, false, OPEN_DELAY)
        } else {
            self.pending = None;
            None
        }
    }

    fn wait(
        &mut self,
        row: usize,
        submenu: bool,
        aiming: bool,
        delay: Duration,
    ) -> Option<(u64, Duration)> {
        if let Some(p) = &self.pending
            && p.row == row
            && p.aiming == aiming
        {
            return None;
        }
        self.serial += 1;
        self.pending = Some(Pending {
            token: self.serial,
            row,
            submenu,
            aiming,
        });
        Some((self.serial, delay))
    }

    /// Ein Wecker ist abgelaufen. `true`, wenn sich etwas geändert hat.
    pub fn expire(&mut self, token: u64) -> bool {
        let Some(p) = self.pending.filter(|p| p.token == token) else {
            return false;
        };
        self.pending = None;
        self.selected = Some(p.row);
        self.close_open();
        if p.submenu {
            self.open = Some(p.row);
        }
        true
    }

    /// Die Maus ist im Untermenü, über der Zeile `row`.
    pub fn enter_submenu(&mut self, row: Option<usize>) {
        self.pending = None;
        self.selected = self.open;
        self.sub_selected = row;
    }

    /// Klick auf eine Zeile mit Untermenü: sofort offen.
    pub fn click_submenu(&mut self, row: usize) {
        self.pending = None;
        self.selected = Some(row);
        self.open = Some(row);
    }

    /// Öffnet mit der Tastatur und wählt `first`.
    pub fn open_by_key(&mut self, row: usize, first: Option<usize>) {
        self.click_submenu(row);
        self.sub_selected = first;
    }

    /// Schließt nur das Untermenü. `true`, wenn eines offen war.
    pub fn close_sub(&mut self) -> bool {
        let was = self.open.is_some();
        self.pending = None;
        self.close_open();
        was
    }

    fn close_open(&mut self) {
        self.open = None;
        self.sub_selected = None;
    }
}

#[cfg(test)]
#[path = "submenu_tests.rs"]
mod tests;
