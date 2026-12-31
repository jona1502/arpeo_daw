//! Das Fenster "Fehlende Dateien" durch die ganze Shell (ADR 0083). Kind der Projekt Tests,
//! deren Store und Hilfen es benutzt.

use std::ffi::OsString;
use std::sync::atomic::AtomicBool;

use super::*;
use crate::commands::{EDIT_UNDO, FILE_MISSING};
use crate::missing_files::{MissingDialog, RowState};
use crate::relink::{FileSearch, SearchResult};

const FILE: &str = "/p/Lied/Lied.rustdaw";
// Unter `/alt` liest [`FakeProbe`] nichts.
const GONE: &str = "/alt/Audio Files/kick.wav";
const GONE_TOO: &str = "/alt/Loops/hat.wav";

/// Ein Dateisystem im Speicher.
struct FakeSearch(Vec<PathBuf>);

impl FileSearch for FakeSearch {
    fn search(&self, root: &Path, names: &[OsString], _cancel: &AtomicBool) -> SearchResult {
        let mut found = SearchResult::default();
        for path in self.0.iter().filter(|p| p.starts_with(root)) {
            if let Some(name) = path.file_name()
                && names.iter().any(|n| n == name)
            {
                found
                    .hits
                    .entry(name.to_owned())
                    .or_default()
                    .push(path.clone());
            }
        }
        found
    }

    fn is_file(&self, path: &Path) -> bool {
        self.0.iter().any(|p| p == path)
    }
}

/// Zwei Spuren mit je einem Clip, beide Dateien fehlen.
fn two_files() -> ProjectDocument {
    let mut document = stored(GONE);
    let mut track = document.project.tracks[0].clone();
    track.id = document.project.next_track_id();
    track.clips[0].id = ClipId(2);
    if let ClipContent::Audio { asset, .. } = &mut track.clips[0].content {
        *asset = AssetId(8);
    }
    document.project.tracks.push(track);
    document.assets.push(AssetEntry {
        id: AssetId(8),
        path: PathBuf::from(GONE_TOO),
    });
    document
}

/// Öffnet [`two_files`] über einem Dateisystem mit `files`.
fn open<'a>(
    cx: &'a mut TestAppContext,
    files: &[&str],
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    let (shell, cx, store) = shell(cx);
    let search = Arc::new(FakeSearch(files.iter().map(PathBuf::from).collect()));
    shell.update(cx, |s, _| s.set_file_search(search));
    put(&store, FILE, two_files(), &[GONE, GONE_TOO]);
    command(&shell, cx, FileCommand::Open(Some(FILE.into())));
    (shell, cx)
}

fn dialog(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Entity<MissingDialog> {
    shell
        .read_with(cx, |s, _| s.missing_dialog())
        .expect("das Fenster ist offen")
}

fn states(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<RowState> {
    let dialog = dialog(shell, cx);
    dialog.read_with(cx, |d, _| {
        d.rows().iter().map(|r| r.state.clone()).collect()
    })
}

fn found(state: &RowState) -> Option<&Path> {
    match state {
        RowState::Found { path, .. } => Some(path),
        _ => None,
    }
}

fn choose(shell: &Entity<Shell>, cx: &mut VisualTestContext, row: usize, path: &str) {
    shell.update(cx, |s, cx| s.relink_choose(row, path.into(), cx));
    cx.run_until_parked();
}

fn apply(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let dialog = dialog(shell, cx);
    dialog.update(cx, |d, cx| d.apply(cx));
    cx.run_until_parked();
}

fn paths(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<PathBuf> {
    shell.read_with(cx, |s, cx| {
        let document = s.current_document(cx);
        document.assets.iter().map(|a| a.path.clone()).collect()
    })
}

fn old_paths() -> Vec<PathBuf> {
    two_files().assets.iter().map(|a| a.path.clone()).collect()
}

#[gpui::test]
fn opening_shows_the_window_and_closing_changes_nothing(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, &[]);
    assert!(!cx.has_pending_prompt(), "das Fenster ersetzt die Warnung");
    let dialog = dialog(&shell, cx);
    dialog.read_with(cx, |d, _| {
        let names: Vec<String> = d.rows().iter().map(|r| r.file.name()).collect();
        assert_eq!(names, ["kick.wav", "hat.wav"]);
        assert_eq!(d.rows()[0].file.usage.clips, 1);
    });
    dialog.update(cx, |d, cx| d.close(cx));
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.missing_dialog()).is_none());
    assert_eq!(paths(&shell, cx), old_paths());
    assert!(!unsaved(&shell, cx));
}

