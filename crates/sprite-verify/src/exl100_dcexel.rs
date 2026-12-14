//! Contre-vérification Exelvision EXL 100 dans **DCExel** (Daniel Coulom,
//! Windows, sous wine), dans un serveur Xephyr isolé, comme dcmoto
//! ([`crate::thomson`]).
//!
//! Licence de DCExel : usage privé ; les fichiers et captures qu'il produit
//! ne sont pas diffusables. L'exécutable est extrait de l'archive de
//! l'utilisateur dans `target/verify-cache/exl100-dcexel/dcexel/` (jamais
//! dans le dépôt), les captures restent sous `target/verify/exl100-dcexel/`
//! et seuls des résultats textuels (nombres de pixels différents…) sont
//! rapportés.

use crate::thomson::Env;
use crate::{Outcome, work_dir};
use sprite_core::Rgba8;
use sprite_formats::basic::exl100::{Dialect, Names, VARIABLE_SIZE, crunch, tokenize_typed};
use sprite_formats::png_io::decode_png;
use sprite_render::Image;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Pilote de DCExel (Python, ctypes, XTest), sur `$DISPLAY` (Xephyr isolé).
/// Lit un fichier de commandes, une par ligne.
pub(crate) const DRIVER_PY: &str = r#""""Pilotage de DCExel (wine) sur l'affichage $DISPLAY (Xephyr isolé).

Usage : dcx.py <exe> <fichier de commandes> <répertoire des captures>
Commandes : wait TITRE [délai] | click TITRE dx dy [double] | rclick TITRE dx dy
            | key KEYSYM… | sleep S | shot NOM | tree NOM | gone TITRE [délai]
