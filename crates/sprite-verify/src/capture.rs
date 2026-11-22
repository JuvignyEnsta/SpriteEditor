//! Capture d'une fenêtre d'émulateur (X11, ImageMagick) et lancement
//! temporisé.

use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

/// Identifiant de la première fenêtre X11 dont la classe est `class`.
pub fn find_window(class: &str) -> Option<String> {
    let tree = Command::new("xwininfo")
        .args(["-root", "-tree"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&tree.stdout);
    let needle = format!("(\"{class}\" \"{class}\")");
    text.lines()
        .find(|l| l.contains(&needle))
        .and_then(|l| l.split_whitespace().next())
        .map(str::to_owned)
}

/// Ferme toutes les fenêtres de classe `class` avec `xkill` (déconnexion
/// du client X11). Utile pour les émulateurs confinés (snap) qui ignorent
/// les signaux envoyés depuis l'extérieur de leur confinement.
pub fn close_windows(class: &str) {
    for _ in 0..8 {
        let Some(id) = find_window(class) else { return };
        // Échec possible si la fenêtre vient de disparaître : on réessaie.
        let _ = Command::new("xkill")
            .args(["-id", &id])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        sleep(Duration::from_millis(500));
    }
}

/// Capture le contenu de la fenêtre X11 dont le nom de classe est `class`.
pub fn capture_window(class: &str, out: &Path) -> Result<(), String> {
    let id = find_window(class).ok_or_else(|| format!("fenêtre {class} introuvable"))?;
    let info = Command::new("xwininfo")
        .args(["-id", &id])
        .output()
        .map_err(|e| e.to_string())?;
    let info = String::from_utf8_lossy(&info.stdout);
    let get = |key: &str| -> Option<i64> {
        info.lines()
            .find(|l| l.trim_start().starts_with(key))
            .and_then(|l| l.rsplit(':').next())
            .and_then(|v| v.trim().parse().ok())
    };
    let (x, y, w, h) = (
        get("Absolute upper-left X").ok_or("position X")?,
        get("Absolute upper-left Y").ok_or("position Y")?,
        get("Width").ok_or("largeur")?,
        get("Height").ok_or("hauteur")?,
    );
    // La fenêtre SDL n'est pas lisible directement : on découpe l'écran.
    let status = Command::new("import")
        .args(["-window", "root", "-crop", &format!("{w}x{h}+{x}+{y}")])
        .arg(out)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("échec de la capture (import)".into());
    }
    Ok(())
}

/// Lance un émulateur, attend `secs` secondes, capture sa fenêtre (classe
/// X11 `class`) puis l'arrête.
///
/// # Erreurs
/// Lancement ou capture impossible.
pub fn run_and_capture(
    cmd: &mut Command,
    class: &str,
    secs: u64,
    out: &Path,
) -> Result<(), String> {
    let mut child = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(secs));
    let captured = capture_window(class, out);
    // Arrêt de l'émulateur quel que soit le résultat ; une erreur signifie
    // qu'il s'est déjà terminé.
    let _ = child.kill();
    let _ = child.wait();
    captured
}

/// Script Python (ctypes, libX11 + libXtst) qui envoie des frappes de
/// touches à la fenêtre ayant le focus, via l'extension XTest.
const SEND_KEYS_PY: &str = r#"import ctypes, sys, time
x = ctypes.CDLL('libX11.so.6'); t = ctypes.CDLL('libXtst.so.6')
x.XOpenDisplay.restype = ctypes.c_void_p
x.XStringToKeysym.restype = ctypes.c_ulong
x.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
t.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
x.XFlush.argtypes = [ctypes.c_void_p]
d = x.XOpenDisplay(None)
if not d:
    sys.exit(1)
for k in sys.argv[1:]:
    kc = x.XKeysymToKeycode(d, x.XStringToKeysym(k.encode()))
    t.XTestFakeKeyEvent(d, kc, 1, 0); x.XFlush(d); time.sleep(0.15)
    t.XTestFakeKeyEvent(d, kc, 0, 0); x.XFlush(d); time.sleep(0.4)
"#;

/// Envoie des touches (noms de keysyms X11, ex. `F7`) à la fenêtre qui a
/// le focus, au moyen de XTest (Python 3 + ctypes requis).
///
/// # Erreurs
/// Python absent ou affichage X11 inaccessible.
pub fn send_keys(dir: &Path, keys: &[&str]) -> Result<(), String> {
    let script = dir.join("send_keys.py");
    std::fs::write(&script, SEND_KEYS_PY).map_err(|e| e.to_string())?;
    let status = Command::new("python3")
        .arg("-I")
        .arg(&script)
        .args(keys)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("envoi des touches impossible (XTest)".into())
    }
}

/// Script Python (ctypes, libX11) qui demande au gestionnaire de fenêtres
/// d'activer une fenêtre (message `_NET_ACTIVE_WINDOW`, source « pager »),
/// puis lui donne le focus clavier.
const ACTIVATE_PY: &str = r#"import ctypes, sys
x = ctypes.CDLL('libX11.so.6')
x.XOpenDisplay.restype = ctypes.c_void_p
x.XDefaultRootWindow.restype = ctypes.c_ulong
x.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
x.XInternAtom.restype = ctypes.c_ulong
x.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
class Ev(ctypes.Structure):
    _fields_ = [('type', ctypes.c_int), ('serial', ctypes.c_ulong), ('send_event', ctypes.c_int),
                ('display', ctypes.c_void_p), ('window', ctypes.c_ulong), ('message_type', ctypes.c_ulong),
                ('format', ctypes.c_int), ('data', ctypes.c_long * 5), ('pad', ctypes.c_long * 16)]
x.XSendEvent.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_long, ctypes.POINTER(Ev)]
x.XRaiseWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
x.XSetInputFocus.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_ulong]
x.XFlush.argtypes = [ctypes.c_void_p]
x.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
d = x.XOpenDisplay(None)
if not d:
    sys.exit(1)
w = int(sys.argv[1], 0)
root = x.XDefaultRootWindow(d)
e = Ev()
e.type = 33  # ClientMessage
e.send_event = 1
e.display = d
e.window = w
e.message_type = x.XInternAtom(d, b'_NET_ACTIVE_WINDOW', 0)
e.format = 32
e.data[0] = 2  # source : pager
e.data[1] = 0  # CurrentTime
x.XSendEvent(d, root, 0, (1 << 19) | (1 << 20), ctypes.byref(e))
x.XRaiseWindow(d, w)
x.XSync(d, 0)
x.XSetInputFocus(d, w, 1, 0)  # RevertToPointerRoot, CurrentTime
x.XSync(d, 0)
"#;

/// Active la première fenêtre de classe `class` (gestionnaire de fenêtres
/// puis focus clavier) avant un envoi de touches : certains gestionnaires
/// (mutter) ne donnent pas le focus aux fenêtres qui s'ouvrent.
///
/// # Erreurs
/// Fenêtre introuvable ou Python indisponible.
pub fn activate_window(dir: &Path, class: &str) -> Result<(), String> {
    let id = find_window(class).ok_or_else(|| format!("fenêtre {class} introuvable"))?;
    let script = dir.join("activate.py");
    std::fs::write(&script, ACTIVATE_PY).map_err(|e| e.to_string())?;
    let status = Command::new("python3")
        .arg("-I")
        .arg(&script)
        .arg(&id)
        .status()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_millis(500));
    if status.success() {
        Ok(())
    } else {
        Err("activation de la fenêtre impossible".into())
    }
}
