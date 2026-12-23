//! Idiomas de la interfaz.
//!
//! Regla: el texto visible vive en un `enum` de claves y una función que lo
//! resuelve por idioma (`tr`). Si falta una traducción, no compila: nunca llega
//! una cadena vacía a la pantalla.

use serde::{Deserialize, Serialize};

/// Idioma efectivo de la interfaz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    Es,
    /// Idioma de respaldo: lo que no tenemos traducido se muestra en inglés.
    #[default]
    En,
    Pt,
}

impl Lang {
    /// Idioma de una etiqueta BCP-47 (`es-AR`, `pt_BR`, `en`…). `None` si la
    /// app no lo tiene.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let primary = tag.split(['-', '_']).next()?.to_ascii_lowercase();
        match primary.as_str() {
            "es" => Some(Self::Es),
            "en" => Some(Self::En),
            "pt" => Some(Self::Pt),
            _ => None,
        }
    }

    /// Nombre del idioma en el propio idioma (así se reconoce aunque la
    /// interfaz esté en uno que no entendés).
    pub fn native_name(self) -> &'static str {
        match self {
            Self::Es => "Español",
            Self::En => "English",
            Self::Pt => "Português",
        }
    }
}

/// Lo que elige el usuario en Ajustes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LanguagePref {
    /// Seguir el idioma del sistema operativo.
    #[default]
    Auto,
    Es,
    En,
    Pt,
}

impl LanguagePref {
    pub const ALL: [Self; 4] = [Self::Auto, Self::Es, Self::En, Self::Pt];

    /// Idioma efectivo. En `Auto` se recorre la lista de idiomas preferidos del
    /// sistema (en orden) y gana el primero que la app tenga; si ninguno,
    /// inglés.
    pub fn resolve<S: AsRef<str>>(self, system_languages: &[S]) -> Lang {
        match self {
            Self::Es => Lang::Es,
            Self::En => Lang::En,
            Self::Pt => Lang::Pt,
            Self::Auto => system_languages
                .iter()
                .find_map(|tag| Lang::from_tag(tag.as_ref()))
                .unwrap_or(Lang::En),
        }
    }
}

/// Define el catálogo: cada clave EXIGE sus tres traducciones (es | en | pt).
/// Si falta una, la macro no compila.
macro_rules! catalog {
    ($($key:ident => $es:literal | $en:literal | $pt:literal;)+) => {
        /// Textos de la interfaz. Los marcadores `{0}`, `{1}`… se completan con `trf`.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Key { $($key),+ }

        impl Key {
            pub const ALL: &'static [Key] = &[$(Key::$key),+];
        }

        /// Texto de `key` en `lang`.
        pub fn tr(lang: Lang, key: Key) -> &'static str {
            match key {
                $(Key::$key => match lang {
                    Lang::Es => $es,
                    Lang::En => $en,
                    Lang::Pt => $pt,
                },)+
            }
        }
    };
}

/// Como `tr`, completando `{0}`, `{1}`… con `args`.
pub fn trf(lang: Lang, key: Key, args: &[&str]) -> String {
    let mut out = tr(lang, key).to_owned();
    for (i, arg) in args.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), arg);
    }
    out
}

