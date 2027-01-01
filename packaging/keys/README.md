# Öffentliche Schlüssel für Updates

Hier liegen nur die **öffentlichen** minisign Schlüssel (`*.pub`), mit denen Arpeo das Manifest eines Release prüft (ADR 0100). Sie werden beim Bauen in das Programm eingebaut. Liegt hier kein Schlüssel, ist der Updater aus und ein Release darf ohne Signatur veröffentlicht werden.

Vorgesehen sind zwei: `arbeit.pub` für jeden Release und `reserve.pub` für den Fall, dass der Arbeitsschlüssel verloren geht. Anlegen mit

```
packaging/sign-release.sh --init arbeit
packaging/sign-release.sh --init reserve
```

Dafür braucht es minisign ab Version 2: die App nimmt nur SLH-DSA (der Standard dort, also ohne `-E`). Ein Ed25519 Schlüssel in diesem Ordner lässt die Tests scheitern.

Private Schlüssel und Passwörter kommen nie in dieses Repository.
