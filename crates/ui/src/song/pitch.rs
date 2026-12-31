//! Rückwärts und Tonhöhe je Clip (ADR 0080, ADR 0088), ohne gpui.
//!
//! Beides ändert nur Felder am Clip, die Datei bleibt. Gespielt wird eine vorab gerechnete
//! Fassung der ganzen Datei ([`Variant`]), die die app im Hintergrund schreibt. In ihr zählen
//! `offset`, Schleife und Marker, deshalb rechnet [`mirrored`] beim Umdrehen um. Auch die
//! Warp Marker stecken in der Fassung (ADR 0090, [`crate::song::warp_curve`]).

use std::collections::HashSet;

use rustdaw_model::{
    AssetId, Clip, ClipContent, ClipId, Project, TempoMap, Tick, WarpMarker, WarpQuality, source_at,
};

use crate::song::import::AssetTable;
use crate::song::warp_curve::{WarpCurve, curve, markers_of};
use crate::timeline::edit::{ClipEditKind, ClipPlacement, ReplaceClipEdit, placement_of};
use crate::timeline::group::GroupClipEdit;

/// Größte Verschiebung in Cent je Richtung.
pub const MAX_CENTS: i32 = 2400;

/// Was eine gerechnete Fassung von ihrer Datei unterscheidet, die Rechnung steht in der app
/// (`clip_variant`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variant {
    /// Die Datei läuft rückwärts.
    pub reversed: bool,
    /// Tonhöhe in Cent bei gleicher Länge.
    pub cents: i32,
    /// Verfahren der Tonhöhen Rechnung und des Dehnens.
    pub quality: WarpQuality,
    /// Zuordnung der Warp Marker, `None` ohne.
    pub warp: Option<WarpCurve>,
}

/// Von Hand: `WarpQuality` aus `model` hat keinen Hash.
impl std::hash::Hash for Variant {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (
            self.reversed,
            self.cents,
            self.quality == WarpQuality::Beats,
            &self.warp,
        )
            .hash(state);
    }
}

impl Variant {
    /// Die Fassung, die ein Clip braucht, samt Warp Markern. `None`, wenn er die Datei selbst
    /// spielt.
    #[must_use]
    pub fn for_clip(clip: &Clip, file: FileLength, map: &TempoMap) -> Option<Self> {
        let Some(curve) = curve(clip, file, map) else {
            return Self::of(&clip.content);
        };
        let ClipContent::Audio {
            reversed,
            transpose_cents,
            warp,
            ..
        } = &clip.content
        else {
            return None;
        };
        Some(Self {
            reversed: *reversed,
            cents: (*transpose_cents).clamp(-MAX_CENTS, MAX_CENTS),
            quality: warp.map_or(WarpQuality::Tonal, |w| w.quality),
            warp: Some(curve),
        })
    }

    /// Rückwärts und Tonhöhe eines Clips ohne Blick auf Warp Marker, `None` ohne beides. Für die
    /// Anzeige, gerechnet wird mit [`Variant::for_clip`].
    #[must_use]
    pub fn of(content: &ClipContent) -> Option<Self> {
        let ClipContent::Audio {
            reversed,
            transpose_cents,
            warp,
            ..
        } = content
        else {
            return None;
        };
        let cents = (*transpose_cents).clamp(-MAX_CENTS, MAX_CENTS);
        (*reversed || cents != 0).then_some(Self {
            reversed: *reversed,
            cents,
            // Ohne Tempo Bezug klingt der Phasen Vocoder für das meiste besser. Ohne
            // Verschiebung zählt das Verfahren nicht.
            quality: match warp {
                Some(w) if cents != 0 => w.quality,
                _ => WarpQuality::Tonal,
            },
            warp: None,
        })
    }
}

/// Länge der Datei eines Clips, in den Einheiten von `offset` und in Sekunden.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FileLength {
    /// Ticks, in denen `offset` zählt (`nominal_ticks` der Datei).
    pub ticks: Tick,
    /// Dauer in Sekunden.
    pub seconds: f64,
}

impl FileLength {
    /// Aus den Angaben der Datei, ohne `nominal_ticks` über die Tempo Karte ab Tick 0.
    #[must_use]
    pub fn new(nominal_ticks: Tick, seconds: f64, map: &TempoMap) -> Self {
        let ticks = if nominal_ticks > Tick::ZERO {
            nominal_ticks
        } else {
            map.seconds_to_tick(seconds.max(0.0))
        };
        Self { ticks, seconds }
    }
}