catalog! {
    // --- Idioma
    LanguageSection => "Idioma" | "Language" | "Idioma";
    LanguageAuto => "Automático (idioma del sistema)" | "Automatic (system language)" | "Automático (idioma do sistema)";

    // --- Modos y panel principal
    ModeScreen => "Pantalla" | "Screen" | "Tela";
    ModeWindow => "Ventana" | "Window" | "Janela";
    ModeArea => "Área" | "Area" | "Área";
    NoAreaSelected => "Sin área seleccionada" | "No area selected" | "Nenhuma área selecionada";
    Change => "Cambiar" | "Change" | "Alterar";
    Choose => "Elegir" | "Choose" | "Escolher";
    PickAWindow => "Elegí una ventana" | "Pick a window" | "Escolha uma janela";
    NoWindows => "No hay ventanas disponibles" | "No windows available" | "Nenhuma janela disponível";
    Refresh => "Actualizar" | "Refresh" | "Atualizar";
    Delay => "Retraso" | "Delay" | "Atraso";
    DefaultMicNamed => "Predeterminado ({0})" | "Default ({0})" | "Padrão ({0})";
    DefaultMicSystem => "Predeterminado del sistema" | "System default" | "Padrão do sistema";
    MicNotConnected => "El micrófono elegido no está conectado: se usa el predeterminado." | "The selected microphone isn't connected: using the default." | "O microfone escolhido não está conectado: usando o padrão.";
    Audio => "Audio" | "Audio" | "Áudio";
    AudioSystem => "Sistema" | "System" | "Sistema";
    AudioMicrophone => "Micrófono" | "Microphone" | "Microfone";
    Webcam => "Webcam" | "Webcam" | "Webcam";
    WebcamOnlyWhileRecording => "La cámara se enciende solo al grabar." | "The camera only turns on while recording." | "A câmera só liga durante a gravação.";
    WebcamActive => "Webcam activa" | "Webcam on" | "Webcam ativa";
    WebcamWillShow => "Se verá en el video" | "It will show in the video" | "Aparecerá no vídeo";
    WebcamHiddenInVideo => "Oculta en el video" | "Hidden in the video" | "Oculta no vídeo";
    Record => "Grabar" | "Record" | "Gravar";
    Starting => "Iniciando…" | "Starting…" | "Iniciando…";
    CountdownStarts => "La grabación empieza en…" | "Recording starts in…" | "A gravação começa em…";
    Cancel => "Cancelar" | "Cancel" | "Cancelar";
    Saving => "Guardando…" | "Saving…" | "Salvando…";
    Paused => "En pausa" | "Paused" | "Em pausa";
    Recording => "Grabando" | "Recording" | "Gravando";
    Pause => "Pausar" | "Pause" | "Pausar";
    Resume => "Reanudar" | "Resume" | "Retomar";
    Stop => "Detener" | "Stop" | "Parar";
    HintRecordPause => "{0} grabar/detener  ·  {1} pausar" | "{0} record/stop  ·  {1} pause" | "{0} gravar/parar  ·  {1} pausar";
    HintWebcamSuffix => "  ·  {0} webcam" | "  ·  {0} webcam" | "  ·  {0} webcam";
    TipStopPause => "{0} detiene · {1} pausa" | "{0} stops · {1} pauses" | "{0} para · {1} pausa";

    // --- Resultado de la grabación
    Saved => "Guardado" | "Saved" | "Salvo";
    SavedWithSecs => "Guardado · {0} s" | "Saved · {0} s" | "Salvo · {0} s";
    WarnNoMic => " · Atención: no se grabó el micrófono" | " · Warning: the microphone wasn't recorded" | " · Atenção: o microfone não foi gravado";
    WarnNoSystemAudio => " · Atención: no se grabó el audio del sistema" | " · Warning: system audio wasn't recorded" | " · Atenção: o áudio do sistema não foi gravado";
    WarnDroppedAudio => " · Atención: se perdieron {0} fragmentos de audio" | " · Warning: {0} audio fragments were lost" | " · Atenção: {0} fragmentos de áudio foram perdidos";
    SavedSoFar => " Se guardó lo grabado ({0} s)." | " What was recorded has been saved ({0} s)." | " O que foi gravado foi salvo ({0} s).";
    RecordingStopped => "La grabación se detuvo: {0}.{1}" | "Recording stopped: {0}.{1}" | "A gravação parou: {0}.{1}";
    ShowInFinder => "Mostrar en Finder" | "Show in Finder" | "Mostrar no Finder";
    UploadToYoutube => "Subir a YouTube" | "Upload to YouTube" | "Enviar para o YouTube";
    OpenFolder => "Abrir carpeta" | "Open folder" | "Abrir pasta";
    FileGone => "{0} ya no existe: se movió o se borró." | "{0} no longer exists: it was moved or deleted." | "{0} não existe mais: foi movido ou apagado.";
    DragToYoutube => "Arrastrá {0} a la página de YouTube que se abrió." | "Drag {0} to the YouTube page that just opened." | "Arraste {0} para a página do YouTube que abriu.";

    // --- Avisos
    NoTrayIcon => "Sin ícono en la barra: {0}" | "No menu bar icon: {0}" | "Sem ícone na barra de menus: {0}";
    NoGlobalHotkeys => "Sin atajos globales ({0})" | "No global shortcuts ({0})" | "Sem atalhos globais ({0})";
    SaveSettingsFailed => "No pude guardar los ajustes: {0}" | "Couldn't save settings: {0}" | "Não consegui salvar os ajustes: {0}";
    HotkeyRejected => "No se pudo usar ese atajo: {0}" | "That shortcut can't be used: {0}" | "Não foi possível usar esse atalho: {0}";
    NoDisplaysYet => "Todavía no tengo los displays. Revisá el permiso de pantalla." | "I don't have the displays yet. Check the screen recording permission." | "Ainda não tenho as telas. Verifique a permissão de gravação de tela.";
    PickWindowFirst => "Elegí una ventana primero" | "Pick a window first" | "Escolha uma janela primeiro";
    CameraFailed => "No pude encender la cámara: {0}" | "Couldn't turn the camera on: {0}" | "Não consegui ligar a câmera: {0}";
    WebcamShownMsg => "Webcam visible en el video" | "Webcam visible in the video" | "Webcam visível no vídeo";
    WebcamHiddenMsg => "Webcam oculta en el video" | "Webcam hidden in the video" | "Webcam oculta no vídeo";
    WebcamTurnsOnMsg => "La webcam se enciende al empezar a grabar" | "The webcam turns on when recording starts" | "A webcam liga quando a gravação começa";
    WebcamOffMsg => "La webcam está apagada: activala en el panel" | "The webcam is off: enable it in the panel" | "A webcam está desligada: ative-a no painel";
    NoDisplayFound => "No se encontró ningún display" | "No display was found" | "Nenhuma tela foi encontrada";
    CreateDirFailed => "No se pudo crear {0}: {1}" | "Couldn't create {0}: {1}" | "Não foi possível criar {0}: {1}";

    SettingsUnreadable => "No pude leer los ajustes ({0}). Usé los valores por defecto; el archivo original quedó en {1}" | "Couldn't read the settings ({0}). Using the defaults; the original file was kept at {1}" | "Não consegui ler os ajustes ({0}). Usei os valores padrão; o arquivo original ficou em {1}";
    SettingsCannotOpen => "No pude abrir los ajustes: {0}" | "Couldn't open the settings: {0}" | "Não consegui abrir os ajustes: {0}";

    // --- Permisos
    PermScreen => "Falta el permiso de Grabación de pantalla. Activá Grabalo en Ajustes del Sistema y reabrí la app." | "Screen Recording permission is missing. Turn Grabalo on in System Settings and reopen the app." | "Falta a permissão de Gravação de tela. Ative o Grabalo em Ajustes do Sistema e reabra o app.";
    PermMicrophone => "El micrófono está bloqueado: activalo en Ajustes del Sistema o apagá el micrófono." | "The microphone is blocked: turn it on in System Settings or switch the microphone off." | "O microfone está bloqueado: ative-o em Ajustes do Sistema ou desligue o microfone.";
    PermCamera => "La cámara está bloqueada: activala en Ajustes del Sistema o apagá la webcam." | "The camera is blocked: turn it on in System Settings or switch the webcam off." | "A câmera está bloqueada: ative-a em Ajustes do Sistema ou desligue a webcam.";
    OpenSystemSettings => "Abrir Ajustes del Sistema" | "Open System Settings" | "Abrir Ajustes do Sistema";

    // --- Ajustes
    Back => "‹ Volver" | "‹ Back" | "‹ Voltar";
    Settings => "Ajustes" | "Settings" | "Ajustes";
    SectionVideo => "Video" | "Video" | "Vídeo";
    ShowCursor => "Mostrar cursor" | "Show cursor" | "Mostrar cursor";
    HideWindowWhileRecording => "Ocultar la ventana mientras grabo" | "Hide the window while recording" | "Ocultar a janela durante a gravação";
    HideWindowNote => "Los controles quedan en la barra de menú y en los atajos." | "Controls stay in the menu bar and the shortcuts." | "Os controles ficam na barra de menus e nos atalhos.";
    SectionDestination => "Carpeta de destino" | "Destination folder" | "Pasta de destino";
    ChangeEllipsis => "Cambiar…" | "Change…" | "Alterar…";
    Reset => "Restablecer" | "Reset" | "Restaurar";
    SectionHotkeys => "Atajos globales" | "Global shortcuts" | "Atalhos globais";
    HotkeyRecordStop => "Grabar / detener" | "Record / stop" | "Gravar / parar";
    HotkeyToggleWebcam => "Mostrar / ocultar webcam" | "Show / hide webcam" | "Mostrar / ocultar webcam";
    ResetAll => "Restablecer todo" | "Reset all" | "Restaurar tudo";
    HkNeedModifier => "Elegí al menos un modificador (Ctrl, Opt, Cmd o Shift)" | "Pick at least one modifier (Ctrl, Opt, Cmd or Shift)" | "Escolha pelo menos um modificador (Ctrl, Opt, Cmd ou Shift)";
    HkLettersOnly => "Las teclas deben ser letras de la A a la Z" | "Keys must be letters from A to Z" | "As teclas devem ser letras de A a Z";
    HkDistinct => "Cada acción necesita una tecla distinta" | "Each action needs a different key" | "Cada ação precisa de uma tecla diferente";

    // --- Webcam (ajustes)
    WebcamOverVideo => "Webcam sobre el video" | "Webcam over the video" | "Webcam sobre o vídeo";
    ShapeCircle => "Círculo" | "Circle" | "Círculo";
    ShapeSquare => "Cuadrado" | "Square" | "Quadrado";
    SizeSmall => "Chica" | "Small" | "Pequena";
    SizeMedium => "Media" | "Medium" | "Média";
    SizeLarge => "Grande" | "Large" | "Grande";
    SizeLabel => "Tamaño" | "Size" | "Tamanho";
    CornerTopLeft => "Arriba izq." | "Top left" | "Sup. esq.";
    CornerTopRight => "Arriba der." | "Top right" | "Sup. dir.";
    CornerBottomLeft => "Abajo izq." | "Bottom left" | "Inf. esq.";
    CornerBottomRight => "Abajo der." | "Bottom right" | "Inf. dir.";
    FloatingPreview => "Vista previa flotante al grabar" | "Floating preview while recording" | "Pré-visualização flutuante ao gravar";
    FloatingPreviewNote => "No sale en el video. Arrastrala donde quieras." | "It doesn't appear in the video. Drag it anywhere." | "Não aparece no vídeo. Arraste para onde quiser.";
    CameraDefault => "Predeterminada" | "Default" | "Padrão";
    CameraOnlyWhileRecording => "La cámara solo se enciende mientras grabás." | "The camera only turns on while you record." | "A câmera só liga enquanto você grava.";
    HiddenShort => "Oculta" | "Hidden" | "Oculta";

    // --- Menú de la barra y selector de área
    TrayShow => "Mostrar Grabalo" | "Show Grabalo" | "Mostrar o Grabalo";
    TrayRecordScreen => "Grabar pantalla" | "Record screen" | "Gravar tela";
    TrayOpenRecordings => "Abrir carpeta de grabaciones" | "Open recordings folder" | "Abrir pasta de gravações";
    TrayQuit => "Salir" | "Quit" | "Sair";
    AreaDragToChoose => "Arrastrá para elegir el área" | "Drag to choose the area" | "Arraste para escolher a área";
    AreaConfirmHint => "Tocá Grabar o presioná Enter  ·  Esc cancela" | "Click Record or press Enter  ·  Esc cancels" | "Clique em Gravar ou pressione Enter  ·  Esc cancela";
    AreaTooSmall => "Muy chico: arrastrá un área más grande" | "Too small: drag a larger area" | "Muito pequeno: arraste uma área maior";
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_LANGS: [Lang; 3] = [Lang::Es, Lang::En, Lang::Pt];

    #[test]
    fn tags_map_to_their_language_ignoring_region_and_case() {
        assert_eq!(Lang::from_tag("es-AR"), Some(Lang::Es));
        assert_eq!(Lang::from_tag("pt_BR"), Some(Lang::Pt));
        assert_eq!(Lang::from_tag("EN-us"), Some(Lang::En));
        assert_eq!(Lang::from_tag("zh-Hans-CN"), None);
        assert_eq!(Lang::from_tag(""), None);
    }

    #[test]
    fn an_unsupported_system_language_falls_back_to_english() {
        assert_eq!(LanguagePref::Auto.resolve(&["fr-FR"]), Lang::En);
        assert_eq!(LanguagePref::Auto.resolve(&["ja-JP", "de-DE"]), Lang::En);
        assert_eq!(LanguagePref::Auto.resolve::<&str>(&[]), Lang::En);
    }

    #[test]
    fn auto_takes_the_first_supported_language_in_the_system_list() {
        assert_eq!(
            LanguagePref::Auto.resolve(&["fr-FR", "pt-BR", "es"]),
            Lang::Pt
        );
        assert_eq!(LanguagePref::Auto.resolve(&["es-AR"]), Lang::Es);
    }

    #[test]
    fn an_explicit_choice_ignores_the_system() {
        assert_eq!(LanguagePref::En.resolve(&["es-AR"]), Lang::En);
        assert_eq!(LanguagePref::Pt.resolve::<&str>(&[]), Lang::Pt);
    }

    #[test]
    fn every_key_has_a_non_empty_text_in_every_language() {
        for lang in ALL_LANGS {
            for &key in Key::ALL {
                assert!(!tr(lang, key).is_empty(), "{lang:?} {key:?}");
            }
        }
    }

    #[test]
    fn the_preference_is_stored_as_plain_text_and_old_files_default_to_auto() {
        #[derive(Serialize, Deserialize, Default)]
        #[serde(default)]
        struct Probe {
            language: LanguagePref,
        }
        let saved = toml::to_string(&Probe {
            language: LanguagePref::Pt,
        })
        .unwrap();
        assert!(saved.contains("\"pt\""), "{saved}");
        let legacy: Probe = toml::from_str("").unwrap();
        assert_eq!(legacy.language, LanguagePref::Auto);
    }

    fn placeholders(text: &str) -> Vec<usize> {
        let mut found: Vec<usize> = (0..6)
            .filter(|i| text.contains(&format!("{{{i}}}")))
            .collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn every_language_uses_the_same_placeholders() {
        for &key in Key::ALL {
            let es = placeholders(tr(Lang::Es, key));
            assert_eq!(es, placeholders(tr(Lang::En, key)), "en {key:?}");
            assert_eq!(es, placeholders(tr(Lang::Pt, key)), "pt {key:?}");
        }
    }

    #[test]
    fn trf_fills_the_placeholders() {
        assert_eq!(
            trf(Lang::En, Key::SavedWithSecs, &["12.5"]),
            "Saved · 12.5 s"
        );
        assert_eq!(
            trf(Lang::Pt, Key::HintRecordPause, &["⌃⌥R", "⌃⌥P"]),
            "⌃⌥R gravar/parar  ·  ⌃⌥P pausar"
        );
    }
}
