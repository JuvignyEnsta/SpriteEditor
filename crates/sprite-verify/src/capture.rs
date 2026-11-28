//! Affichage isolé, capture d'une fenêtre d'émulateur (X11, ImageMagick),
//! envoi de touches et lancement temporisé.
//!
//! Tous les émulateurs sont lancés dans **un serveur X imbriqué Xephyr**
//! dédié ([`display`]) : leurs fenêtres ne peuvent être ni recouvertes par
//! celles de l'utilisateur (une capture d'écran enregistrerait sinon son
//! contenu), ni privées du focus, et les touches simulées n'atteignent
//! jamais le bureau de l'utilisateur. La variable `SPRITE_VERIFY_DISPLAY`
//! désigne un affichage existant à utiliser à la place (par exemple
//! `:0` pour observer les émulateurs ; déconseillé pendant un travail sur le
//! bureau).

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::thread::sleep;
use std::time::Duration;

static DISPLAY: OnceLock<Result<String, String>> = OnceLock::new();
static XEPHYR: Mutex<Option<Child>> = Mutex::new(None);

/// Affichage X11 des émulateurs : Xephyr démarré à la première demande
/// (1280×1024, sans gestionnaire de fenêtres), ou `SPRITE_VERIFY_DISPLAY`.
///
/// # Erreurs
/// Xephyr absent ou qui ne démarre pas.
pub fn display() -> Result<&'static str, String> {
    DISPLAY
        .get_or_init(|| {
            if let Ok(d) = std::env::var("SPRITE_VERIFY_DISPLAY") {
                return Ok(d);
            }
            let n = (70..100)
                .find(|n| {
                    !Path::new(&format!("/tmp/.X11-unix/X{n}")).exists()
                        && !Path::new(&format!("/tmp/.X{n}-lock")).exists()
                })
                .ok_or("aucun numéro d'affichage libre pour Xephyr")?;
            let d = format!(":{n}");
            let child = Command::new("Xephyr")
                .args([
                    d.as_str(),
                    "-screen",
                    "1280x1024",
                    "-ac",
                    "-nolisten",
                    "tcp",
                    "-br",
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Xephyr : {e}"))?;
            if let Ok(mut slot) = XEPHYR.lock() {
                *slot = Some(child);
            }
            for _ in 0..50 {
                if Path::new(&format!("/tmp/.X11-unix/X{n}")).exists() {
                    sleep(Duration::from_millis(500));
                    return Ok(d);
                }
                sleep(Duration::from_millis(100));
            }
            Err("Xephyr ne démarre pas".into())
        })
        .as_deref()
        .map_err(|e| e.clone())
}

/// Arrête le serveur Xephyr s'il a été démarré (fin de `sprite-verify`).
///
/// Le serveur reçoit d'abord `SIGTERM`, qui lui laisse effacer son verrou
/// (`/tmp/.X<n>-lock`) et sa prise (`/tmp/.X11-unix/X<n>`) : tués par
/// `SIGKILL`, ces fichiers restaient et chaque exécution occupait un numéro
/// d'affichage de plus, jusqu'à épuiser les 30 numéros essayés. `SIGKILL`
/// ne sert que si le serveur ne s'est pas arrêté au bout de 5 s.
pub fn shutdown() {
    if let Ok(mut slot) = XEPHYR.lock()
        && let Some(mut child) = slot.take()
    {
        let terminated = Command::new("kill")
            .args(["-TERM", &child.id().to_string()])
            .status()
            .is_ok_and(|s| s.success());
        if terminated {
            for _ in 0..50 {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    return;
                }
                sleep(Duration::from_millis(100));
            }
        }
        // Le serveur peut déjà être terminé : erreur sans conséquence.
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Commande dirigée vers l'affichage des émulateurs.
///
/// # Erreurs
/// Affichage indisponible.
pub fn on_display(program: impl AsRef<std::ffi::OsStr>) -> Result<Command, String> {
    let mut c = Command::new(program);
    c.env("DISPLAY", display()?);
    Ok(c)
}

/// Identifiant de la première fenêtre X11 dont la classe est `class`.
pub fn find_window(class: &str) -> Option<String> {
    let tree = on_display("xwininfo")
        .ok()?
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
        let Ok(mut xkill) = on_display("xkill") else {
            return;
        };
        let _ = xkill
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
    let info = on_display("xwininfo")?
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
    // La fenêtre SDL n'est pas lisible directement : on découpe l'écran
    // (de l'affichage isolé : aucune autre fenêtre ne peut la recouvrir).
    let status = on_display("import")?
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
        .env("DISPLAY", display()?)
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
    let status = on_display("python3")?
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
    let status = on_display("python3")?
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
