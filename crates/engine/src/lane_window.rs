//! Lanes, die nur in Bereichen der Zeitleiste wirken (ADR 0089, Automation im Clip).

/// Bereiche einer Lane ohne eigene Lane der Spur darunter: nur dort wirkt sie, sonst gilt der
/// Regler.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneWindow {
    /// Kennung der Lane (`PlanLane::id`).
    pub lane: u32,
    /// Bereiche in Samples, Ende ausgeschlossen. [`crate::plan::Plan::normalize`] sortiert sie
    /// und fasst sich beruehrende zusammen.
    pub spans: Vec<(u64, u64)>,
    /// Nur bei Insert Parametern eingebauter Effekte: der Reglerwert (in der Einheit des
    /// Parameters), den die Engine ausserhalb der Bereiche an den Effekt schickt. Jeder
    /// `SetInsertParam` auf das Ziel ersetzt ihn. Ohne ihn behaelt der Effekt den letzten Wert
    /// der Lane.
    pub rest: Option<f32>,
}

impl LaneWindow {
    /// Ob die Lane an `sample` wirkt. Erwartet sortierte, getrennte Bereiche.
    pub(crate) fn contains(&self, sample: u64) -> bool {
        let i = self.spans.partition_point(|&(_, end)| end <= sample);
        self.spans.get(i).is_some_and(|&(start, _)| start <= sample)
    }

    /// Der erste Anfang oder das erste Ende eines Bereichs im Bereich `(pos, limit)`.
    pub(crate) fn next_edge(&self, pos: u64, limit: u64) -> Option<u64> {
        let i = self.spans.partition_point(|&(_, end)| end <= pos);
        let &(start, end) = self.spans.get(i)?;
        let edge = if start > pos { start } else { end };
        (edge < limit).then_some(edge)
    }
}

/// Sortiert die Fenster nach Kennung (je Kennung eines) und ihre Bereiche nach Beginn, leere
/// Bereiche fallen weg, ueberlappende und sich beruehrende werden eins. Steuerseite, darf
/// allokieren.
pub(crate) fn normalize(windows: &mut Vec<LaneWindow>) {
    windows.sort_by_key(|w| w.lane);
    windows.dedup_by_key(|w| w.lane);
    for window in windows {
        window.rest = window.rest.filter(|v| v.is_finite());
        window.spans.retain(|&(start, end)| start < end);
        window.spans.sort_unstable();
        window.spans.dedup_by(|next, kept| {
            let joins = next.0 <= kept.1;
            if joins {
                kept.1 = kept.1.max(next.1);
            }
            joins
        });
    }
}

/// Das Fenster der Lane `lane` in normalisierten `windows`, per Binaersuche.
pub(crate) fn window_of(windows: &[LaneWindow], lane: u32) -> Option<&LaneWindow> {
    let i = windows.binary_search_by_key(&lane, |w| w.lane).ok()?;
    windows.get(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(lane: u32, spans: &[(u64, u64)]) -> LaneWindow {
        LaneWindow {
            lane,
            spans: spans.to_vec(),
            rest: None,
        }
    }

    #[test]
    fn normalizing_sorts_and_joins_the_spans() {
        let mut all = vec![
            window(9, &[(50, 60), (10, 20), (20, 30), (40, 40), (55, 70)]),
            window(2, &[(0, 1)]),
        ];
        normalize(&mut all);
        assert_eq!(all[0].lane, 2);
        assert_eq!(all[1].spans, [(10, 30), (50, 70)]);
        assert_eq!(window_of(&all, 9), Some(&all[1]));
        assert_eq!(window_of(&all, 3), None);
    }

    #[test]
    fn a_window_knows_where_it_is_and_where_it_changes() {
        let w = window(1, &[(10, 30), (50, 70)]);
        for (sample, inside) in [(9, false), (10, true), (29, true), (30, false), (69, true)] {
            assert_eq!(w.contains(sample), inside, "{sample}");
        }
        assert_eq!(w.next_edge(0, 100), Some(10));
        assert_eq!(w.next_edge(10, 100), Some(30));
        assert_eq!(w.next_edge(30, 100), Some(50));
        assert_eq!(w.next_edge(30, 50), None);
        assert_eq!(w.next_edge(70, 100), None);
    }
}