/// Wie viele Ticks der Datei der Clip ohne Schleife abspielt, gerechnet wie die Wellenform: bei
/// einem Tempo seine Länge, sonst über die Dauer in Sekunden.
fn played_ticks(clip: &Clip, file: FileLength, map: &TempoMap) -> u64 {
    if map.tempo_points().len() <= 1 || file.seconds <= 0.0 {
        return clip.length.0;
    }
    let seconds = map.tick_to_seconds(clip.end()) - map.tick_to_seconds(clip.start);
    (seconds / file.seconds * file.ticks.0 as f64).round() as u64
}

/// Spiegelt Marker am Ende des Inhalts (`content` Ticks) und der Datei. Marker hinter dem
/// Inhalt fallen auf sein Ende, der Verlauf davor bleibt.
fn mirror_markers(markers: &[WarpMarker], content: Tick, seconds: f64) -> Vec<WarpMarker> {
    let mut inside: Vec<WarpMarker> = markers.to_vec();
    if markers.last().is_some_and(|m| m.tick > content)
        && let Some(end) = source_at(markers, content)
    {
        inside.retain(|m| m.tick < content);
        inside.push(WarpMarker {
            source_seconds: end,
            tick: content,
        });
        if inside.len() < 2
            && let Some(source_seconds) = source_at(markers, Tick::ZERO)
        {
            inside.insert(
                0,
                WarpMarker {
                    source_seconds,
                    tick: Tick::ZERO,
                },
            );
        }
    }
    inside
        .iter()
        .rev()
        .map(|m| WarpMarker {
            source_seconds: seconds - m.source_seconds,
            tick: content.saturating_sub(m.tick),
        })
        .collect()
}

/// Derselbe Clip mit umgeschaltetem `reversed`: der hörbare Ausschnitt bleibt und läuft
/// umgekehrt. Zweimal ergibt den Clip wieder. Reicht er über das Ende seiner Datei hinaus,
/// verliert er beim ersten Mal das stille Stück. MIDI Clips bleiben, wie sie sind.
#[must_use]
pub fn mirrored(clip: &Clip, file: FileLength, map: &TempoMap) -> Clip {
    let mut out = clip.clone();
    let looped = clip.loop_len.map(|l| l.0).filter(|&l| l > 0);
    let total = file.ticks.0;
    let offset = clip.offset.0;
    let content = looped.unwrap_or_else(|| played_ticks(clip, file, map));
    let end = offset.saturating_add(content);
    if let Some(len) = looped {
        let phase = (u128::from(clip.loop_phase.0) + u128::from(clip.length.0)) % u128::from(len);
        out.loop_phase = Tick((len - phase as u64) % len);
    } else if end > total && offset < total && markers_of(clip).is_none() {
        // Hinter dem Ende der Datei ist es still, rückwärts stünde dort anderes Material.
        let audible = total - offset;
        out.length = if map.tempo_points().len() <= 1 {
            Tick(audible)
        } else {
            let seconds = audible as f64 / total as f64 * file.seconds;
            let until = map.seconds_to_tick(map.tick_to_seconds(clip.start) + seconds);
            Tick(until.saturating_sub(clip.start).0.max(1))
        };
    }
    out.offset = Tick(total.saturating_sub(end));
    let content_ticks = Tick(looped.unwrap_or(out.length.0));
    let length = out.length;
    if let ClipContent::Audio {
        reversed,
        markers,
        fades,
        ..
    } = &mut out.content
    {
        *reversed = !*reversed;
        if !markers.is_empty() {
            *markers = mirror_markers(markers, content_ticks, file.seconds);
        }
        // Die Blenden hängen am Rand des Clips und bleiben dort.
        *fades = fades.clamped(length);
    } else {
        return clip.clone();
    }
    out
}

fn audio_places(project: &Project, clips: &[ClipId]) -> Vec<ClipPlacement> {
    clips
        .iter()
        .filter_map(|id| placement_of(project, *id))
        .filter(|p| matches!(p.clip.content, ClipContent::Audio { .. }))
        .collect()
}

fn group(kind: ClipEditKind, changes: Vec<(ClipPlacement, Clip)>) -> Option<GroupClipEdit> {
    let edits: Vec<ReplaceClipEdit> = changes
        .into_iter()
        .map(|(before, clip)| ReplaceClipEdit {
            kind,
            after: Some(ClipPlacement {
                clip,
                ..before.clone()
            }),
            before: Some(before),
            also: None,
        })
        .collect();
    (!edits.is_empty()).then_some(GroupClipEdit { kind, edits })
}

