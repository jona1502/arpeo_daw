use super::*;

#[test]
fn english_is_the_default() {
    assert_eq!(Lang::default(), Lang::En);
    assert_eq!(current(), Lang::En);
    assert_eq!(ShellKey::MenuFile.t(), "File");
}

#[test]
fn switching_applies_at_once_and_stays_in_this_test_thread() {
    let _lang = scoped(Lang::En);
    assert_eq!(ShellKey::MenuFile.t(), "File");
    set(Lang::De);
    assert_eq!(current(), Lang::De);
    assert_eq!(ShellKey::MenuFile.t(), "Datei");
    std::thread::spawn(|| assert_eq!(current(), Lang::En))
        .join()
        .expect("der andere Thread sieht Englisch");
}

#[test]
fn a_scope_restores_the_language_before_it() {
    let _outer = scoped(Lang::De);
    {
        let _inner = scoped(Lang::En);
        assert_eq!(current(), Lang::En);
    }
    assert_eq!(current(), Lang::De);
}

#[test]
fn language_names_are_never_translated_and_codes_round_trip() {
    for lang in Lang::ALL {
        let _lang = scoped(lang);
        assert_eq!(Lang::ALL.map(Lang::name), ["English", "Deutsch"]);
        assert_eq!(Lang::from_code(lang.code()), Some(lang));
    }
    assert_eq!(Lang::ALL.map(Lang::code), ["en", "de"]);
    assert_eq!(Lang::from_code("fr"), None);
}

/// Alle festen Texte einer Sprache, mit ihrem Schlüssel für die Fehlermeldung.
fn all_texts(lang: Lang) -> Vec<(String, &'static str)> {
    let mut texts = Vec::new();
    macro_rules! collect {
        ($($key:ident),*) => {$(
            texts.extend($key::ALL.iter().map(|k| (format!("{k:?}"), k.text(lang))));
        )*};
    }
    // Auch die noch leeren Bereiche, damit P2 bis P5 diese Datei nicht anfassen müssen.
    collect!(
        CommonKey,
        ShellKey,
        CommandKey,
        SettingsKey,
        UpdateKey,
        FxKey,
        SongKey,
        WindowsKey
    );
    for row in ShortcutKey::ALL {
        let (keys, text) = row.text(lang);
        texts.push((format!("{row:?}"), keys));
        texts.push((format!("{row:?}"), text));
    }
    texts
}

#[test]
fn both_languages_are_complete() {
    for lang in Lang::ALL {
        let texts = all_texts(lang);
        assert!(texts.len() > 300, "{}", texts.len());
        for (key, text) in texts {
            assert!(!text.trim().is_empty(), "{lang:?} {key}");
        }
    }
}

#[test]
fn english_has_no_german_letters() {
    for (key, text) in all_texts(Lang::En) {
        // Die Taste Ö der Schritteingabe heißt auf der belegten Tastatur so.
        if key == "PrStepLower" && text.starts_with("Y S") {
            continue;
        }
        assert!(
            !text.chars().any(|c| "äöüÄÖÜß".contains(c)),
            "{key}: {text}"
        );
    }
}

#[test]
fn numbers_use_a_point_in_english_and_a_comma_in_german() {
    let _lang = scoped(Lang::En);
    assert_eq!(decimal(1.25, 1), "1.2");
    assert_eq!(decimal(-3.0, 1), "-3.0");
    assert_eq!(decimal(7.0, 0), "7");
    assert_eq!(localize("+1.5 dB".to_owned()), "+1.5 dB");
    set(Lang::De);
    assert_eq!(decimal(1.25, 1), "1,2");
    assert_eq!(decimal(-3.0, 1), "-3,0");
    assert_eq!(decimal(7.0, 0), "7");
    assert_eq!(localize("+1.5 dB".to_owned()), "+1,5 dB");
}

#[test]
fn plural_takes_the_singular_only_for_one() {
    assert_eq!(plural(0, "clip", "clips"), "clips");
    assert_eq!(plural(1, "clip", "clips"), "clip");
    assert_eq!(plural(2, "clip", "clips"), "clips");
}

#[test]
fn messages_keep_their_values_in_both_languages() {
    let one = ShellMsg::MovedClipsStay { count: 1 };
    let many = ShellMsg::MovedClipsStay { count: 3 };
    assert_eq!(one.text_in(Lang::En), "One moved clip stays where it is");
    assert_eq!(many.text_in(Lang::En), "3 moved clips stay where they are");
    assert_eq!(
        one.text_in(Lang::De),
        "Ein verschobener Clip bleibt, wo er liegt"
    );
    assert_eq!(
        many.text_in(Lang::De),
        "3 verschobene Clips bleiben, wo sie liegen"
    );
}

#[test]
fn unknown_ids_pass_through_the_labels() {
    // Fremde Namen, etwa eigene Presets und Plugins, bleiben, wie sie sind.
    for lang in Lang::ALL {
        let _lang = scoped(lang);
        for id in ["Irgendwas", "FabFilter Pro-Q 3"] {
            assert_eq!(effect_label(id), id);
            assert_eq!(knob_label(id), id);
            assert_eq!(choice_label(id), id);
        }
    }
}

#[test]
fn a_refused_output_says_why_in_both_languages() {
    use rustdaw_model::RouteError as E;
    let all = [
        E::UnknownTrack,
        E::UnknownTarget,
        E::SelfRoute,
        E::NotBus,
        E::NoAudio,
        E::Cycle,
        E::SubTrack,
    ];
    let english = all.map(route_error);
    // Die englische Tabelle sagt dasselbe wie `model` in seinen Logs.
    assert_eq!(english, all.map(|e| e.to_string()));
    let _lang = scoped(Lang::De);
    assert_eq!(route_error(E::NotBus), "kein Bus");
    for (e, en) in all.into_iter().zip(english) {
        assert_ne!(route_error(e), en);
    }
}
