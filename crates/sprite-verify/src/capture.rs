//! Capture d'une fenêtre d'émulateur (X11, ImageMagick) et lancement
//! temporisé.

use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

/// Capture le contenu de la fenêtre X11 dont le nom de classe est `class`.
pub fn capture_window(class: &str, out: &Path) -> Result<(), String> {
    let tree = Command::new("xwininfo")
        .args(["-root", "-tree"])
        .output()
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&tree.stdout);
    let needle = format!("(\"{class}\" \"{class}\")");
    let id = text
        .lines()
        .find(|l| l.contains(&needle))
        .and_then(|l| l.split_whitespace().next())
        .ok_or_else(|| format!("fenêtre {class} introuvable"))?
        .to_owned();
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
