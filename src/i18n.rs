//! Languages: English (default) and French, picked from the Windows UI language
//! unless the user chose one. Messages that are saved (log, errors) are kept as a
//! code + arguments so they can be shown in whichever language is active later.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, PartialEq)]
pub enum Lang {
    En,
    Fr,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Fr => "fr",
        }
    }
}

static FRENCH: AtomicBool = AtomicBool::new(false);

pub fn current() -> Lang {
    if FRENCH.load(Ordering::Relaxed) { Lang::Fr } else { Lang::En }
}

/// Applies the "language" setting: "auto", "en" or "fr".
pub fn set_from_setting(setting: &str) -> Lang {
    let lang = match setting {
        "fr" => Lang::Fr,
        "en" => Lang::En,
        _ => system(),
    };
    FRENCH.store(lang == Lang::Fr, Ordering::Relaxed);
    lang
}

/// Windows display language: French if its primary language is French, English otherwise.
fn system() -> Lang {
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    const LANG_FRENCH: u16 = 0x0c;
    if id & 0x3ff == LANG_FRENCH { Lang::Fr } else { Lang::En }
}

/// A message kept as a code and its arguments, plus its text in the language active when it was made.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Msg {
    pub code: String,
    pub args: Vec<String>,
    pub text: String,
}

impl Msg {
    pub fn new<S: ToString>(code: &str, args: impl IntoIterator<Item = S>) -> Self {
        let args: Vec<String> = args.into_iter().map(|a| a.to_string()).collect();
        let text = format(current(), code, &args);
        Msg { code: code.into(), args, text }
    }
    pub fn plain(code: &str) -> Self {
        Self::new::<String>(code, [])
    }
}

/// The text for `key` in the active language.
pub fn t(key: &str) -> String {
    format(current(), key, &[])
}

pub fn ta<S: ToString>(key: &str, args: impl IntoIterator<Item = S>) -> String {
    let args: Vec<String> = args.into_iter().map(|a| a.to_string()).collect();
    format(current(), key, &args)
}

fn format(lang: Lang, key: &str, args: &[String]) -> String {
    let mut s = template(lang, key).or_else(|| template(Lang::En, key)).unwrap_or(key).to_string();
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), a);
    }
    s
}

