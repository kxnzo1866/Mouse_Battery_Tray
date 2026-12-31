// Translations: every text shown by the app comes from this table.

use crate::win::Time;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

// (key, English, French). In French, \u{a0} is a non-breaking space before ":" "?" and "%".
#[rustfmt::skip]
const TABLE: &[(&str, &str, &str)] = &[
    ("App.Name", "Mouse Battery Tray", "Mouse Battery Tray"),
    ("Lang.en", "English", "English"),
    ("Lang.fr", "Français", "Français"),
    ("NoMouse", "No mouse detected", "Aucune souris détectée"),
    ("State.Charged", "Charged (plugged in)", "Chargée (branchée)"),
    ("State.Charging", "Charging", "En charge"),
    ("State.Settling", "Settling after charge", "Stabilisation après charge"),
    ("State.OnBattery", "On battery", "Sur batterie"),
    ("State.Asleep", "Asleep or off", "En veille ou éteinte"),
    ("State.Error", "Read error", "Erreur de lecture"),
    ("State.NotDetected", "Not detected", "Non détectée"),
    ("State.NoMouse", "No mouse found", "Aucune souris trouvée"),
    ("Big.Charged", "Charged", "Chargée"),
    ("Big.Charging", "Charging", "En charge"),
    ("Big.Settling", "Settling…", "Stabilisation…"),
    ("MinLeft", "~{0} min left", "encore ~{0}\u{a0}min"),
    ("LastKnown", "last known value", "dernière valeur connue"),
    ("Row.Status", "Status", "État"),
    ("Row.Voltage", "Voltage", "Tension"),
    ("Row.Connection", "Connection", "Connexion"),
    ("Row.ReportedLevel", "Reported level", "Niveau annoncé"),
    ("Row.Level", "Level", "Niveau"),
    ("Row.LastReading", "Last reading", "Dernière lecture"),
    ("Conn.USB cable", "USB cable", "Câble USB"),
    ("Conn.2.4 GHz wireless receiver", "2.4 GHz wireless receiver", "Récepteur sans fil 2,4\u{a0}GHz"),
    ("Conn.Bluetooth", "Bluetooth", "Bluetooth"),
    ("Gear.Tip", "Settings", "Paramètres"),
    ("Tip.Charged", "{0}: charged ({1})", "{0}\u{a0}: chargée ({1})"),
    ("Tip.Charging", "{0}: charging", "{0}\u{a0}: en charge"),
    ("Tip.ChargingPct", "{0}: charging ({1})", "{0}\u{a0}: en charge ({1})"),
    ("Tip.Settling", "{0}: settling after charge", "{0}\u{a0}: stabilisation après charge"),
    ("Tip.Level", "{0}: {1}", "{0}\u{a0}: {1}"),
    ("Tip.AsleepLast", "{0}: asleep ({1})", "{0}\u{a0}: en veille ({1})"),
    ("Tip.NotDetectedLast", "{0}: not detected ({1})", "{0}\u{a0}: non détectée ({1})"),
    ("Tip.ErrorLast", "{0}: read error ({1})", "{0} : erreur de lecture ({1})"),
    ("Tip.Error", "{0}: read error", "{0} : erreur de lecture"),
    ("Tip.Asleep", "{0}: asleep or off", "{0}\u{a0}: en veille ou éteinte"),
    ("Tip.NotDetected", "{0}: not detected", "{0}\u{a0}: non détectée"),
    ("Alert.Title", "Mouse battery low", "Batterie de la souris faible"),
    ("Alert.Text", "{0}: {1} left. Time to plug it in.", "{0}\u{a0}: {1} restants. Pense à la brancher."),
    ("Menu.ShowDetails", "Show details", "Afficher les détails"),
    ("Menu.Refresh", "Refresh", "Actualiser"),
    ("Menu.Mouse", "Mouse to display", "Souris à afficher"),
    ("Menu.Automatic", "Automatic", "Automatique"),
    ("Menu.MouseAbsent", "{0} (not detected)", "{0} (non détectée)"),
    ("Menu.Settings", "Settings…", "Paramètres…"),
    ("Menu.Startup", "Start with Windows", "Démarrer avec Windows"),
    ("Menu.Alert", "Low battery alert ({0})", "Alerte batterie faible ({0})"),
    ("Menu.IconPercent", "Percentage on the icon", "Pourcentage sur l'icône"),
    ("Menu.Exit", "Exit", "Quitter"),
    ("Set.Title", "Settings - Mouse Battery Tray", "Paramètres - Mouse Battery Tray"),
    ("Set.General", "General", "Général"),
    ("Set.Language", "Language", "Langue"),
    ("Set.Theme", "Theme", "Thème"),
    ("Theme.system", "System", "Système"),
    ("Theme.light", "Light", "Clair"),
    ("Theme.dark", "Dark", "Sombre"),
    ("Set.TabGeneral", "General", "Général"),
    ("Set.TabStyles", "Styles", "Styles"),
    ("Set.TabAbout", "About", "À propos"),
    ("Set.Style", "Visual style", "Style visuel"),
    ("Style.classic", "Classic", "Classique"),
    ("Style.classic.Desc", "The original look: plain and sober.", "L'apparence d'origine, simple et sobre."),
    ("Style.fluent", "Fluent Design", "Fluent Design"),
    ("Style.fluent.Desc", "Windows 11: rounded corners, Segoe UI Variable, Mica and Acrylic.", "Windows 11 : coins arrondis, Segoe UI Variable, Mica et Acrylic."),
    ("Style.glass", "Liquid Glass", "Liquid Glass"),
    ("Style.glass.Desc", "Very clear glass with reflections and bright edges.", "Verre très transparent, reflets et bords lumineux."),
    ("Style.material", "Material You", "Material You"),
    ("Style.material.Desc", "Colours taken from your accent colour, round buttons, soft shadows.", "Couleurs tirées de ta couleur d'accent, boutons ronds, ombres douces."),
    ("Style.metro", "Metro", "Metro"),
    ("Style.metro.Desc", "Windows 8: all flat, coloured tile, large thin type.", "Windows 8 : tout plat, tuile de couleur, typo fine et grande."),
    ("Style.aero", "Aero", "Aero"),
    ("Style.aero.Desc", "Windows 7: bluish glass with a reflection.", "Windows 7 : verre bleuté avec reflet."),
    ("Set.Effects", "Transparency effects (Mica, Acrylic)", "Effets de transparence (Mica, Acrylic)"),
    ("Set.EffectsHint", "Used by Fluent Design, Liquid Glass and Aero. Mica needs Windows 11. When the effects are off here or in Windows, an opaque background is used.", "Utilisés par Fluent Design, Liquid Glass et Aero. Mica nécessite Windows 11. Si les effets sont désactivés ici ou dans Windows, un fond opaque est utilisé."),
    ("Set.Startup", "Start with Windows", "Démarrer avec Windows"),
    ("Set.Battery", "Battery", "Batterie"),
    ("Set.Alert", "Low battery alert", "Alerte batterie faible"),
    ("Set.AlertLevel", "Alert below", "Alerter sous"),
    ("Set.ReadingTitle", "Mouse reading", "Lecture de la souris"),
    ("Set.IconPercent", "Show the percentage on the tray icon", "Afficher le pourcentage sur l'icône"),
    ("Set.ColorGreen", "Green icon from", "Icône verte à partir de"),
    ("Set.ColorYellow", "Yellow icon from", "Icône jaune à partir de"),
    ("Set.ColorHint", "Below the yellow level, the icon turns red.", "Sous le niveau jaune, l'icône passe au rouge."),
    ("Set.Mouse", "Mouse to display", "Souris à afficher"),
    ("Set.MouseHint", "Available when several mice are detected.", "Disponible quand plusieurs souris sont détectées."),
    ("Set.Interval", "Read the mouse every", "Lire la souris toutes les"),
    ("Interval.Sec", "{0} s", "{0}\u{a0}s"),
    ("Interval.Min", "{0} min", "{0}\u{a0}min"),
    ("Set.Reading", "Reading…", "Lecture en cours…"),
    ("Set.LastReading", "Last reading: {0}", "Dernière lecture\u{a0}: {0}"),
    ("Set.NoReading", "No reading yet", "Aucune lecture pour l'instant"),
    ("Set.LastNext", "Last reading: {0}  ·  next around {1}", "Dernière lecture\u{a0}: {0}  ·  prochaine vers {1}"),
    ("Set.Adaptive", "Read less often while the level does not change", "Lire moins souvent quand le niveau ne bouge pas"),
    ("Set.Diagnostic", "Diagnostic", "Diagnostic"),
    ("Set.Log", "Write a diagnostic log", "Enregistrer un journal de diagnostic"),
    ("Set.LogFolder", "Open the folder", "Ouvrir le dossier"),
    ("Set.LogHint", "Useful to report a problem. The log keeps at most {0} files of {1} MB, the oldest are deleted automatically.", "Utile pour signaler un problème. Le journal garde au plus {0} fichiers de {1}\u{a0}Mo, les plus anciens sont supprimés automatiquement."),
    ("Set.Updates", "Updates", "Mises à jour"),
    ("Upd.Current", "Current version: {0}", "Version actuelle\u{a0}: {0}"),
    ("Upd.Check", "Check for updates", "Rechercher des mises à jour"),
    ("Upd.Checking", "Checking…", "Recherche en cours…"),
    ("Upd.UpToDate", "The app is up to date.", "L'appli est à jour."),
    ("Upd.Available", "Version {0} is available.", "La version {0} est disponible."),
    ("Upd.Install", "Install", "Installer"),
    ("Upd.Notes", "What's new", "Voir les nouveautés"),
    ("Upd.Downloading", "Downloading… {0}", "Téléchargement… {0}"),
    ("Upd.Confirm", "Version {0} will be downloaded from GitHub, then the app will close and the installer will open.\n\nContinue?", "La version {0} va être téléchargée depuis GitHub, puis l'appli va se fermer et l'installateur va s'ouvrir.\n\nContinuer\u{a0}?"),
    ("Upd.Error", "Failed: {0}", "Échec\u{a0}: {0}"),
    ("Upd.NoRelease", "no version has been published on GitHub yet.", "aucune version n'est encore publiée sur GitHub."),
    ("Upd.BadAnswer", "unexpected answer from GitHub.", "réponse inattendue de GitHub."),
    ("Upd.NoInstaller", "this version has no installer attached.", "cette version n'a pas d'installateur joint."),
    ("Upd.BadAddress", "unexpected download address.", "adresse de téléchargement inattendue."),
    ("Upd.TooLarge", "the file is unexpectedly large.", "le fichier est anormalement gros."),
    ("Upd.NoChecksum", "GitHub gives no SHA-256 fingerprint for this file, so it cannot be verified.", "GitHub ne fournit pas d'empreinte SHA-256 pour ce fichier, impossible de le vérifier."),
    ("Upd.BadChecksum", "the downloaded file is damaged (checksum mismatch).", "le fichier téléchargé est abîmé (empreinte incorrecte)."),
    ("Set.About", "About", "À propos"),
    ("About.Version", "Version {0}", "Version {0}"),
    ("About.GitHub", "Project page on GitHub", "Page du projet sur GitHub"),
    ("About.License", "MIT License, © 2026 kxnzo1866.", "Licence MIT, © 2026 kxnzo1866."),
    ("About.ViewLicense", "View the license", "Voir la licence"),
    ("About.ChargeTitle", "Why ~95% as soon as the mouse is plugged in?", "Pourquoi ~95\u{a0}% dès qu'on branche la souris\u{a0}?"),
    ("About.ChargeText", "Some mice (Pulsar, and Logitech mice that only report a voltage) estimate their battery from the voltage. When plugged in, the voltage rises and the reported level is overestimated. Once unplugged, it settles back within a few minutes, so the app hides the percentage while charging and for 5 min afterwards. This comes from the mouse, not from this app.", "Certaines souris (Pulsar, et les Logitech qui n'indiquent qu'une tension) estiment leur batterie à partir de la tension. Branchée, cette tension monte et le niveau annoncé est surestimé. Une fois débranchée, la valeur redescend en quelques minutes\u{a0}: l'appli masque donc le pourcentage pendant la charge et les 5\u{a0}min qui suivent. Cela vient de la souris, pas de cette application."),
    ("About.Unofficial", "Unofficial project, not affiliated with Pulsar or Logitech.", "Projet non officiel, non affilié à Pulsar ni à Logitech."),
    ("Set.Close", "Close", "Fermer"),
    ("Err.Startup", "Could not change the \"Start with Windows\" setting.\n\n{0}", "Impossible de modifier le démarrage avec Windows.\n\n{0}"),
    ("Err.OpenLink", "Could not open the link.\n\n{0}", "Impossible d'ouvrir le lien.\n\n{0}"),
    ("Err.OpenFolder", "Could not open the folder:\n{0}\n\n{1}", "Impossible d'ouvrir le dossier :\n{0}\n\n{1}"),
];