#[gpui::test]
fn one_chosen_file_finds_the_rest_and_applying_is_one_undo_step(cx: &mut TestAppContext) {
    let new = ["/neu/Lied/Audio Files/kick.wav", "/neu/Lied/Loops/hat.wav"];
    let (shell, cx) = open(cx, &new);
    choose(&shell, cx, 0, new[0]);
    let now = states(&shell, cx);
    assert_eq!(found(&now[0]), Some(Path::new(new[0])));
    assert_eq!(found(&now[1]), Some(Path::new(new[1])), "{now:?}");
    assert_eq!(paths(&shell, cx), old_paths(), "erst Übernehmen ändert");

    apply(&shell, cx);
    assert!(shell.read_with(cx, |s, _| s.missing_dialog()).is_none());
    let want: Vec<PathBuf> = new.iter().map(PathBuf::from).collect();
    assert_eq!(paths(&shell, cx), want);
    assert!(unsaved(&shell, cx));
    // Die app bekommt den neuen Ort und lädt neu, unter neuer Kennung.
    let snapshot = shell.read_with(cx, |s, cx| {
        let page = s.song_page.read(cx);
        page.song_snapshot(1, 98.0, false, s.chrome.click, cx)
    });
    assert!(snapshot.assets.iter().all(|a| want.contains(&a.path)));
    assert!(snapshot.assets.iter().all(|a| a.duration_seconds == 2.0));
    assert!(
        snapshot
            .assets
            .iter()
            .all(|a| a.id != AssetId(7) && a.id != AssetId(8))
    );

    shell.update(cx, |s, cx| s.run_command(EDIT_UNDO, cx));
    cx.run_until_parked();
    assert_eq!(paths(&shell, cx), old_paths());
    assert!(!unsaved(&shell, cx), "ein Schritt für alles");
}

#[gpui::test]
fn a_folder_search_leaves_several_hits_to_the_user(cx: &mut TestAppContext) {
    let files = ["/neu/a/kick.wav", "/neu/b/kick.wav", "/neu/c/hat.wav"];
    let (shell, cx) = open(cx, &files);
    shell.update(cx, |s, cx| s.relink_search_in("/neu".into(), cx));
    cx.run_until_parked();
    let now = states(&shell, cx);
    let RowState::Candidates(candidates) = &now[0] else {
        panic!("{now:?}");
    };
    assert_eq!(candidates.len(), 2);
    assert_eq!(found(&now[1]), Some(Path::new(files[2])));
    choose(&shell, cx, 0, files[1]);
    assert_eq!(found(&states(&shell, cx)[0]), Some(Path::new(files[1])));
}

#[gpui::test]
fn a_file_that_does_not_fit_is_only_used_after_confirming(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, &[]);
    choose(&shell, cx, 0, "/neu/kurz.wav");
    assert!(matches!(
        states(&shell, cx)[0],
        RowState::Warn {
            accepted: false,
            ..
        }
    ));
    let window = dialog(&shell, cx);
    window.read_with(cx, |d, _| assert!(!d.can_apply()));
    window.update(cx, |d, cx| d.accept(0, cx));
    apply(&shell, cx);
    // Die neue Kennung ist die höchste, ihr Eintrag steht hinten.
    let want = [PathBuf::from(GONE_TOO), PathBuf::from("/neu/kurz.wav")];
    assert_eq!(paths(&shell, cx), want);
}

#[gpui::test]
fn the_menu_opens_the_window_again_while_something_is_missing(cx: &mut TestAppContext) {
    let new = ["/neu/Lied/Audio Files/kick.wav", "/neu/Lied/Loops/hat.wav"];
    let (shell, cx) = open(cx, &new);
    let window = dialog(&shell, cx);
    window.update(cx, |d, cx| d.close(cx));
    cx.run_until_parked();
    shell.update(cx, |s, cx| s.run_command(FILE_MISSING, cx));
    cx.run_until_parked();
    choose(&shell, cx, 0, new[0]);
    apply(&shell, cx);
    shell.update(cx, |s, cx| s.run_command(FILE_MISSING, cx));
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.missing_dialog()).is_none());
}
