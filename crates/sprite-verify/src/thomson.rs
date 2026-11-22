//! Vérification Thomson : `thomson-linear` + routine 6809 dans l'émulateur
//! **dcmoto** (Windows, sous wine), sur MO5, TO7/70 et TO8 (attributs 8×1,
//! bitmap 4, bitmap 16).
//!
//! dcmoto n'a pas d'option en ligne de commande : il est piloté par ses
//! menus, **à la souris seulement**, dans un serveur X imbriqué **Xephyr**
//! dédié. Aucun événement n'atteint le bureau de l'utilisateur, et aucune
//! autre fenêtre ne peut recouvrir dcmoto ou lui prendre le focus. Le
//! préfixe wine est jetable (`target/verify-cache/thomson/wineprefix`,
//! recréé si absent, `~/.wine` n'est jamais utilisé) ; dcmoto est copié
//! avec son `dcmoto.ini` d'origine à chaque exécution.
//!
//! Déroulement par cas : cartouche d'exemple ([`thomson_example_rom`],
//! vasm `vasm6809_oldstyle`) seule dans le dossier de dcmoto ; lancement ;
//! Options → Paramètres → machine ; Supports amovibles → Charger → premier
//! fichier → Ouvrir ; Fichier → Démarrage à froid (deux fois : coupure puis
//! remise sous tension, la cartouche démarre seule) ; capture de l'écran
//! Xephyr (`import`) ; `wineserver -k`. Dans la fenêtre (zoom 100 %), le
//! pixel (x, y) de l'écran 320×200 est en (18 + 2x, 37 + 2y) de la zone
//! client ; en bitmap 16, un pixel couvre 4 pixels de large.
//!
//! Le TO7 d'origine n'est pas vérifié : sa cartouche ne démarre qu'après la
//! touche 1 du menu, et le clavier simulé n'atteint pas wine dans Xephyr.

use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{ThomsonExample, ThomsonTarget, thomson_example_rom};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::thomson::{AttrLayout, Format};
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::thomson::{EF9369, PALETTE16};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

/// Pilote souris de dcmoto (Python, ctypes, XTest), sur `$DISPLAY`.
const DRIVER_PY: &str = r#""""Pilotage de dcmoto (wine) à la souris seule, sur l'affichage $DISPLAY
(serveur Xephyr isolé : aucun événement n'atteint le bureau de l'utilisateur).