static FRENCH: AtomicBool = AtomicBool::new(false);

pub fn is_french() -> bool {
    FRENCH.load(Ordering::Relaxed)
}

pub fn code() -> &'static str {
    if is_french() { "fr" } else { "en" }
}

// "fr" or "en"; anything else = display language of Windows, English by default.
pub fn set(code: &str) {
    let french = match code {
        "fr" => true,
        "en" => false,
        _ => unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x0C },
    };
    FRENCH.store(french, Ordering::Relaxed);
}

fn find(key: &str) -> Option<&'static str> {
    let row = TABLE.iter().find(|r| r.0 == key)?;
    Some(if is_french() { row.2 } else { row.1 })
}

pub fn t(key: &str) -> String {
    debug_assert!(find(key).is_some(), "missing text: {key}");
    find(key).unwrap_or(key).into()
}

// Text with {0}, {1}... replaced (once: a mouse name containing "{1}" stays as it is).
pub fn f(key: &str, args: &[&str]) -> String {
    let text = t(key);
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let n = rest[i + 1..].chars().next().and_then(|c| c.to_digit(10)).map(|n| n as usize);
        out.push_str(n.and_then(|n| args.get(n)).unwrap_or(&""));
        rest = rest[i..].split_once('}').map_or("", |(_, r)| r);
    }
    out + rest
}