/// "Rückwärts" für die Audio Clips unter `clips`: läuft einer noch vorwärts, werden alle
/// rückwärts, sonst alle wieder vorwärts. Ein Undo Schritt. Clips ohne Datei bleiben, ihre
/// Länge ist unbekannt. `None`, wenn sich nichts ändert.
#[must_use]
pub fn reverse_edit(
    project: &Project,
    assets: &AssetTable,
    clips: &[ClipId],
) -> Option<GroupClipEdit> {
    let found: Vec<(ClipPlacement, FileLength, bool)> = audio_places(project, clips)
        .into_iter()
        .filter_map(|place| {
            let ClipContent::Audio {
                asset, reversed, ..
            } = place.clip.content
            else {
                return None;
            };
            let info = assets.get(asset)?;
            let file = FileLength::new(
                info.nominal_ticks,
                info.duration_seconds,
                &project.tempo_map,
            );
            Some((place, file, reversed))
        })
        .collect();
    let target = found.iter().any(|(_, _, reversed)| !reversed);
    let changes = found
        .into_iter()
        .filter(|(_, _, reversed)| *reversed != target)
        .map(|(place, file, _)| {
            let clip = mirrored(&place.clip, file, &project.tempo_map);
            (place, clip)
        });
    group(ClipEditKind::Reverse, changes.collect())
}

/// Setzt die Tonhöhe aller Audio Clips unter `clips` auf `cents` (begrenzt auf ±2400). Ein Undo
/// Schritt, `None` wenn sich nichts ändert.
#[must_use]
pub fn transpose_edit(project: &Project, clips: &[ClipId], cents: i32) -> Option<GroupClipEdit> {
    let cents = cents.clamp(-MAX_CENTS, MAX_CENTS);
    let changes = audio_places(project, clips)
        .into_iter()
        .filter_map(|place| {
            let mut clip = place.clip.clone();
            let ClipContent::Audio {
                transpose_cents, ..
            } = &mut clip.content
            else {
                return None;
            };
            if *transpose_cents == cents {
                return None;
            }
            *transpose_cents = cents;
            Some((place, clip))
        });
    group(ClipEditKind::Transpose, changes.collect())
}

/// Halbtöne und Cent, beide mit dem Vorzeichen des Werts.
#[must_use]
pub fn split_cents(cents: i32) -> (i32, i32) {
    (cents / 100, cents % 100)
}

/// Liest die beiden Felder des Fensters: Halbtöne -24 bis 24, Cent -100 bis 100, leer ist 0.
/// `None` bei Unsinn oder einer Summe über ±2400.
#[must_use]
pub fn parse_cents(semitones: &str, cents: &str) -> Option<i32> {
    let field = |text: &str, limit: i32| {
        let text = text.trim();
        if text.is_empty() {
            return Some(0);
        }
        text.parse::<i32>()
            .ok()
            .filter(|v| (-limit..=limit).contains(v))
    };
    let total = field(semitones, MAX_CENTS / 100)? * 100 + field(cents, 100)?;
    (-MAX_CENTS..=MAX_CENTS).contains(&total).then_some(total)
}

/// Der Wert, wie ihn der Clip zeigt: "+3", "-2 -50c", "+20c".
#[must_use]
pub fn pitch_label(cents: i32) -> String {
    match split_cents(cents) {
        (0, rest) => format!("{rest:+}c"),
        (semitones, 0) => format!("{semitones:+}"),
        (semitones, rest) => format!("{semitones:+} {rest:+}c"),
    }
}

/// Das Zeichen auf dem Clip: "◀" für rückwärts, die Tonhöhe, "W" für Warp Marker, "…" solange
/// `rendering` seine Fassung nennt. `None` ohne all das.
#[must_use]
pub fn mark_text(content: &ClipContent, rendering: &HashSet<(AssetId, Variant)>) -> Option<String> {
    let ClipContent::Audio { asset, markers, .. } = content else {
        return None;
    };
    let warped = markers.len() >= 2;
    let variant = Variant::of(content);
    if variant.is_none() && !warped {
        return None;
    }
    let mut parts = Vec::new();
    if let Some(variant) = &variant {
        if variant.reversed {
            parts.push("\u{25c0}".to_owned());
        }
        if variant.cents != 0 {
            parts.push(pitch_label(variant.cents));
        }
    }
    if warped {
        parts.push("W".to_owned());
    }
    // Die Zuordnung eines gewarpten Clips hängt an Datei und Tempo: es zählt die Datei.
    let pending = if warped {
        rendering
            .iter()
            .any(|(a, v)| a == asset && v.warp.is_some())
    } else {
        variant.is_some_and(|v| rendering.contains(&(*asset, v)))
    };
    if pending {
        parts.push("\u{2026}".to_owned());
    }
    Some(parts.join(" "))
}

#[cfg(test)]
mod tests;