TITRE : sous-chaîne du titre (les espaces s'écrivent « _ »).
"""
import ctypes, re, subprocess, sys, time

EXE = sys.argv[1]
OUT = sys.argv[3]

x = ctypes.CDLL('libX11.so.6')
t = ctypes.CDLL('libXtst.so.6')
x.XOpenDisplay.restype = ctypes.c_void_p
x.XStringToKeysym.restype = ctypes.c_ulong
x.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
t.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
t.XTestFakeButtonEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
t.XTestFakeMotionEvent.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_ulong]
x.XRaiseWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
x.XFlush.argtypes = [ctypes.c_void_p]
x.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
d = x.XOpenDisplay(None)
if not d:
    sys.exit('affichage inaccessible')


def tree():
    return subprocess.run(['xwininfo', '-root', '-tree'], capture_output=True, text=True).stdout


def wins():
    res = []
    for line in tree().splitlines():
        if '("%s"' % EXE not in line.lower():
            continue
        m = re.match(r'\s*(0x[0-9a-f]+) "(.*)": .*\s(\d+)x(\d+)\+-?\d+\+-?\d+\s+\+(-?\d+)\+(-?\d+)', line)
        if m:
            wid, title, w, h, wx, wy = m.groups()
            res.append((int(wid, 16), title, int(wx), int(wy), int(w), int(h)))
    return res


def find(title, timeout=15.0):
    end = time.time() + timeout
    while time.time() < end:
        for wd in wins():
            if title in wd[1] and wd[4] > 50:
                return wd
        time.sleep(0.2)
    sys.exit('fenêtre introuvable : %s' % title)


def click(title, dx, dy, button=1, double=False):
    wid, _, wx, wy, _, _ = find(title)
    x.XRaiseWindow(d, wid)
    x.XSync(d, 0)
    time.sleep(0.2)
    t.XTestFakeMotionEvent(d, -1, wx + dx, wy + dy, 0)
    x.XFlush(d)
    time.sleep(0.25)
    for _ in range(2 if double else 1):
        t.XTestFakeButtonEvent(d, button, 1, 0)
        x.XFlush(d)
        time.sleep(0.06)
        t.XTestFakeButtonEvent(d, button, 0, 0)
        x.XFlush(d)
        time.sleep(0.06)
    time.sleep(0.4)


def key(names):
    for k in names:
        mods = []
        while '+' in k and len(k) > 1:
            m, k = k.split('+', 1)
            mods.append(m)
        codes = [x.XKeysymToKeycode(d, x.XStringToKeysym(m.encode())) for m in mods]
        kc = x.XKeysymToKeycode(d, x.XStringToKeysym(k.encode()))
        for c in codes:
            t.XTestFakeKeyEvent(d, c, 1, 0)
        t.XTestFakeKeyEvent(d, kc, 1, 0); x.XFlush(d); time.sleep(0.08)
        t.XTestFakeKeyEvent(d, kc, 0, 0)
        for c in reversed(codes):
            t.XTestFakeKeyEvent(d, c, 0, 0)
        x.XFlush(d); time.sleep(0.12)


for raw in open(sys.argv[2], encoding='utf-8'):
    w = raw.split()
    if not w or w[0].startswith('#'):
        continue
    c, a = w[0], w[1:]
    title = a[0].replace('_', ' ') if a else ''
    if c == 'wait':
        find(title, float(a[1]) if len(a) > 1 else 30.0)
    elif c == 'gone':
        end = time.time() + (float(a[1]) if len(a) > 1 else 15.0)
        while any(title in wd[1] and wd[4] > 50 for wd in wins()):
            if time.time() > end:
                sys.exit('fenêtre toujours ouverte : %s' % title)
            time.sleep(0.2)
    elif c == 'click':
        click(title, int(a[1]), int(a[2]), double=len(a) > 3)
    elif c == 'rclick':
        click(title, int(a[1]), int(a[2]), button=3)
    elif c == 'key':
        key(a)
    elif c == 'sleep':
        time.sleep(float(a[0]))
    elif c == 'shot':
        subprocess.run(['import', '-window', 'root', '%s/%s.png' % (OUT, a[0])], check=True)
    elif c == 'tree':
        open('%s/%s.txt' % (OUT, a[0]), 'w').write(tree())
    else:
        sys.exit('commande inconnue : %s' % c)
"#;

/// Archive ou exécutable de DCExel : variable `DCEXEL`, sinon la plus
/// récente `dcexel_*.zip` de `~/Emulations/Exelvision`.
pub(crate) fn find_dcexel() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("DCEXEL") {
        return Some(PathBuf::from(p));
    }
    let dir = Path::new(&std::env::var("HOME").ok()?).join("Emulations/Exelvision");
    std::fs::read_dir(&dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("dcexel_") && n.ends_with(".zip"))
        })
        .max()
}

/// Version de DCExel d'après le nom de l'archive (`dcexel_20240512` →
/// `2024.05.12`).
pub(crate) fn version_of(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let digits: String = stem.chars().filter(char::is_ascii_digit).collect();
    if digits.len() == 8 {
        format!("{}.{}.{}", &digits[..4], &digits[4..6], &digits[6..])
    } else {
        stem.to_owned()
    }
}

/// Environnement wine de DCExel : exécutable extrait (ou copié) dans le
/// dossier jetable, préfixe jetable, pilote écrit dans `dir`.
pub(crate) fn setup(dir: &Path) -> Result<(Env, String), String> {
    for tool in [
        "Xephyr",
        "wine",
        "wineserver",
        "wineboot",
        "python3",
        "import",
        "xwininfo",
        "unzip",
    ] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let src = find_dcexel().ok_or("DCExel introuvable (variable DCEXEL)")?;
    let version = version_of(&src);
    let cache =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/verify-cache/exl100-dcexel");
    let emu = cache.join("dcexel");
    // Dossier de l'émulateur refait à chaque exécution (aucun reste d'une
    // exécution précédente : .ini, cartouches, cassettes).
    if emu.exists() {
        std::fs::remove_dir_all(&emu).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(&emu).map_err(|e| e.to_string())?;
    let exe = if src.extension().is_some_and(|e| e == "zip") {
        let out = std::process::Command::new("unzip")
            .args(["-o", "-j", "-q"])
            .arg(&src)
            .arg("*.exe")
            .arg("-d")
            .arg(&emu)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!(
                "extraction de DCExel : {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        std::fs::read_dir(&emu)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .find(|n| n.to_lowercase().ends_with(".exe"))
            .ok_or("aucun .exe dans l'archive de DCExel")?
    } else {
        let name = src
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("nom de DCExel")?
            .to_owned();
        std::fs::copy(&src, emu.join(&name)).map_err(|e| e.to_string())?;
        name
    };
    let driver = dir.join("dcx.py");
    std::fs::write(&driver, DRIVER_PY).map_err(|e| e.to_string())?;
    let display = crate::capture::display()?;
    let env = Env {
        display,
        prefix: cache.join("wineprefix"),
        emu,
        exe,
        driver,
    };
    if !env.prefix.join("system.reg").exists() {
        env.wine("wineboot")
            .arg("-i")
            .status()
            .map_err(|e| e.to_string())?;
    }
    Ok((env, version))
}

/// Exécute le fichier de commandes `script` du pilote ; captures dans `out`.
pub(crate) fn drive_script(env: &Env, script: &Path, out: &Path) -> Result<(), String> {
    let o = std::process::Command::new("python3")
        .arg("-I")
        .arg(&env.driver)
        .arg(env.exe.to_lowercase())
        .arg(script)
        .arg(out)
        .env("DISPLAY", env.display)
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(())
    } else {
        Err(format!(
            "pilote DCExel : {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

/// Titre (partiel) de la fenêtre principale de DCExel.
const MAIN: &str = "Emulateur de tous les ordinateurs Exelvision";

/// Démarrage : boîte « A propos » (licence) fermée par OK ; Outils →
/// Paramètres → « Accélération matérielle » décochée (sinon l'image est
/// agrandie avec un filtrage qui mélange les couleurs de deux lignes
/// voisines, mesuré), OK ; Outils → Périphériques → Cartouche ordinateur,
/// Charger → premier (seul) fichier `.rom` du dossier → Ouvrir, Hardreset,
/// OK.
const BOOT: &str = "wait A_propos 60
click A_propos 247 288
wait Emulateur 30
sleep 2
click Emulateur 68 11
sleep 1
click Emulateur 104 48
wait paramètres 10
sleep 1
click paramètres 246 223
sleep 0.5
click paramètres 375 345
sleep 2
click Emulateur 68 11
sleep 1
click Emulateur 104 31
wait périphériques 10
click périphériques 367 46
wait Ouvrir 10
sleep 1
click Ouvrir 150 43
click Ouvrir 504 304
sleep 2
click périphériques 337 449
sleep 1
click périphériques 457 449
sleep 6
";

/// Frappe : Fichier → Simuler le clavier → Oui (fichier texte) → premier
/// (seul) fichier `.txt` du dossier → Ouvrir.
const TYPE: &str = "click Emulateur 22 11
sleep 1
click Emulateur 66 65
wait Simuler_le_clavier 10
click Simuler_le_clavier 78 61
wait Ouvrir 10
sleep 1
click Ouvrir 39 44
click Ouvrir 373 190
sleep 1
";

/// Une exécution de DCExel : wine lancé, cartouche chargée.
pub(crate) struct Session<'a> {
    env: &'a Env,
    child: Child,
    dir: PathBuf,
    scripts: usize,
}

impl<'a> Session<'a> {
    /// Vide le dossier de DCExel (hors exécutable et `.ini`), y copie la
    /// cartouche `cart`, lance DCExel et la démarre.
    pub(crate) fn start(env: &'a Env, dir: &Path, cart: &Path) -> Result<Self, String> {
        clean(&env.emu)?;
        let name = cart.file_name().ok_or("nom de la cartouche")?;
        std::fs::copy(cart, env.emu.join(name)).map_err(|e| format!("{} : {e}", cart.display()))?;
        let child = env
            .wine("wine")
            .arg(&env.exe)
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut s = Self {
            env,
            child,
            dir: dir.to_path_buf(),
            scripts: 0,
        };
        sleep(Duration::from_secs(1));
        s.script(BOOT)?;
        Ok(s)
    }

    /// Exécute un fichier de commandes du pilote.
    pub(crate) fn script(&mut self, body: &str) -> Result<(), String> {
        self.scripts += 1;
        let path = self.dir.join(format!("commandes-{}.txt", self.scripts));
        std::fs::write(&path, body).map_err(|e| e.to_string())?;
        drive_script(self.env, &path, &self.dir)
    }

    /// Fait taper `text` par DCExel (fichier texte, fins de ligne CR LF).
    /// Une ligne vide est tapée d'abord : le premier caractère du fichier
    /// est perdu (mesuré).
    pub(crate) fn type_text(&mut self, text: &str) -> Result<(), String> {
        let mut file = String::from("\r\n");
        for l in text.lines() {
            file.push_str(l);
            file.push_str("\r\n");
        }
        std::fs::write(self.env.emu.join("clavier.txt"), &file).map_err(|e| e.to_string())?;
        std::fs::write(self.dir.join("clavier.txt"), &file).map_err(|e| e.to_string())?;
        self.script(TYPE)
    }

    /// Capture l'écran Xephyr dans `png` ; rend l'origine de la fenêtre
    /// principale de DCExel.
    pub(crate) fn capture(&self, png: &Path) -> Result<(u32, u32), String> {
        let ok = Command::new("import")
            .args(["-display", self.env.display, "-window", "root"])
            .arg(png)
            .status()
            .map_err(|e| e.to_string())?
            .success();
        if !ok {
            return Err("capture impossible (import)".into());
        }
        let tree = Command::new("xwininfo")
            .args(["-display", self.env.display, "-root", "-tree"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .map_err(|e| e.to_string())?;
        tree.lines()
            .find(|l| l.contains(MAIN))
            .and_then(|l| l.split_whitespace().last())
            .and_then(|g| {
                let mut it = g.trim_start_matches('+').split('+');
                Some((
                    it.next()?.parse::<u32>().ok()?,
                    it.next()?.parse::<u32>().ok()?,
                ))
            })
            .ok_or_else(|| "fenêtre de DCExel introuvable".into())
    }

    /// Arrête DCExel (`wineserver -k`) et vide son dossier.
    pub(crate) fn stop(mut self) -> Result<(), String> {
        self.env.kill();
        // Déjà terminé par wineserver -k : erreur sans conséquence.
        let _ = self.child.kill();
        let _ = self.child.wait();
        clean(&self.env.emu)
    }
}

/// Supprime du dossier de DCExel tout ce qui n'est ni l'exécutable ni son
/// `.ini` (cartouches, fichiers tapés, cassettes, sorties de DCExel).
fn clean(emu: &Path) -> Result<(), String> {
    for e in std::fs::read_dir(emu)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
    {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if name.ends_with(".exe") || name.ends_with(".ini") || e.path().is_dir() {
            continue;
        }
        std::fs::remove_file(e.path()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Largeur de l'image de DCExel (points du TMS3556 : 8 + 320 + 8).
pub(crate) const DCX_WIDTH: u32 = 336;
/// Hauteur de l'image de DCExel (lignes : 10 + 250 + 10).
pub(crate) const DCX_HEIGHT: u32 = 270;
/// Lignes de marge au-dessus des 250 lignes de la page.
pub(crate) const DCX_TOP: u32 = 10;
/// Facteur d'échelle de la fenêtre (taille d'affichage 100 %).
pub(crate) const SCALE: u32 = 2;
/// Origine de l'image dans la fenêtre principale (position X11 de la
/// fenêtre wine, barre de menu comprise), mesurée.
pub(crate) const ORIGIN: (u32, u32) = (2, 21);

/// Mesure d'une capture : pixels différents (sur 336 × 270), premier écart,
/// carrés de 2 × 2 non uniformes.
#[derive(Debug, Clone, Default)]
pub(crate) struct Measure {
    pub(crate) mismatches: usize,
    pub(crate) first: Option<String>,
    pub(crate) uneven: usize,
}

/// RVB affiché par DCExel pour un code de couleur (0 à 7).
pub(crate) fn dcx_rgb(code: u8) -> Rgba8 {
    sprite_hardware::profiles::exl100::PALETTE
        .iter()
        .find(|p| p.code == u32::from(code & 7))
        .map_or(Rgba8::BLACK, |p| p.rgb)
}

/// Compare l'image de DCExel (capture `img`, fenêtre en `win`, origine
/// `origin`) aux codes attendus `want(x, y)` pour `x < 336`, `y < 270`.
pub(crate) fn measure(
    img: &Image,
    win: (u32, u32),
    origin: (u32, u32),
    want: impl Fn(u32, u32) -> u8,
) -> Measure {
    let mut m = Measure::default();
    for y in 0..DCX_HEIGHT {
        for x in 0..DCX_WIDTH {
            let (sx, sy) = (win.0 + origin.0 + SCALE * x, win.1 + origin.1 + SCALE * y);
            let got = img.get(sx, sy).unwrap_or(Rgba8::BLACK);
            let block = [(1, 0), (0, 1), (1, 1)]
                .iter()
                .all(|&(dx, dy)| img.get(sx + dx, sy + dy) == Some(got));
            m.uneven += usize::from(!block);
            let code = want(x, y);
            let rgb = dcx_rgb(code);
            if (rgb.r, rgb.g, rgb.b) != (got.r, got.g, got.b) {
                m.mismatches += 1;
                m.first.get_or_insert_with(|| {
                    format!(
                        "({x}, {y}) : code {code} attendu, RVB capturé ({}, {}, {})",
                        got.r, got.g, got.b
                    )
                });
            }
        }
    }
    m
}

/// Code attendu au point (x, y) de l'image de DCExel d'après l'image du
/// modèle (`Screen::image` : 336 × 252, une ligne de marge en haut et en
/// bas) : les 250 lignes de la page en `DCX_TOP..`, la marge (couleur de la
/// première ligne de marge du modèle) ailleurs.
pub(crate) fn from_model(image: &[u8]) -> impl Fn(u32, u32) -> u8 + '_ {
    use sprite_formats::native::exl100::IMAGE_WIDTH;
    move |x, y| {
        let row = if (DCX_TOP..DCX_TOP + 250).contains(&y) {
            y - DCX_TOP + 1
        } else {
            0
        };
        image[(row * IMAGE_WIDTH + x) as usize]
    }
}

/// Comme [`from_model`], avec le défaut de recopie de MAME 0.264 appliqué
/// au modèle (les points 1 à 168 de chaque ligne de la page reçoivent le
/// point de gauche, voir [`crate::exl100::compare`]) : sert à montrer que
/// DCExel n'a pas ce décalage.
pub(crate) fn from_model_mame_shift(image: &[u8]) -> impl Fn(u32, u32) -> u8 + '_ {
    let plain = from_model(image);
    move |x, y| {
        if (DCX_TOP..DCX_TOP + 250).contains(&y) && (1..=168).contains(&x) {
            plain(x - 1, y)
        } else {
            plain(x, y)
        }
    }
}

/// Mesure d'une capture déjà faite (`png` dans `dir`).
pub(crate) fn remeasure(
    s: &Session<'_>,
    dir: &Path,
    png: &str,
    want: &dyn Fn(u32, u32) -> u8,
) -> Result<Measure, String> {
    let img = decode_png(&std::fs::read(dir.join(png)).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let win = s.capture(&dir.join("fenetre.png"))?;
    // Capture de travail : seule l'origine de la fenêtre servait.
    let _ = std::fs::remove_file(dir.join("fenetre.png"));
    Ok(measure(&img, win, ORIGIN, want))
}

/// Capture toutes les `every` jusqu'à `0` pixel différent ou `limit` ;
/// rend la meilleure mesure et le nom de sa capture.
pub(crate) fn poll(
    s: &Session<'_>,
    dir: &Path,
    tag: &str,
    limit: Duration,
    every: Duration,
    want: &dyn Fn(u32, u32) -> u8,
) -> Result<(Measure, String, f64), String> {
    let start = Instant::now();
    let mut best: Option<(Measure, String, f64)> = None;
    let mut n = 0;
    loop {
        sleep(every);
        n += 1;
        let name = format!("capture-{tag}-{n:03}.png");
        let path = dir.join(&name);
        let win = s.capture(&path)?;
        let img = decode_png(&std::fs::read(&path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let m = measure(&img, win, ORIGIN, want);
        let t = start.elapsed().as_secs_f64();
        let done = m.mismatches == 0;
        if best.as_ref().is_none_or(|b| m.mismatches <= b.0.mismatches) {
            // Capture précédente devenue inutile : suppression facultative.
            if let Some((_, old, _)) = &best {
                let _ = std::fs::remove_file(dir.join(old));
            }
            best = Some((m, name, t));
        } else {
            let _ = std::fs::remove_file(&path);
        }
        if done || start.elapsed() >= limit {
            break;
        }
    }
    best.ok_or_else(|| "aucune capture".into())
}

/// Programme chargeur ExelBASIC de `bytes` en `>C500` : lignes `n CALL
/// POKE(adresse,o1,…)` d'au plus 80 caractères (numéro compris) et d'au
/// plus [`Dialect::max_tokens`] octets tokenisés (au-delà : `Err 27` à la
/// frappe), puis `n CALL EXEC(50432)`, et `RUN`. Un programme plutôt que
/// des commandes directes : en mode direct, la limite est plus basse
/// (`Err 27` dès 19 valeurs, mesuré dans DCExel).
pub(crate) fn loader(bytes: &[u8]) -> String {
    let fits = |s: &str| {
        crunch(Dialect::ExelBasic, s, &mut Names::default())
            .is_ok_and(|t| t.len() <= Dialect::ExelBasic.max_tokens())
    };
    let mut lines = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let n = 10 * (lines.len() + 1);
        let mut s = format!("{n} CALL POKE({}", 0xC500 + i);
        while i < bytes.len() {
            let v = format!(",{}", bytes[i]);
            let body = s.split_once(' ').map_or("", |(_, b)| b);
            if s.len() + v.len() + 1 > 80 || !fits(&format!("{body}{v})")) {
                break;
            }
            s.push_str(&v);
            i += 1;
        }
        s.push(')');
        lines.push(s);
    }
    lines.push(format!("{} CALL EXEC(50432)", 10 * (lines.len() + 1)));
    lines.push("RUN".into());
    lines.join("\n") + "\n"
}

/// Calibrage (`DCEXEL_CALIBRATE`) : meilleure origine autour de
/// [`ORIGIN`] et couleurs capturées par code attendu.
fn calibrate(img: &Image, win: (u32, u32), want: &dyn Fn(u32, u32) -> u8) -> Vec<String> {
    let mut out = Vec::new();
    for oy in ORIGIN.1 - 2..=ORIGIN.1 + 2 {
        for ox in ORIGIN.0 - 2..=ORIGIN.0 + 2 {
            let m = measure(img, win, (ox, oy), want);
            out.push(format!(
                "  origine ({ox}, {oy}) : {} différent(s)",
                m.mismatches
            ));
        }
    }
    let mut seen = std::collections::BTreeMap::new();
    for y in 0..DCX_HEIGHT {
        for x in 0..DCX_WIDTH {
            let c = img
                .get(win.0 + ORIGIN.0 + SCALE * x, win.1 + ORIGIN.1 + SCALE * y)
                .unwrap_or(Rgba8::BLACK);
            *seen.entry((want(x, y), c.r, c.g, c.b)).or_insert(0usize) += 1;
        }
    }
    for ((code, r, g, b), n) in seen {
        out.push(format!("  code {code} → ({r}, {g}, {b}) × {n}"));
    }
    out
}

/// Cas de `exl100` (programme d'exemple de `exl100-asm`) : binaire déposé
/// par `CALL POKE` tapés, puis `CALL EXEC(50432)`.
fn run_asm(env: &Env, dir: &Path, cart: &Path) -> Result<(bool, Vec<String>), String> {
    use crate::exl100::{Case, build_export, cases, expected, frame_bytes};
    use sprite_formats::asm::exl100::{Example, example_binary};
    use sprite_formats::export::exl100_example_positions;
    let only = std::env::var("DCEXEL_CASE").ok();
    let mut ok = true;
    let mut details = Vec::new();
    for Case {
        tag,
        title,
        project,
        custom,
        border,
        pattern,
    } in cases()?
    {
        if only
            .as_deref()
            .is_some_and(|o| !o.split(',').any(|t| t == tag))
        {
            continue;
        }
        details.push(format!("— exl100 {tag} : {title} —"));
        let d = dir.join(format!("asm-{tag}"));
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let s = project.sheets[0].sprites[0].size;
        let positions = custom.unwrap_or_else(|| exl100_example_positions(s.width, s.height));
        let e = Example {
            border,
            pattern,
            positions: &positions,
        };
        let frame = frame_bytes(&project)?;
        let bin = example_binary(&e, &frame).map_err(|e| e.to_string())?;
        if custom_is_export(tag) && build_export(&d, &project)? != bin {
            return Err(format!("{tag} : binaire de l'export différent"));
        }
        let (screen, _) = expected(&project, &e)?;
        let image = screen.image();
        let text = loader(&bin);
        let lines = text.lines().count();
        let start = Instant::now();
        let mut session = Session::start(env, &d, cart)?;
        let result = session.type_text(&text).and_then(|()| {
            poll(
                &session,
                &d,
                tag,
                Duration::from_secs(240),
                Duration::from_secs(5),
                &from_model(&image),
            )
        });
        let shifted = result.as_ref().ok().and_then(|(_, name, _)| {
            remeasure(&session, &d, name, &from_model_mame_shift(&image)).ok()
        });
        let calib = if std::env::var("DCEXEL_CALIBRATE").is_ok() {
            result.as_ref().ok().and_then(|(_, name, _)| {
                let img = decode_png(&std::fs::read(d.join(name)).ok()?).ok()?;
                let win = session.capture(&d.join("calibrage.png")).ok()?;
                Some(calibrate(&img, win, &from_model(&image)))
            })
        } else {
            None
        };
        session.stop()?;
        let (m, name, t) = result?;
        ok &= m.mismatches == 0 && m.uneven == 0;
        details.push(format!(
            "  {} octets déposés par un chargeur ExelBASIC tapé ({} lignes de CALL POKE, CALL EXEC(50432), RUN) ; écran {DCX_WIDTH} × {DCX_HEIGHT} ↔ modèle : {} pixel(s) différent(s) à {t:.0} s ({:.0} s en tout ; {name}) ; carrés 2 × 2 non uniformes : {}",
            bin.len(),
            lines - 2,
            m.mismatches,
            start.elapsed().as_secs_f64(),
            m.uneven
        ));
        if let Some(f) = m.first {
            details.push(format!("  premier écart : {f}"));
        }
        if let Some(sh) = shifted {
            details.push(format!(
                "  même capture ↔ modèle avec le décalage de MAME 0.264 (points 1 à 168 décalés) : {} pixel(s) différent(s)",
                sh.mismatches
            ));
        }
        details.extend(calib.unwrap_or_default());
    }
    Ok((ok, details))
}

/// Lignes de test pour DCExel : le `CALL POKE(PRES,R)` des lignes de
/// [`crate::exl100_basic`] (relevé dans MAME par une écoute des écritures)
/// devient `IF R<>c THEN GOSUB m`, où `m` (ligne ajoutée après le
/// programme) affiche la frame 0 du sprite 0 à `marker` : un code différent
/// de l'attendu change l'écran.
pub(crate) fn dcexel_tests(
    pre: &crate::exl100_basic::Prepared,
    marker: (u32, u32),
) -> Result<String, String> {
    let last: u32 = pre
        .text
        .lines()
        .last()
        .and_then(|l| l.split(' ').next())
        .and_then(|n| n.parse().ok())
        .ok_or("dernier numéro de ligne")?;
    let m = last + 1;
    let suffix = format!(":CALL POKE({},R)", pre.g.entries.result);
    let mut out = String::new();
    for (line, code) in pre.tests.lines().zip(&pre.codes) {
        let head = line
            .strip_suffix(&suffix)
            .ok_or_else(|| format!("ligne de test inattendue : {line}"))?;
        out.push_str(&format!("{head}:IF R<>{code} THEN GOSUB {m}\n"));
    }
    if pre.tests.lines().count() != pre.codes.len() {
        return Err("lignes de test et codes en nombre différent".into());
    }
    if !pre.codes.is_empty() {
        out.push_str(&format!(
            "{m} S=0:F=0:X={}:Y={}:GOSUB {}:RETURN\n",
            marker.0, marker.1, pre.g.draw_line
        ));
    }
    if let Some(l) = out.lines().find(|l| l.len() > 80) {
        return Err(format!("ligne de test de plus de 80 caractères : {l}"));
    }
    Ok(out)
}

/// Position de la marque (colonne de groupe, ligne de la bande) : la
/// première où la frame 0 du sprite 0 change au moins 16 points de l'écran
/// attendu.
pub(crate) fn marker(pre: &crate::exl100_basic::Prepared) -> Result<(u32, u32), String> {
    let frame = &pre.frames[0][0];
    let (g, h) = (u32::from(frame[0]), u32::from(frame[1]));
    let top = 10 * pre.g.layout.top_rows;
    let want = pre.screen.image();
    for y in 0..=pre.g.layout.lines.saturating_sub(h) {
        for x in 0..=40u32.saturating_sub(g) {
            let mut s = pre.screen.clone();
            if !s.draw(frame, x, top + y).map_err(|e| e.to_string())? {
                continue;
            }
            let diff = s.image().iter().zip(&want).filter(|(a, b)| a != b).count();
            if diff >= 16 {
                return Ok((x, y));
            }
        }
    }
    Err("aucune position de marque visible".into())
}

/// Décalage de la RAM du TMS7020 (`>C000` à `>C7FF`) dans l'état sauvé
/// (`.mrx`, touche F11) de DCExel 2024.05.12 : relevé en déposant des
/// octets connus par `CALL POKE` (format non documenté ; voir
/// [`MRX_CART`]).
const MRX_RAM: usize = 0x7E4;
/// Décalage de la VRAM (32 Ko) dans l'état sauvé : relevé sur le
/// programme tokenisé et la page de texte d'ExelBASIC+.
const MRX_VRAM: usize = 0x1_AFE4;
/// Décalage de l'image de la cartouche dans l'état sauvé : sert de témoin
/// (ses octets à partir de `>200` doivent être ceux de la cartouche), pour
/// refuser un état d'une autre version de DCExel.
const MRX_CART: usize = 0x2_AFE4;

/// Fait sauver l'état par DCExel (F11), le garde dans `dir/etat.mrx`
/// (usage privé) et le rend.
fn save_state(session: &mut Session<'_>, dir: &Path) -> Result<Vec<u8>, String> {
    session.script("key F11\nsleep 4\n")?;
    let state = std::fs::read_dir(&session.env.emu)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mrx")))
        .ok_or("état non sauvé par DCExel (F11)")?;
    let bytes = std::fs::read(&state).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("etat.mrx"), &bytes).map_err(|e| e.to_string())?;
    std::fs::remove_file(&state).map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// Relit dans l'état sauvé le programme tokenisé, la page mixte, le bloc
/// de code et le tampon, et les compare à ceux de l'éditeur ; `typed` =
/// texte tapé (sans `RUN`). Rend (conforme, lignes du rapport).
fn check_state(
    state: &[u8],
    cart: &[u8],
    pre: &crate::exl100_basic::Prepared,
    dialect: Dialect,
    typed: &str,
) -> Result<(bool, Vec<String>), String> {
    let get = |at: usize, len: usize| {
        state
            .get(at..at + len)
            .ok_or_else(|| format!("état trop court ({} octets)", state.len()))
    };
    if cart.len() <= 0x200 || get(MRX_CART + 0x200, cart.len() - 0x200)? != &cart[0x200..] {
        return Err(
            "état sauvé : cartouche absente à l'endroit attendu (autre version de DCExel ?)".into(),
        );
    }
    let vram = get(MRX_VRAM, 0x8000)?;
    let ram = get(MRX_RAM, 0x800)?;
    let mut lines = Vec::new();
    // 1. Programme et lignes de test.
    let (want, names) = tokenize_typed(dialect, typed).map_err(|e| e.to_string())?;
    let ps = usize::from(dialect.program_start());
    let prog_ok = vram.get(ps..ps + want.len()) == Some(want.as_slice());
    lines.push(format!(
        "  état sauvé (F11) relu : programme et lignes de test en VRAM (>{ps:04X}, {} octets) ↔ tokenisation de l'éditeur : {}",
        want.len(),
        if prog_ok { "identique" } else { "DIFFÉRENT" }
    ));
    // 2. Page mixte.
    let l = pre.g.layout;
    let (p0, p1) = (
        usize::from(l.page),
        usize::from(l.page) + l.bytes() as usize,
    );
    let page_diff = vram.get(p0..p1).map_or(usize::MAX, |p| {
        p.iter().zip(&pre.page).filter(|(a, b)| a != b).count()
    });
    // 3. Rien d'écrit entre les variables (12 n + 1 octets après le
    // programme) et la page, ni entre la page et la table des noms.
    let vars_end = ps + want.len() + VARIABLE_SIZE * names.0.len() + 1;
    let names_bottom = usize::from(dialect.text_page()) - names.table_len();
    let stray = (vars_end..p0)
        .chain(p1..names_bottom)
        .filter(|&a| vram[a] != 0)
        .count();
    lines.push(format!(
        "  page mixte (>{:04X}, {} octets) ↔ modèle : {page_diff} octet(s) différent(s) ; octets non nuls entre les variables (fin calculée >{:04X}) et la page, ou entre la page et la table des noms : {stray}",
        l.page,
        l.bytes(),
        vars_end - 1
    ));
    // 4. RAM : DRAW et EXLDRW intacts, tampon = dernière frame.
    let e = &pre.g.entries;
    let (org, px) = (0x500, usize::from(e.px - 0xC000));
    let code_ok = ram.get(org..px) == pre.g.code_bytes.get(..px - org);
    let buffer_ok = pre.last_frame.as_ref().is_none_or(|f| {
        let b = usize::from(e.buffer - 0xC000);
        ram.get(b..b + f.len()) == Some(f.as_slice())
    });
    lines.push(format!(
        "  RAM >C500 : DRAW et EXLDRW {}, tampon {}",
        if code_ok { "intacts" } else { "MODIFIÉS" },
        if buffer_ok {
            "= dernière frame déposée"
        } else {
            "DIFFÉRENT"
        }
    ));
    // 5. Page de texte du BASIC (paires attribut, caractère) : pas d'erreur.
    let text: String = vram[usize::from(dialect.text_page())..]
        .iter()
        .skip(1)
        .step_by(2)
        .map(|&c| {
            if (0x20..0x7F).contains(&c) {
                char::from(c)
            } else {
                ' '
            }
        })
        .collect();
    let err = text.contains("Err");
    if err {
        lines.push(format!(
            "  page de texte du BASIC : message d'erreur ({})",
            text.trim()
        ));
    }
    Ok((
        prog_ok && page_diff == 0 && stray == 0 && code_ok && buffer_ok && !err,
        lines,
    ))
}

/// Cas de `exl100-basic` : programme exporté, lignes de test et `RUN`
/// tapés par DCExel, sous ExelBASIC (`plus` faux) ou sous ExelBASIC+
/// (`plus` vrai : option `cartouche=basicplus`, cartouche `cart` =
/// `EXLBASPL.ROM`).
fn run_basic(
    env: &Env,
    dir: &Path,
    cart: &Path,
    plus: bool,
) -> Result<(bool, Vec<String>), String> {
    use crate::exl100_basic::{cases, prepare};
    use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
    let only = std::env::var("DCEXEL_CASE").ok();
    let mut ok = true;
    let mut details = Vec::new();
    for c in cases()? {
        if c.end_basic
            || only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|t| t == c.tag))
        {
            continue;
        }
        let mut c = c;
        let (label, prefix) = if plus {
            c.options.push("cartouche=basicplus");
            ("exl100-basic (cartouche=basicplus, ExelBASIC+)", "plus")
        } else {
            ("exl100-basic", "basic")
        };
        details.push(format!("— {label} {} : {} —", c.tag, c.title));
        let d = dir.join(format!("{prefix}-{}", c.tag));
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let opts = ExportOptions::parse(c.options.iter().copied()).map_err(|e| e.to_string())?;
        let files = run_export_with(&c.project, "exl100-basic", &ExportScope::Project, &opts)
            .map_err(|e| e.to_string())?;
        for f in &files {
            std::fs::write(d.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
        }
        let pre = prepare(&c, &files)?;
        let mark = marker(&pre)?;
        let tests = dcexel_tests(&pre, mark)?;
        let text = format!("{}{tests}RUN\n", pre.text);
        let image = pre.screen.image();
        let start = Instant::now();
        let mut session = Session::start(env, &d, cart)?;
        let result = session.type_text(&text).and_then(|()| {
            poll(
                &session,
                &d,
                c.tag,
                Duration::from_secs(1200),
                Duration::from_secs(10),
                &from_model(&image),
            )
        });
        let state = match &result {
            Ok(_) => Some(save_state(&mut session, &d)),
            Err(_) => None,
        };
        session.stop()?;
        let (m, name, t) = result?;
        ok &= m.mismatches == 0 && m.uneven == 0;
        let dialect = if plus {
            Dialect::ExelBasicPlus
        } else {
            Dialect::ExelBasic
        };
        let cart_bytes = std::fs::read(cart).map_err(|e| e.to_string())?;
        let checked = state.map(|st| {
            st.and_then(|st| {
                check_state(
                    &st,
                    &cart_bytes,
                    &pre,
                    dialect,
                    &format!("{}{tests}", pre.text),
                )
            })
        });
        details.push(format!(
            "  {} lignes ({} caractères) et {} ligne(s) de test (codes attendus {:?}, marque en {mark:?}) tapées, puis RUN ; écran {DCX_WIDTH} × {DCX_HEIGHT} ↔ modèle : {} pixel(s) différent(s) à {t:.0} s ({:.0} s en tout ; {name}) ; carrés 2 × 2 non uniformes : {}",
            pre.g.line_count,
            pre.text.len(),
            pre.codes.len(),
            pre.codes,
            m.mismatches,
            start.elapsed().as_secs_f64(),
            m.uneven
        ));
        if let Some(f) = m.first {
            details.push(format!("  premier écart : {f}"));
        }
        match checked {
            Some(Ok((good, lines))) => {
                ok &= good;
                details.extend(lines);
            }
            Some(Err(e)) => {
                ok = false;
                details.push(format!("  état sauvé : {e}"));
            }
            None => {}
        }
    }
    Ok((ok, details))
}

/// Vrai pour le cas qui reprend le programme de l'export `exl100-asm`.
fn custom_is_export(tag: &str) -> bool {
    tag == "export-16x16"
}

/// Mode sonde : `DCEXEL_PROBE` = fichier de commandes du pilote ;
/// `DCEXEL_FILES` = fichiers copiés dans le dossier de DCExel (séparés par
/// `:`), supprimés à la fin.
fn probe(dir: &Path, script: &str) -> Result<Outcome, String> {
    let (env, version) = setup(dir)?;
    let mut copied = Vec::new();
    for f in std::env::var("DCEXEL_FILES")
        .unwrap_or_default()
        .split(':')
        .filter(|f| !f.is_empty())
    {
        let p = Path::new(f);
        let to = env.emu.join(p.file_name().ok_or("nom de fichier")?);
        std::fs::copy(p, &to).map_err(|e| format!("{f} : {e}"))?;
        copied.push(to);
    }
    let mut emu = env
        .wine("wine")
        .arg(&env.exe)
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(1));
    let driven = drive_script(&env, Path::new(script), dir);
    env.kill();
    // Déjà terminé par wineserver -k : erreur sans conséquence.
    let _ = emu.kill();
    let _ = emu.wait();
    let listing: Vec<String> = std::fs::read_dir(&env.emu)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    clean(&env.emu)?;
    let mut details = vec![format!("sonde DCExel {version} : {}", dir.display())];
    if let Err(e) = driven {
        details.push(e);
    }
    details.push(format!("dossier de DCExel : {listing:?}"));
    Ok(Outcome {
        name: "exl100-dcexel",
        ok: true,
        details,
    })
}

/// Mode sonde de frappe : `DCEXEL_CART` = cartouche, `DCEXEL_TYPE` =
/// texte à taper (`DCEXEL_LINEWISE` : une simulation par ligne, après
/// `DCEXEL_PAUSE` secondes), `DCEXEL_AFTER` = commandes du pilote
/// exécutées ensuite (captures dans le répertoire de travail).
fn probe_typing(dir: &Path, cart: &str, text: &str) -> Result<Outcome, String> {
    let (env, version) = setup(dir)?;
    let text = std::fs::read_to_string(text).map_err(|e| e.to_string())?;
    let pause: f64 = std::env::var("DCEXEL_PAUSE")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(1.0);
    let mut session = Session::start(&env, dir, Path::new(cart))?;
    let typed = if std::env::var("DCEXEL_LINEWISE").is_ok() {
        text.lines().try_for_each(|l| {
            session.type_text(l)?;
            sleep(Duration::from_secs_f64(pause));
            Ok::<(), String>(())
        })
    } else {
        session.type_text(&text)
    };
    let after = match (typed, std::env::var("DCEXEL_AFTER")) {
        (Ok(()), Ok(script)) => std::fs::read_to_string(&script)
            .map_err(|e| e.to_string())
            .and_then(|body| session.script(&body)),
        (r, _) => r,
    };
    // Fichiers écrits par DCExel (état sauvé, cassette…) : gardés sous
    // `target/verify` (usage privé), pour être relus par la sonde.
    let kept = dir.join("sorties-dcexel");
    std::fs::create_dir_all(&kept).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(&env.emu)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file())
    {
        // Ni l'exécutable, ni son .ini, ni la cartouche : seulement ce que
        // DCExel a écrit.
        let name = e.file_name().to_string_lossy().to_lowercase();
        if [".exe", ".ini", ".rom"].iter().any(|x| name.ends_with(x)) {
            continue;
        }
        std::fs::copy(e.path(), kept.join(e.file_name())).map_err(|e| e.to_string())?;
    }
    session.stop()?;
    let mut details = vec![format!(
        "sonde de frappe, DCExel {version} : {}",
        dir.display()
    )];
    if let Err(e) = after {
        details.push(e);
    }
    Ok(Outcome {
        name: "exl100-dcexel",
        ok: true,
        details,
    })
}

/// Cible `exl100-dcexel`.
///
/// # Erreurs
/// Outils, DCExel ou cartouches absents.
pub fn run_target() -> Result<Outcome, String> {
    let dir = work_dir("exl100-dcexel")?;
    if let Ok(script) = std::env::var("DCEXEL_PROBE") {
        return probe(&dir, &script);
    }
    if let (Ok(cart), Ok(text)) = (std::env::var("DCEXEL_CART"), std::env::var("DCEXEL_TYPE")) {
        return probe_typing(&dir, &cart, &text);
    }
    let roms = std::path::absolute(crate::exl100::rom_dir()?).map_err(|e| e.to_string())?;
    let (env, version) = setup(&dir)?;
    let mut details = vec![format!(
        "émulateur : DCExel {version} (Daniel Coulom, http://dcexel.free.fr) sous wine, affichage Xephyr {} (isolé du bureau) ; exécutable extrait dans {} ; cartouches de {} copiées le temps d'une exécution",
        env.display,
        env.emu.display(),
        roms.display()
    )];
    let mut ok = true;
    let what = std::env::var("DCEXEL_PART").unwrap_or_default();
    if what.is_empty() || what == "asm" {
        let (good, d) = run_asm(&env, &dir, &roms.join("EXELBAS.ROM"))?;
        ok &= good;
        details.extend(d);
    }
    if what.is_empty() || what == "basic" {
        let (good, d) = run_basic(&env, &dir, &roms.join("EXELBAS.ROM"), false)?;
        ok &= good;
        details.extend(d);
    }
    if what.is_empty() || what == "plus" {
        let (good, d) = run_basic(&env, &dir, &roms.join("EXLBASPL.ROM"), true)?;
        ok &= good;
        details.extend(d);
    }
    env.kill();
    details.push(format!(
        "captures (usage privé, licence de DCExel) : {}",
        dir.display()
    ));
    Ok(Outcome {
        name: "exl100-dcexel",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_formats::basic::exl100::tokenize;

    #[test]
    fn version_from_archive_name() {
        assert_eq!(
            version_of(Path::new("/x/dcexel_20240512.zip")),
            "2024.05.12"
        );
    }

    /// Le chargeur tient en lignes de 80 caractères et redonne les octets.
    #[test]
    fn loader_lines_carry_the_bytes() {
        let bytes: Vec<u8> = (0..=255).chain(0..=244).collect();
        let text = loader(&bytes);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.iter().all(|l| l.len() <= 80));
        // Ligne de 26 zéros en 50804 refusée par Err 27 dans une première
        // version (122 octets tokenisés) : coupée à 117.
        let zeros = loader(&[0; 400]);
        assert!(
            tokenize(Dialect::ExelBasic, zeros.trim_end_matches("RUN\n")).is_ok(),
            "{zeros}"
        );
        assert_eq!(lines[lines.len() - 1], "RUN");
        assert!(lines[lines.len() - 2].ends_with(" CALL EXEC(50432)"));
        let mut got = Vec::new();
        for l in &lines[..lines.len() - 2] {
            let inner = l
                .split_once("CALL POKE(")
                .and_then(|(_, r)| r.strip_suffix(')'))
                .unwrap();
            let mut it = inner.split(',');
            let at: usize = it.next().unwrap().parse().unwrap();
            assert_eq!(at, 0xC500 + got.len());
            got.extend(it.map(|v| v.parse::<u8>().unwrap()));
        }
        assert_eq!(got, bytes);
        // Programme tokenisable par le générateur ExelBASIC.
        let program: String = lines[..lines.len() - 1]
            .iter()
            .map(|l| format!("{l}\n"))
            .collect();
        assert!(tokenize_typed(Dialect::ExelBasic, &program).is_ok());
    }

    /// Lignes de test de DCExel : 80 caractères au plus, place en VRAM,
    /// marque visible et acceptée.
    #[test]
    fn dcexel_tests_fit_and_mark() {
        use crate::exl100_basic::{cases, prepare};
        use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
        for c in cases().unwrap().into_iter().filter(|c| !c.end_basic) {
            let opts = ExportOptions::parse(c.options.iter().copied()).unwrap();
            let files =
                run_export_with(&c.project, "exl100-basic", &ExportScope::Project, &opts).unwrap();
            let pre = prepare(&c, &files).unwrap();
            let mark = marker(&pre).unwrap();
            let tests = dcexel_tests(&pre, mark).unwrap();
            assert_eq!(
                tests.lines().count(),
                pre.codes.len() + usize::from(!pre.codes.is_empty())
            );
            let (t, names) =
                tokenize_typed(Dialect::ExelBasic, &format!("{}{tests}", pre.text)).unwrap();
            assert!(
                0x0F00 + t.len() + 12 * names.0.len() + 1 + 16 <= usize::from(pre.g.layout.page),
                "{}",
                c.tag
            );
        }
    }
}