Usage : dcm_mouse.py wait | machine <mo5|to770|to8> | cart | coldboot | menu-close
"""
import ctypes, re, subprocess, sys, time

EXE = 'dcmoto-64_20260114.exe'
MAIN = 'Emulateur de tous les ordinateurs'
MACHINES = {'mo5': (22, 63), 'to7': (232, 47), 'to770': (232, 97), 'to8': (337, 63)}

x = ctypes.CDLL('libX11.so.6')
t = ctypes.CDLL('libXtst.so.6')
x.XOpenDisplay.restype = ctypes.c_void_p
t.XTestFakeButtonEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
t.XTestFakeMotionEvent.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_ulong]
x.XRaiseWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
x.XFlush.argtypes = [ctypes.c_void_p]
x.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
d = x.XOpenDisplay(None)
if not d:
    sys.exit('affichage inaccessible')


def wins():
    out = subprocess.run(['xwininfo', '-root', '-tree'], capture_output=True, text=True).stdout
    res = []
    for line in out.splitlines():
        if '("%s"' % EXE not in line:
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


def click(title, dx, dy, double=False):
    wid, _, wx, wy, _, _ = find(title)
    x.XRaiseWindow(d, wid)
    x.XSync(d, 0)
    time.sleep(0.2)
    t.XTestFakeMotionEvent(d, -1, wx + dx, wy + dy, 0)
    x.XFlush(d)
    time.sleep(0.25)
    for _ in range(2 if double else 1):
        t.XTestFakeButtonEvent(d, 1, 1, 0)
        x.XFlush(d)
        time.sleep(0.06)
        t.XTestFakeButtonEvent(d, 1, 0, 0)
        x.XFlush(d)
        time.sleep(0.06)
    time.sleep(0.4)


def exists(title):
    return any(title in wd[1] and wd[4] > 50 for wd in wins())


def machine(name):
    click(MAIN, 183, 11)                   # Options -> Paramètres
    rx, ry = MACHINES[name]
    click('Paramètres', rx, ry)
    click('Paramètres', 551, 526)          # OK
    time.sleep(1.0)
    if exists('Confirmation'):
        click('Confirmation', 96, 60)      # redémarrage nécessaire : OK
    time.sleep(2.0)


def cart():
    click(MAIN, 100, 11)                   # Supports amovibles
    click('Supports amovibles', 391, 47)   # Charger (cartouche)
    find('Ouvrir')
    time.sleep(0.5)
    click('Ouvrir', 146, 44)               # premier fichier de la liste
    click('Ouvrir', 506, 304)              # bouton Ouvrir
    time.sleep(1.0)
    if exists('Anomalie'):
        sys.exit('dcmoto : cartouche refusée')
    if exists('Supports amovibles'):
        click('Supports amovibles', 390, 450)  # OK
    time.sleep(1.0)


def coldboot():
    # Fichier -> Démarrage à froid : coupe puis rétablit l'alimentation.
    for _ in range(2):
        click(MAIN, 20, 11)
        click(MAIN, 59, 159)
        time.sleep(1.0)


cmd = sys.argv[1]
if cmd == 'wait':
    find(MAIN, 30.0)
elif cmd == 'machine':
    machine(sys.argv[2])
elif cmd == 'cart':
    cart()
elif cmd == 'coldboot':
    coldboot()
elif cmd == 'menu-close':
    click(MAIN, 20, 11)
"#;

/// Positions (ligne, colonne en unités) : coin, milieu, coin inférieur
/// droit (dernière colonne possible pour `units` unités de large).
fn positions(units: usize) -> [(u8, u8); 3] {
    [(0, 0), (57, 13), (188, (40 - units) as u8)]
}

/// Cas vérifiés : machine du profil, mode, machine dcmoto.
const CASES: [(&str, &str, &str); 5] = [
    ("thomson-mo5", "sw-attr8x1", "mo5"),
    ("thomson-to7", "sw-attr8x1-to770", "to770"),
    ("thomson-to8", "sw-attr8x1", "to8"),
    ("thomson-to8", "sw-bitmap4", "to8"),
    ("thomson-to8", "sw-bitmap16", "to8"),
];

/// dcmoto : variable `DCMOTO`, sinon `~/Logiciels/Thomson/dcmoto-64/`.
fn find_dcmoto() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("DCMOTO") {
        return Some(PathBuf::from(p));
    }
    let dir = Path::new(&std::env::var("HOME").ok()?).join("Logiciels/Thomson/dcmoto-64");
    std::fs::read_dir(&dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "exe"))
        .max()
}

/// vasm 6809 (syntaxe « oldstyle »).
fn find_vasm6809() -> Option<String> {
    if let Ok(p) = std::env::var("VASM6809") {
        return Some(p);
    }
    if crate::has("vasm6809_oldstyle") {
        return Some("vasm6809_oldstyle".into());
    }
    let p = Path::new(&std::env::var("HOME").ok()?).join("Logiciels/vbcc/bin/vasm6809_oldstyle");
    p.exists().then(|| p.display().to_string())
}

/// Format et cible d'un cas.
fn setup(machine: &str, mode: &str) -> (Format, ThomsonTarget, Option<u8>) {
    match (machine, mode) {
        ("thomson-mo5", _) => (Format::Attr(AttrLayout::Mo5), ThomsonTarget::Mo5, None),
        ("thomson-to7", _) => (Format::Attr(AttrLayout::To770), ThomsonTarget::To, None),
        (_, "sw-bitmap4") => (Format::Bitmap4, ThomsonTarget::To, Some(0x21)),
        (_, "sw-bitmap16") => (Format::Bitmap16, ThomsonTarget::To, Some(0x7B)),
        _ => (
            Format::Attr(AttrLayout::To770),
            ThomsonTarget::To,
            Some(0x00),
        ),
    }
}

/// Projet de test : sprite 24×12 (16×12 en bitmap 16), au plus deux
/// couleurs par groupe 8×1, pixels transparents ; palette TO8 modifiée.
fn test_project(machine: &str, mode_id: &str) -> Result<Project, String> {
    let (_, mode) = find_mode(machine, mode_id).ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    let n = pal.entries.len() as u32;
    if machine == "thomson-to8" {
        for (i, e) in pal.entries.iter_mut().enumerate() {
            let i = i as u32;
            *e = HwColor(((i * 5 + 2) % 16) | ((15 - i) % 16) << 4 | ((i * 3) % 16) << 8);
        }
    }
    let size = if mode_id == "sw-bitmap16" {
        Size::new(16, 12)
    } else {
        Size::new(24, 12)
    };
    let mut p =
        Project::new("verif-thomson", machine, mode_id, pal, size, 0).map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        let group = (pt.x / 8 + pt.y * 3) as u32;
        let (a, b) = (group % n, (group * 7 + 3) % n);
        let v = if (pt.x + pt.y) % 3 == 0 { a } else { b };
        let v = if mode_id == "sw-attr8x1" || mode_id.starts_with("sw-attr") {
            v
        } else {
            ((pt.x + pt.y * 5) as u32) % n
        };
        f.paint(pt, Ink::Color(v), Transparency::Mask);
        if (pt.x * 3 + pt.y) % 7 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Octets de fond (forme, couleur) d'un cas.
fn fill(format: Format) -> (u8, u8) {
    match format {
        Format::Attr(l) => (0x55, l.byte(3, 12)),
        Format::Bitmap4 => (0x0F, 0x33),
        Format::Bitmap16 => (0x12, 0x9A),
    }
}

/// Applique les données d'une frame aux banques modélisées.
fn draw(
    form: &mut [u8],
    colour: &mut [u8],
    data: &[u8],
    format: Format,
    units: usize,
    height: usize,
    at: (u8, u8),
) {
    let stride = format.stride();
    for row in 0..height {
        for u in 0..units {
            let d = &data[(row * units + u) * stride..][..stride];
            let a = (at.0 as usize + row) * 40 + at.1 as usize + u;
            match format {
                Format::Attr(_) => {
                    form[a] = (form[a] & d[0]) | d[1];
                    if d[0] != 0xFF {
                        colour[a] = (colour[a] & d[3]) | d[2];
                    }
                }
                Format::Bitmap4 => {
                    form[a] = (form[a] & d[0]) | d[1];
                    colour[a] = (colour[a] & d[0]) | d[2];
                }
                Format::Bitmap16 => {
                    form[a] = (form[a] & d[0]) | d[1];
                    colour[a] = (colour[a] & d[2]) | d[3];
                }
            }
        }
    }
}

/// Index de couleur du pixel (x, y) (x < 320, ou < 160 en bitmap 16).
fn pixel(form: &[u8], colour: &[u8], format: Format, x: usize, y: usize) -> u32 {
    match format {
        Format::Attr(l) => {
            let a = y * 40 + x / 8;
            let (forme, fond) = l.decode(colour[a]);
            if form[a] & (0x80 >> (x % 8)) != 0 {
                forme
            } else {
                fond
            }
        }
        Format::Bitmap4 => {
            let a = y * 40 + x / 8;
            let bit = 0x80 >> (x % 8);
            u32::from(form[a] & bit != 0) << 1 | u32::from(colour[a] & bit != 0)
        }
        Format::Bitmap16 => {
            let a = y * 40 + x / 4;
            let b = if x % 4 < 2 { form[a] } else { colour[a] };
            u32::from(if x.is_multiple_of(2) { b >> 4 } else { b & 15 })
        }
    }
}

/// Serveur Xephyr dédié (arrêté à la destruction).
struct Xephyr {
    child: Child,
    display: String,
}

impl Xephyr {
    fn start() -> Result<Self, String> {
        let n = (70..100)
            .find(|n| {
                !Path::new(&format!("/tmp/.X11-unix/X{n}")).exists()
                    && !Path::new(&format!("/tmp/.X{n}-lock")).exists()
            })
            .ok_or("aucun numéro d'affichage libre pour Xephyr")?;
        let display = format!(":{n}");
        let child = Command::new("Xephyr")
            .args([
                display.as_str(),
                "-screen",
                "1024x768",
                "-ac",
                "-nolisten",
                "tcp",
                "-br",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        for _ in 0..50 {
            if Path::new(&format!("/tmp/.X11-unix/X{n}")).exists() {
                sleep(Duration::from_millis(500));
                return Ok(Self { child, display });
            }
            sleep(Duration::from_millis(100));
        }
        Err("Xephyr ne démarre pas".into())
    }
}

impl Drop for Xephyr {
    fn drop(&mut self) {
        // Arrêt du serveur imbriqué ; erreur ignorée s'il est déjà terminé.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Env<'a> {
    x: &'a Xephyr,
    prefix: PathBuf,
    emu: PathBuf,
    exe: String,
    driver: PathBuf,
}

impl Env<'_> {
    fn wine(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        c.env("DISPLAY", &self.x.display)
            .env("WINEPREFIX", &self.prefix)
            .env("WINEDEBUG", "-all")
            .env("WINEDLLOVERRIDES", "mscoree,mshtml=")
            .current_dir(&self.emu)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c
    }

    fn drive(&self, args: &[&str]) -> Result<(), String> {
        let out = Command::new("python3")
            .arg("-I")
            .arg(&self.driver)
            .args(args)
            .env("DISPLAY", &self.x.display)
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "pilote dcmoto ({}) : {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    }

    fn kill(&self) {
        // Fin de tous les processus du préfixe jetable.
        let _ = self.wine("wineserver").arg("-k").status();
    }
}

fn run_case(
    env: &Env<'_>,
    dir: &Path,
    vasm: &str,
    machine: &str,
    mode_id: &str,
    dcm_machine: &str,
) -> Result<(bool, Vec<String>), String> {
    let (format, target, to8) = setup(machine, mode_id);
    let (_, mode) = find_mode(machine, mode_id).ok_or("profil absent")?;
    let project = test_project(machine, mode_id)?;
    let files =
        run_export(&project, "thomson-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = files
        .iter()
        .find(|f| f.name.ends_with(".thm"))
        .ok_or("pas de .thm")?
        .bytes
        .clone();
    let tag = format!("{dcm_machine}-{}", mode_id.trim_start_matches("sw-"));
    std::fs::write(dir.join(format!("{tag}.thm")), &data).map_err(|e| e.to_string())?;
    let mut pal_len = 0;
    if let Some(p) = files.iter().find(|f| f.name.ends_with(".pal")) {
        std::fs::write(dir.join(format!("{tag}.pal")), &p.bytes).map_err(|e| e.to_string())?;
        pal_len = p.bytes.len();
    }
    let size = project.sheets[0].sprites[0].size;
    let units = (size.width / format.pixels_per_unit()) as usize;
    let (ff, fc) = fill(format);
    let positions = positions(units);
    let pal_name = format!("{tag}.pal");
    let src = thomson_example_rom(&ThomsonExample {
        target,
        format,
        data: &format!("{tag}.thm"),
        units: units as u8,
        height: size.height as u8,
        to8: to8.map(|m| (m, pal_name.as_str(), pal_len)),
        fill: (ff, fc),
        positions: &positions,
        rom: "verif.rom",
    });
    let asm = format!("verif-{tag}.s");
    std::fs::write(dir.join(&asm), src).map_err(|e| e.to_string())?;
    let rom_name = format!("v-{tag}.rom");
    let out = Command::new(vasm)
        .args(["-quiet", "-Fbin", "-o", &rom_name, &asm])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }

    // Modèle de l'écran.
    let mut form = vec![ff; 8000];
    let mut colour = vec![fc; 8000];
    for &at in &positions {
        draw(
            &mut form,
            &mut colour,
            &data,
            format,
            units,
            size.height as usize,
            at,
        );
    }
    let width = if format == Format::Bitmap16 { 160 } else { 320 };
    let codes = &project.palettes[0].entries;
    let rgb = |idx: u32| -> Rgba8 {
        match machine {
            "thomson-to8" => codes
                .get(idx as usize)
                .and_then(|c| EF9369.get(c.0 as usize))
                .map_or(Rgba8::BLACK, |p| p.rgb),
            _ => PALETTE16.get(idx as usize).map_or(Rgba8::BLACK, |p| p.rgb),
        }
    };

    // dcmoto : la cartouche doit être le seul fichier .rom du dossier.
    for e in std::fs::read_dir(&env.emu)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
    {
        if e.path().extension().is_some_and(|x| x == "rom") {
            std::fs::remove_file(e.path()).map_err(|e| e.to_string())?;
        }
    }
    std::fs::copy(dir.join(&rom_name), env.emu.join(&rom_name)).map_err(|e| e.to_string())?;
    let mut emu = env
        .wine("wine")
        .arg(&env.exe)
        .spawn()
        .map_err(|e| e.to_string())?;
    let driven = env
        .drive(&["wait"])
        .and_then(|()| {
            sleep(Duration::from_secs(2));
            env.drive(&["machine", dcm_machine])
        })
        .and_then(|()| env.drive(&["cart"]))
        .and_then(|()| env.drive(&["coldboot"]));
    sleep(Duration::from_secs(3));
    let cap = dir.join(format!("capture-{tag}.png"));
    let captured = Command::new("import")
        .args(["-display", env.x.display.as_str(), "-window", "root"])
        .arg(&cap)
        .status()
        .map_err(|e| e.to_string());
    let geometry = Command::new("xwininfo")
        .args(["-display", env.x.display.as_str(), "-root", "-tree"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    env.kill();
    let _ = emu.kill();
    let _ = emu.wait();
    driven?;
    captured?;
    // Origine de la zone client de la fenêtre principale.
    let (wx, wy) = geometry
        .lines()
        .find(|l| l.contains("Emulateur de tous les ordinateurs"))
        .and_then(|l| l.split_whitespace().last())
        .and_then(|g| {
            let mut it = g.trim_start_matches('+').split('+');
            Some((
                it.next()?.parse::<u32>().ok()?,
                it.next()?.parse::<u32>().ok()?,
            ))
        })
        .ok_or("fenêtre de dcmoto introuvable dans la capture")?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let px_w = if format == Format::Bitmap16 { 4 } else { 2 };
    let (mut mismatches, mut first) = (0, None);
    for y in 0..200usize {
        for x in 0..width {
            let want = rgb(pixel(&form, &colour, format, x, y));
            let got = img
                .get(wx + 18 + px_w * x as u32 + px_w / 2, wy + 37 + 2 * y as u32)
                .unwrap_or(Rgba8::BLACK);
            if want.r.abs_diff(got.r) > 6
                || want.g.abs_diff(got.g) > 6
                || want.b.abs_diff(got.b) > 6
            {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut details = vec![
        format!(
            "{} ({}) : sprite {}×{} masqué, positions (ligne, unité) {positions:?}",
            machine, mode.name, size.width, size.height
        ),
        format!("  écran dcmoto ↔ attendu ({width}×200) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification Thomson.
pub fn run() -> Result<Outcome, String> {
    for tool in [
        "Xephyr",
        "wine",
        "wineserver",
        "wineboot",
        "python3",
        "import",
        "xwininfo",
    ] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let exe_src = find_dcmoto().ok_or("dcmoto introuvable (variable DCMOTO)")?;
    let vasm = find_vasm6809().ok_or("vasm6809_oldstyle introuvable (variable VASM6809)")?;
    let dir = work_dir("thomson")?;
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/verify-cache/thomson");
    let emu = cache.join("dcmoto");
    std::fs::create_dir_all(&emu).map_err(|e| e.to_string())?;
    let exe = exe_src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("nom de dcmoto")?
        .to_owned();
    std::fs::copy(&exe_src, emu.join(&exe)).map_err(|e| e.to_string())?;
    if let Some(ini) = exe_src
        .parent()
        .map(|p| p.join("dcmoto.ini"))
        .filter(|p| p.exists())
    {
        std::fs::copy(ini, emu.join("dcmoto.ini")).map_err(|e| e.to_string())?;
    }
    let driver = dir.join("dcm_mouse.py");
    std::fs::write(&driver, DRIVER_PY).map_err(|e| e.to_string())?;
    let x = Xephyr::start()?;
    let env = Env {
        x: &x,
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
    let mut ok = true;
    let mut details = vec![format!(
        "émulateur : {} sous wine, affichage Xephyr {} (isolé du bureau)",
        exe_src.display(),
        x.display
    )];
    for (machine, mode, dcm) in CASES {
        match run_case(&env, &dir, &vasm, machine, mode, dcm) {
            Ok((good, d)) => {
                ok &= good;
                details.extend(d);
            }
            Err(e) => {
                ok = false;
                details.push(format!("{machine}/{mode} : erreur : {e}"));
            }
        }
    }
    env.kill();
    details.push("TO7 (8 couleurs) non vérifié : démarrage par la touche 1 du menu, clavier simulé inopérant sous wine dans Xephyr".into());
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "thomson",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant() {
        for (m, mode, _) in CASES {
            let p = test_project(m, mode).unwrap();
            assert!(
                !sprite_hardware::validate::validate_project(&p).has_errors(),
                "{m}/{mode}"
            );
        }
    }

    #[test]
    fn model_decodes_fill() {
        let form = vec![0x80u8; 8000];
        let colour = vec![AttrLayout::Mo5.byte(9, 2); 8000];
        let f = Format::Attr(AttrLayout::Mo5);
        assert_eq!(pixel(&form, &colour, f, 0, 0), 9);
        assert_eq!(pixel(&form, &colour, f, 1, 0), 2);
    }
}
