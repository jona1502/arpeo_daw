use super::*;
use crate::fx_chains::{Chain, ChainEffect, factory as chains};
use crate::fx_look::Plan;
use crate::fx_params::{Control, FxKind, FxParam};
use crate::fx_presets::{factory as presets, named_values, values_of};
use crate::i18n::{Lang, scoped};
use crate::song::effect_folders::Folder;
use crate::song::insert_fit::{codes, text_w};
use crate::song::inserts::EFFECTS;
use crate::voice_pad::CORNERS;

/// Alle Arten mit Reglertabelle samt ihrem gespeicherten Namen.
fn kinds() -> Vec<(&'static str, FxKind)> {
    EFFECTS
        .iter()
        .filter_map(|e| Some((e.short, FxKind::from_name(e.short)?)))
        .chain([("Synth", FxKind::Synth), ("Sampler", FxKind::Sampler)])
        .collect()
}

fn params(kind: FxKind) -> Vec<FxParam> {
    (0..kind.param_count())
        .filter_map(|i| kind.param(i))
        .collect()
}

#[test]
fn every_id_has_an_english_entry() {
    let mut missing = Vec::new();
    let mut need = |table: fn(&str) -> Option<&'static str>, what: &str, id: &str| {
        if table(id).is_none() {
            missing.push(format!("{what}: {id}"));
        }
    };
    for effect in &EFFECTS {
        need(ids::effect, "effect", effect.short);
        need(ids::text, "text", effect.long);
    }
    for folder in Folder::ALL {
        let _lang = scoped(Lang::De);
        need(ids::text, "text", folder.label());
    }
    for corner in CORNERS {
        need(ids::text, "text", corner.text);
    }
    for (_, kind) in kinds() {
        for param in params(kind) {
            need(ids::knob, "knob", param.name);
            if let Control::Choice { labels, .. } = param.control {
                for label in labels {
                    need(ids::choice, "choice", label);
                }
            }
        }
        let _lang = scoped(Lang::De);
        let plan = Plan::of(kind);
        for (_, cards) in &plan.rows {
            for card in cards {
                need(ids::title, "title", card.title);
                for item in card.lines.iter().flatten() {
                    need(ids::knob, "knob", item.label);
                }
            }
        }
        for (_, hint) in plan.hints {
            need(ids::text, "text", hint);
        }
        for (_, label) in plan.simple.iter().flat_map(|s| &s.knobs) {
            need(ids::knob, "knob", label);
        }
        for preset in presets(kind) {
            need(ids::preset, "preset", preset.name);
        }
    }
    for chain in chains() {
        need(ids::preset, "preset", chain.name);
    }
    missing.sort();
    missing.dedup();
    assert!(missing.is_empty(), "{missing:#?}");
}

/// Eine Anzeigefunktion, eine Kennung und ihr englisches Wort.
type Sample = (fn(&str) -> &str, &'static str, &'static str);

#[test]
fn german_shows_the_ids_and_english_its_words() {
    let samples: [Sample; 8] = [
        (effect_label, "Kanal E", "Channel E"),
        (effect_label, "Band", "Tape"),
        (knob_label, "Schwelle", "Thresh"),
        (choice_label, "1,6 kHz", "1.6 kHz"),
        (title_label, "Band", "Band"),
        (text_label, "Hall und Echo", "Reverb and delay"),
        (preset_label, "Gesang Pop", "Vocals pop"),
        (preset_label, "Mein eigenes", "Mein eigenes"),
    ];
    for (label, id, english) in samples {
        let _lang = scoped(Lang::En);
        assert_eq!(label(id), english);
        let _lang = scoped(Lang::De);
        assert_eq!(label(id), id);
    }
}

#[test]
fn old_data_with_german_names_loads_the_same_in_both_languages() {
    let named: Vec<(String, f32)> = [("Schwelle", -30.0), ("Ratio", 5.0), ("Knie", 3.0)]
        .map(|(name, value)| (name.to_owned(), value))
        .into();
    let chain = Chain {
        name: "Meine Kette".to_owned(),
        effects: vec![ChainEffect {
            effect: "Kanal E".to_owned(),
            bypass: false,
            values: vec![("Höhen".to_owned(), 4.0), ("Mitten 1 Fq".to_owned(), 900.0)],
        }],
    };
    let load = |lang| {
        let _lang = scoped(lang);
        let kind = FxKind::from_name("Comp").expect("Comp");
        let values = values_of(kind, &named);
        let effect = &chain.effects[0];
        let strip = FxKind::from_name(&effect.effect).expect("Kanal E");
        let strip_values = values_of(strip, &effect.values);
        (
            values.clone(),
            named_values(kind, &values),
            named_values(strip, &strip_values),
        )
    };
    let (values, saved, strip) = load(Lang::De);
    assert_eq!(load(Lang::En), (values, saved.clone(), strip.clone()));
    assert!(saved.contains(&("Schwelle".to_owned(), -30.0)));
    assert!(strip.contains(&("Höhen".to_owned(), 4.0)));
    assert!(strip.contains(&("Mitten 1 Fq".to_owned(), 900.0)));
}

/// Beschriftungen und Überschriften passen in beiden Sprachen in ihren Platz. Was auf Deutsch
/// schon breiter als seine Zelle ist, darf englisch höchstens so breit sein.
#[test]
fn no_label_outgrows_its_place() {
    const SIZE: f32 = 11.0;
    let collect = |lang| {
        let _lang = scoped(lang);
        let mut out = Vec::new();
        for (name, kind) in kinds() {
            let plan = Plan::of(kind);
            for card in plan.rows.iter().flat_map(|(_, cards)| cards) {
                let title = title_label(card.title);
                let room = crate::fx_look::span_w(card.span) - 2.0 * crate::fx_look::CARD_PAD;
                out.push((format!("{name}/{}", card.title), title.to_owned(), room));
                for item in card.lines.iter().flatten() {
                    let at = format!("{name}/{}/{}", card.title, item.index);
                    out.push((at, item.label.to_owned(), item.size.0));
                }
            }
        }
        out
    };
    let german = collect(Lang::De);
    for (at, label, room) in collect(Lang::En) {
        let before = german.iter().find(|g| g.0 == at);
        let limit = before.map_or(room, |g| room.max(text_w(&g.1, SIZE)));
        let width = text_w(&label, SIZE);
        assert!(width <= limit, "{at}: {label} {width} > {limit}");
    }
}

#[test]
fn chip_codes_stay_unique_in_both_languages() {
    for lang in Lang::ALL {
        let _lang = scoped(lang);
        let mut long = std::collections::HashSet::new();
        let mut narrow = std::collections::HashSet::new();
        for effect in &EFFECTS {
            let (a, b) = codes(effect.short);
            assert!(a.chars().count() <= 4, "{a}");
            assert_eq!(b.chars().count(), 2, "{b}");
            assert!(long.insert(a.to_lowercase()), "{lang:?} {a} doppelt");
            assert!(narrow.insert(b.to_lowercase()), "{lang:?} {b} doppelt");
        }
    }
}