fn template(lang: Lang, key: &str) -> Option<&'static str> {
    let (en, fr) = match key {
        // race and log
        "rank.new" => ("{0} enters the race: #{1} ({2}%)", "{0} entre dans le classement : #{1} ({2}%)"),
        "rank.move" => ("{0}: {1}", "{0} : {1}"),
        "rank.left" => ("{0} leaves the race (was #{1})", "{0} quitte le classement (était #{1})"),
        "commit" => ("{0}: “{1}”", "{0} : « {1} »"),
        "update.lab" => ("Lab scores recalculated", "Scores du Lab recalculés"),
        "update.tracker" => ("Site tracker updated", "Tracker du site mis à jour"),
        "update.recovered" => ("Site data is readable again", "Les données du site sont de nouveau lisibles"),
        "update.bw" => ("BuildWatch data updated", "Données BuildWatch mises à jour"),
        "err.bw.noprojects" => ("builds.js no longer contains the “projects” list.", "builds.js ne contient plus la liste « projects »."),
        "err.bw.noscore" => ("No readable score in builds.js (“score” field missing).", "Aucun score lisible dans builds.js (champ « score » introuvable)."),
        "toast.bw.body" => ("Scores rewritten, ranking unchanged", "Scores réécrits, classement inchangé"),
        "repo.blocked" => ("{0}: repository blocked by GitHub for legal reasons (HTTP 451, usually a DMCA takedown)", "{0} : dépôt bloqué par GitHub pour raisons légales (HTTP 451, en général une demande DMCA)"),
        "repo.gone" => ("{0}: repository no longer found on GitHub (HTTP {1})", "{0} : dépôt introuvable sur GitHub (HTTP {1})"),
        "repo.back" => ("{0}: repository available again on GitHub", "{0} : dépôt de nouveau disponible sur GitHub"),
        "toast.update" => ("Watcher update available", "Mise à jour de Watcher disponible"),
        "toast.update.body" => ("Version {0} is out: open Watcher to install it.", "La version {0} est sortie : ouvre Watcher pour l'installer."),
        "upd.err.nohash" => ("This release has no published SHA-256: download it from GitHub instead.", "Cette release n'a pas d'empreinte SHA-256 publiée : télécharge-la depuis GitHub."),
        "upd.err.hash" => ("The download doesn't match the release's SHA-256: nothing was installed.", "Le fichier téléchargé ne correspond pas à l'empreinte SHA-256 de la release : rien n'a été installé."),
        "upd.err.download" => ("Download failed: {0}", "Échec du téléchargement : {0}"),
        "upd.err.write" => ("Can't write next to Watcher.exe ({0}): download it from GitHub instead.", "Impossible d'écrire à côté de Watcher.exe ({0}) : télécharge-la depuis GitHub."),
        "upd.err.replace" => ("Can't replace Watcher.exe ({0}): download it from GitHub instead.", "Impossible de remplacer Watcher.exe ({0}) : télécharge-la depuis GitHub."),
        "release" => ("{0}: new release “{1}”", "{0} : nouvelle release « {1} »"),
        "toast.release" => ("New release · {0}", "Nouvelle release · {0}"),
        "toast.release.open" => ("See the release", "Voir la release"),
        "mass" => ("Massive ranking change: notifications held for this update", "Changement massif du classement : notifications suspendues pour cette mise à jour"),
        // errors
        "err.notfound" => ("{0} can no longer be found on the site (HTTP {1}).", "{0} est introuvable sur le site (HTTP {1})."),
        "err.forbidden" => ("The site refuses access to {0} (HTTP {1}).", "Le site refuse l'accès à {0} (HTTP {1})."),
        "err.server" => ("The site is not responding properly (HTTP {0}).", "Le site répond mal (HTTP {0})."),
        "err.unreachable" => ("Cannot reach {0} ({1}).", "Impossible de joindre {0} ({1})."),
        "err.json" => ("{0} is no longer valid JSON ({1}).", "{0} n'est plus un JSON valide ({1})."),
        "err.nobuilds" => ("community.json no longer contains the “builds” list.", "community.json ne contient plus la liste « builds »."),
        "err.noscore" => ("No readable score in community.json (“lab.score” field missing).", "Aucun score lisible dans community.json (champ « lab.score » introuvable)."),
        "err.nousable" => ("No usable build in community.json (“status” or “testers” fields changed?).", "Aucun build exploitable dans community.json (champs « status » ou « testers » changés ?)."),
        "warn.tracker" => ("tracker.json is no longer recognised: push dates and tracker time unavailable.", "tracker.json n'est plus reconnu : dates de push et heure du tracker indisponibles."),
        "warn.tracker_http" => ("tracker.json is unavailable (HTTP {0}): push dates unavailable.", "tracker.json est indisponible (HTTP {0}) : dates de push indisponibles."),
        "gh.ratelimit" => ("GitHub limit reached: add a token in Settings", "Limite GitHub atteinte : ajoute un token dans les paramètres"),
        "gh.busy" => ("GitHub is limiting requests for now: Watcher will try again at the next check.", "GitHub limite les requêtes pour le moment : Watcher réessaiera à la prochaine vérification."),
        "gh.badtoken" => ("GitHub token rejected (401): check it in Settings", "Token GitHub refusé (401) : vérifie-le dans les paramètres"),
        "gh.other" => ("GitHub: {0}", "GitHub : {0}"),
        // notifications
        "toast.moved" => ("The race moved", "Le classement a bougé"),
        "toast.commit" => ("New commit", "Nouveau commit"),
        "toast.data" => ("Data updated", "Données mises à jour"),
        "toast.data.body" => ("Lab scores recalculated, ranking unchanged", "Scores du Lab recalculés, classement inchangé"),
        "toast.site" => ("Site updated", "Site mis à jour"),
        "toast.site.body" => ("tracker.json was rewritten", "tracker.json a été réécrit"),
        "toast.fault" => ("Watcher can no longer read the site", "Watcher ne peut plus lire le site"),
        "toast.fault.body" => ("A Watcher update is probably needed.", "Une mise à jour de Watcher est sûrement nécessaire."),
        "toast.test" => ("Test notification", "Notification de test"),
        "toast.test.body" => ("Notifications are working.", "Les notifications fonctionnent."),
        "toast.more" => ("… and {0} more", "… et {0} autre(s)"),
        "toast.sample1" => ("Example: foxhound #2 → #1", "Exemple : foxhound #2 → #1"),
        // tray
        "tray.open" => ("Open Watcher", "Ouvrir Watcher"),
        "tray.check" => ("Check now", "Vérifier maintenant"),
        "tray.mute" => ("Mute notifications", "Couper les notifications"),
        "tray.unmute" => ("Unmute notifications", "Réactiver les notifications"),
        "tray.quit" => ("Quit", "Quitter"),
        // native dialogs
        "box.crash.title" => ("Watcher: error", "Watcher : erreur"),
        "box.crash.text" => (
            "Watcher hit an unexpected error and must close.\n\n{0}\n\nDetails: {1}",
            "Watcher a rencontré une erreur inattendue et doit se fermer.\n\n{0}\n\nDétails : {1}",
        ),
        "box.webview.title" => ("Watcher: cannot display", "Watcher : affichage impossible"),
        "box.webview.text" => (
            "Watcher needs Microsoft Edge WebView2 to show its window.\n\nInstall “WebView2 Runtime” from Microsoft's website, then restart Watcher.\n\nError: {0}",
            "Watcher a besoin de Microsoft Edge WebView2 pour afficher sa fenêtre.\n\nInstalle « WebView2 Runtime » depuis le site de Microsoft, puis relance Watcher.\n\nErreur : {0}",
        ),
        _ => return None,
    };
    Some(if lang == Lang::Fr { fr } else { en })
}
