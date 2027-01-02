//! The language of the messages written by the program. The text of the
//! windows lives in the .slint files and is translated by Slint (see
//! `lang/`); this file covers what Rust says: the status line, hints and notes.

use std::sync::atomic::{AtomicBool, Ordering};

static SPANISH: AtomicBool = AtomicBool::new(false);

/// `tr!("Saved: {}", path.display())` translates the first text and fills each `{}` in order.
macro_rules! tr {
    ($text:expr) => {
        $crate::i18n::tr($text)
    };
    ($text:expr, $($arg:expr),+ $(,)?) => {
        $crate::i18n::fill($crate::i18n::tr($text), &[$(&$arg as &dyn std::fmt::Display),+])
    };
}

/// The language to use: the saved choice, or Spanish, the language of the
/// family of apps (Groma, Cardomen and Seetun). English is there in Settings.
pub fn resolve(saved: &str) -> &'static str {
    if saved.to_lowercase().starts_with("en") {
        "en"
    } else {
        "es"
    }
}

pub fn use_language(code: &str) -> String {
    SPANISH.store(code == "es", Ordering::Relaxed);
    format!("{:?}", slint::select_bundled_translation(code))
}

pub fn spanish() -> bool {
    SPANISH.load(Ordering::Relaxed)
}

pub fn tr(text: &str) -> String {
    if spanish() {
        if let Some((_, es)) = TABLE.iter().find(|(en, _)| *en == text) {
            return (*es).to_string();
        }
    }
    text.to_string()
}

/// Replaces each `{}` with the next argument.
pub fn fill(text: String, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut args = args.iter();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("{}") {
        out.push_str(&rest[..at]);
        if let Some(arg) = args.next() {
            out.push_str(&arg.to_string());
        }
        rest = &rest[at + 2..];
    }
    out.push_str(rest);
    out
}

