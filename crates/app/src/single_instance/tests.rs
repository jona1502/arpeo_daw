use std::io::{Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use super::*;

const WAIT: Duration = Duration::from_secs(5);

/// Ein kurzer Ordner: der Pfad eines Sockets darf kaum 100 Zeichen haben.
struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ai-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn server(t: &Tmp) -> Receiver<PathBuf> {
    let (sender, receiver) = channel();
    listen(&t.0, move |path| {
        let _ = sender.send(path);
    })
    .unwrap();
    receiver
}

/// Schickt rohe Bytes und gibt die Antwort zurück.
fn raw(t: &Tmp, bytes: &[u8]) -> String {
    let mut stream = UnixStream::connect(t.0.join(SOCKET)).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    // Der Server darf vor dem Ende auflegen.
    let _ = stream.write_all(bytes);
    let _ = stream.shutdown(Shutdown::Write);
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    answer
}

#[test]
fn without_a_running_instance_nothing_is_forwarded() {
    let t = Tmp::new("none");
    assert!(!forward(&t.0, &PathBuf::from("/m/x.arpeo")));
}

#[test]
fn a_path_reaches_the_running_instance() {
    let t = Tmp::new("forward");
    let inbox = server(&t);
    let path = PathBuf::from("/m/Mein Lied/Übung\nzwei.arpeo");
    assert!(forward(&t.0, &path));
    assert_eq!(inbox.recv_timeout(WAIT).unwrap(), path);
    assert!(forward(&t.0, &path), "auch ein zweites Mal");
}

#[test]
fn the_folder_and_socket_are_private() {
    let t = Tmp::new("private");
    let _inbox = server(&t);
    let mode = std::fs::metadata(&t.0).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn an_open_folder_is_closed_before_it_is_used() {
    let t = Tmp::new("mode");
    std::fs::create_dir(&t.0).unwrap();
    std::fs::set_permissions(&t.0, std::fs::Permissions::from_mode(0o777)).unwrap();
    let _inbox = server(&t);
    let mode = std::fs::metadata(&t.0).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn a_link_is_no_folder_for_the_socket() {
    let t = Tmp::new("link");
    let real = Tmp::new("link-real");
    std::fs::create_dir(&real.0).unwrap();
    std::os::unix::fs::symlink(&real.0, &t.0).unwrap();
    assert!(listen(&t.0, |_| {}).is_err());
    assert!(!forward(&t.0, &PathBuf::from("/m/x.arpeo")));
    std::fs::remove_file(&t.0).unwrap();
}

#[test]
fn only_one_command_with_a_bounded_absolute_path_is_taken() {
    let t = Tmp::new("bad");
    let inbox = server(&t);
    let long = [b"open\n/".as_slice(), &vec![b'a'; MAX_PATH]].concat();
    for bad in [
        b"".as_slice(),
        b"open\n",
        b"open\nrelativ.arpeo",
        b"open\n/a\0b",
        b"quit\n/m/x.arpeo",
        b"/m/x.arpeo",
        &long,
    ] {
        assert_ne!(raw(&t, bad), "ok", "{:?}", &bad[..bad.len().min(20)]);
    }
    assert!(inbox.try_recv().is_err());
    assert_eq!(raw(&t, b"open\n/m/x.arpeo"), "ok");
    assert_eq!(
        inbox.recv_timeout(WAIT).unwrap(),
        PathBuf::from("/m/x.arpeo")
    );
}

#[test]
fn a_silent_connection_does_not_block_the_others() {
    let t = Tmp::new("silent");
    let inbox = server(&t);
    let _silent = UnixStream::connect(t.0.join(SOCKET)).unwrap();
    assert!(forward(&t.0, &PathBuf::from("/m/x.arpeo")));
    assert!(inbox.recv_timeout(WAIT).is_ok());
}

#[test]
fn a_socket_left_by_a_crash_is_replaced() {
    let t = Tmp::new("stale");
    std::fs::create_dir(&t.0).unwrap();
    // Gebunden und gleich wieder zu: die Datei bleibt, niemand hört.
    drop(std::os::unix::net::UnixListener::bind(t.0.join(SOCKET)).unwrap());
    assert!(!forward(&t.0, &PathBuf::from("/m/x.arpeo")));
    let inbox = server(&t);
    assert!(forward(&t.0, &PathBuf::from("/m/x.arpeo")));
    assert!(inbox.recv_timeout(WAIT).is_ok());
}

#[test]
fn a_second_instance_takes_over_when_the_first_ends() {
    let t = Tmp::new("takeover");
    std::fs::create_dir(&t.0).unwrap();
    // Wie eine erste Instanz: sie hält die Sperre.
    let held = std::fs::File::create(t.0.join(LOCK)).unwrap();
    held.lock().unwrap();
    let inbox = server(&t);
    assert!(!forward(&t.0, &PathBuf::from("/m/x.arpeo")));
    drop(held);
    let start = std::time::Instant::now();
    while !forward(&t.0, &PathBuf::from("/m/x.arpeo")) {
        assert!(start.elapsed() < WAIT, "nicht übernommen");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(inbox.recv_timeout(WAIT).is_ok());
}

#[test]
fn the_folder_comes_from_the_runtime_dir_only() {
    let os = |s: &str| std::ffi::OsString::from(s);
    assert_eq!(
        dir_in(Some(&os("/run/user/1000"))),
        Some(PathBuf::from("/run/user/1000/arpeo"))
    );
    assert_eq!(dir_in(Some(&os("relativ"))), None);
    assert_eq!(dir_in(Some(&os(""))), None);
    assert_eq!(dir_in(None), None);
}