pub fn pct(value: impl std::fmt::Display) -> String {
    if is_french() { format!("{value}\u{a0}%") } else { format!("{value}%") }
}

pub fn volts(mv: i32) -> String {
    let v = format!("{:.2} V", mv as f64 / 1000.0);
    if is_french() { v.replace('.', ",") } else { v }
}

// Time of a reading, with the day when it is not today.
pub fn when(time: Time) -> String {
    time.when(if is_french() { "fr-FR" } else { "en-US" })
}

// Connection types are stored in English by the device code; translate them for display.
pub fn connection(raw: &str) -> String {
    if raw.is_empty() {
        return "—".into();
    }
    find(&format!("Conn.{raw}")).unwrap_or(raw).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table() {
        let holes = |s: &str| (0..3).filter(|i| s.contains(&format!("{{{i}}}"))).count();
        for (i, r) in TABLE.iter().enumerate() {
            assert!(!r.1.is_empty() && !r.2.is_empty(), "{}", r.0);
            assert_eq!(holes(r.1), holes(r.2), "{}", r.0);
            assert!(!TABLE[..i].iter().any(|o| o.0 == r.0), "twice: {}", r.0);
        }
        // Every key used in the source exists.
        for src in [include_str!("tray.rs"), include_str!("details.rs"), include_str!("settings_window.rs"), include_str!("updater.rs")] {
            for part in src.split('"').skip(1).step_by(1) {
                let known = ["Set.", "Upd.", "About.", "Menu.", "Tip.", "State.", "Row.", "Err.", "Alert.", "Big."];
                if known.iter().any(|k| part.starts_with(k)) && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '.') {
                    assert!(TABLE.iter().any(|r| r.0 == part), "missing text: {part}");
                }
            }
        }
    }
}