/// English text and its Spanish version.
const TABLE: &[(&str, &str)] = &[
    ("Static", "Estático"),
    ("Live", "En vivo"),
    ("Live, paused ({})", "En vivo, en pausa ({})"),
    ("by you", "por ti"),
    ("screen locked", "pantalla bloqueada"),
    ("a full screen app is open", "hay una app en pantalla completa"),
    ("a window covers it", "una ventana lo tapa"),
    ("on battery", "con batería"),
    ("The live player is not running. It starts when you apply a live wallpaper.", "El reproductor en vivo no está activo. Se inicia al aplicar un fondo en vivo."),
    ("Live player running (pid {}), paused by you.", "Reproductor en vivo activo (pid {}), en pausa por ti."),
    ("Live player running (pid {}), {} FPS.", "Reproductor en vivo activo (pid {}), {} FPS."),
    ("All displays", "Todas las pantallas"),
    ("All {} displays", "Todas las {} pantallas"),
    ("Display {}: {} × {}", "Pantalla {}: {} × {}"),
    ("All", "Todo"),
    ("Downloading...", "Descargando..."),
    ("Saved: {}", "Guardado: {}"),
    ("Live wallpaper: {}", "Fondo en vivo: {}"),
    ("Preview: {} (close its window when done)", "Vista previa: {} (cierra su ventana al terminar)"),
    ("Add some videos to this folder first", "Primero añade videos a esta carpeta"),
    ("Live player started", "Reproductor en vivo iniciado"),
    ("Slideshow of live wallpapers started", "Presentación de fondos en vivo iniciada"),
    ("Showing the static wallpaper", "Mostrando el fondo estático"),
    ("Pick a live wallpaper first", "Primero elige un fondo en vivo"),
    ("Live: {}", "En vivo: {}"),
    ("Add videos to a folder of Library videos first", "Primero añade videos a una carpeta de videos de la biblioteca"),
    ("Playlist \"{}\" started", "Playlist \"{}\" iniciada"),
    ("Downloading {} ...", "Descargando {} ..."),
    ("Saved to your library: {}", "Guardado en tu biblioteca: {}"),
    ("This video is too big to preview; download it instead", "Este video es muy grande para la vista previa; descárgalo"),
    ("Loading the preview...", "Cargando la vista previa..."),
    ("Plugin installed: {}. Turn it on in Settings, Sources", "Plugin instalado: {}. Actívalo en Ajustes, Fuentes"),
    ("Wallpaper set: {}", "Fondo puesto: {}"),
    ("Wallpaper put back: {}", "Fondo de antes puesto otra vez: {}"),
    ("Loading full image...", "Cargando la imagen completa..."),
    ("Checking for updates...", "Buscando actualizaciones..."),
    ("Welcome screen shuffled", "Pantalla de bienvenida mezclada"),
    ("Plugin removed with {} downloads", "Plugin quitado junto con {} descargas"),
    ("Plugin removed. Its downloads were kept", "Plugin quitado. Sus descargas se conservaron"),
    ("Enter a full address that starts with https://", "Escribe una dirección completa que empiece con https://"),
    ("That site doesn't allow apps. Open it in your browser and drag the file in.", "Ese sitio no permite apps. Ábrelo en tu navegador y arrastra el archivo aquí."),
    ("Looking at that address...", "Revisando esa dirección..."),
    ("Added {}. It is on: search to see what it has", "Añadido {}. Está activo: busca para ver qué tiene"),
    ("Put the plugin file in this folder, then restart Seetun", "Pon el archivo del plugin en esta carpeta y reinicia Seetun"),
    ("Cache cleared", "Caché vaciada"),
    ("The cache is already empty", "La caché ya está vacía"),
    ("Copied {}", "Copiado {}"),
    ("Could not copy {}", "No se pudo copiar {}"),
    ("It has no downloads on this computer.", "No tiene descargas en este equipo."),
    ("{} MB of downloads came from it.", "{} MB de descargas vinieron de ahí."),
    ("Not an image: {}", "No es una imagen: {}"),
    ("Moved to Downloads: {}", "Movido a Descargas: {}"),
    ("Added to My Live: {}", "Añadido a Mis fondos en vivo: {}"),
    ("Deleted: {}", "Borrado: {}"),
    ("Moved to {}", "Movido a {}"),
    ("Saved in the Pocket", "Guardado en el Pocket"),
    ("Looking for wallpapers with your Cardomen palette", "Buscando fondos con tu paleta de Cardomen"),
    ("Sent to Cardomen: {}", "Enviados a Cardomen: {}"),
    ("Seetun {} is ready on GitHub", "Seetun {} está lista en GitHub"),
    ("Seetun {} is ready: it starts when you open it again", "Seetun {} está lista: empieza la próxima vez que la abras"),
    ("You have the latest version", "Tienes la versión más reciente"),
    ("Saved in the Pocket: {}", "Guardados en el Pocket: {}"),
    ("No internet connection: Seetun keeps going with what you have saved", "Sin conexión a internet: Seetun sigue con lo que tienes guardado"),
    ("{} arrived from {} in your Library", "{} llegaron de {} a tu Biblioteca"),
    ("Sent to Cardomen: it falls onto the canvas in view", "Enviado a Cardomen: cae en el canvas que tienes abierto"),
    ("Could not send it to Cardomen: {}", "No se pudo enviar a Cardomen: {}"),
    ("Add some wallpapers to this folder first", "Primero añade fondos a esta carpeta"),
    ("Slideshow now uses {}", "La presentación ahora usa {}"),
    ("Added {} video(s) to your library", "Se añadieron {} video(s) a tu biblioteca"),
    ("{}-star favorites", "Favoritos de {} estrellas"),
    ("Drop videos here to add them. Drag to change the order, or drop onto a folder to move one.", "Suelta videos aquí para añadirlos. Arrastra para cambiar el orden o suéltalos sobre una carpeta para moverlos."),
    ("Drag to change the order. Click a star again to remove it.", "Arrastra para cambiar el orden. Vuelve a pulsar una estrella para quitarla."),
    ("Drag to change the order, or drop onto a folder in the Folders list to move it.", "Arrastra para cambiar el orden o suéltalo sobre una carpeta de la lista para moverlo."),
    ("Offline mode is on. Your saved wallpapers are in the Library.", "El modo sin conexión está activo. Tus fondos guardados están en la biblioteca."),
    ("Searching...", "Buscando..."),
    ("Nothing found. Try another word, color or resolution.", "No se encontró nada. Prueba otra palabra, color o resolución."),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_in_order() {
        assert_eq!(fill("a {} b {}".into(), &[&1, &"2"]), "a 1 b 2");
        assert_eq!(fill("no holes".into(), &[]), "no holes");
    }

    #[test]
    fn spanish_unless_english_was_chosen() {
        assert_eq!(resolve("es"), "es");
        assert_eq!(resolve("en"), "en");
        assert_eq!(resolve(""), "es");
    }

    #[test]
    fn every_table_entry_keeps_its_holes() {
        for (en, es) in TABLE {
            assert_eq!(en.matches("{}").count(), es.matches("{}").count(), "{en}");
        }
    }
}
