//! local: the menus' languages, the same as the kits' setups have. English is written in the code, each string is looked up
//! by it in TABLE, and one missing there shows in English. The language changes at once: the menus look it up each frame.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// the languages, their codes (as the setups keep them) and their names in themselves, in TABLE's column order
pub const LANGUAGES: [(&str, &str); 7] = [
    ("en", "English"),
    ("pt", "Português (Brasil)"),
    ("es", "Español"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("it", "Italiano"),
    ("ja", "日本語"),
];

static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// the language by its code, the system's when the code is empty or unknown
pub fn set(code: &str) {
    let code = if code.is_empty() { system() } else { code.to_owned() };
    CURRENT.store(index(&code).unwrap_or(0), Ordering::Relaxed);
}

/// the code of the language shown now
pub fn current() -> &'static str {
    LANGUAGES[CURRENT.load(Ordering::Relaxed)].0
}

fn index(code: &str) -> Option<usize> {
    let code = code.to_ascii_lowercase();
    LANGUAGES.iter().position(|(own, _)| code == *own || code.starts_with(&format!("{own}-")) || code.starts_with(&format!("{own}_")))
}

/// the system's language, a code like "pt-BR", English when it can't tell
pub fn system() -> String {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultLocaleName(name: *mut u16, size: i32) -> i32;
        }
        let mut name = [0u16; 85];
        let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
        if length > 1 {
            return String::from_utf16_lossy(&name[..length as usize - 1]);
        }
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(var) {
            if !value.is_empty() && value != "C" && value != "POSIX" {
                return value;
            }
        }
    }
    "en".to_owned()
}

/// text in the language shown now
pub fn tr(text: &str) -> &str {
    let column = CURRENT.load(Ordering::Relaxed);
    if column == 0 {
        return text;
    }
    static ROWS: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
    let rows = ROWS.get_or_init(|| TABLE.iter().enumerate().map(|(i, row)| (row[0], i)).collect());
    match rows.get(text) {
        Some(&row) if !TABLE[row][column].is_empty() => TABLE[row][column],
        _ => text,
    }
}

/// text w/ {name}s in it, in the language shown now, the names filled in
pub fn trf(text: &str, values: &[(&str, &str)]) -> String {
    let mut out = tr(text).to_owned();
    for (name, value) in values {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// English, Portuguese (Brazil), Spanish, French, German, Italian, Japanese
static TABLE: &[[&str; 7]] = &[
    // the pause menu
    ["PAUSED", "PAUSADO", "EN PAUSA", "EN PAUSE", "PAUSIERT", "IN PAUSA", "一時停止中"],
    ["Continue", "Continuar", "Continuar", "Reprendre", "Fortsetzen", "Continua", "再開"],
    ["Settings", "Configurações", "Ajustes", "Paramètres", "Einstellungen", "Impostazioni", "設定"],
    ["Cheats", "Cheats", "Trucos", "Codes de triche", "Cheats", "Trucchi", "チート"],
    ["Close cheats", "Fechar cheats", "Cerrar trucos", "Fermer les codes", "Cheats schließen", "Chiudi trucchi", "チートを閉じる"],
    ["Save state", "Save state", "Estado guardado", "Sauvegarde d’état", "Speicherstand", "Salvataggio rapido", "ステートセーブ"],
    ["Slot {n}", "Slot {n}", "Ranura {n}", "Emplacement {n}", "Platz {n}", "Slot {n}", "スロット {n}"],
    ["empty", "vazio", "vacío", "vide", "leer", "vuoto", "空き"],
    ["saved {when}", "salvo em {when}", "guardado el {when}", "sauvegardé le {when}", "gespeichert am {when}", "salvato il {when}", "{when} に保存"],
    ["Save", "Salvar", "Guardar", "Sauvegarder", "Speichern", "Salva", "セーブ"],
    ["Load", "Carregar", "Cargar", "Charger", "Laden", "Carica", "ロード"],
    ["Reset", "Reiniciar", "Reiniciar", "Réinitialiser", "Neu starten", "Riavvia", "リセット"],
    ["Fullscreen", "Tela cheia", "Pantalla completa", "Plein écran", "Vollbild", "Schermo intero", "フルスクリーン"],
    ["Help", "Ajuda", "Ayuda", "Aide", "Hilfe", "Aiuto", "ヘルプ"],
    ["Quit", "Sair", "Salir", "Quitter", "Beenden", "Esci", "終了"],
    ["Shortcuts", "Atalhos", "Atajos", "Raccourcis", "Tastenkürzel", "Scorciatoie", "ショートカット"],
    ["Right drag", "Arrastar (direito)", "Arrastrar (derecho)", "Glisser (droit)", "Rechts ziehen", "Trascina (destro)", "右ドラッグ"],
    ["Tilt the console", "Inclinar o console", "Inclinar la consola", "Incliner la console", "Konsole neigen", "Inclina la console", "本体を傾ける"],
    ["Copy info for a report", "Copiar informações para um relatório", "Copiar información para un informe", "Copier les infos pour un rapport", "Infos für einen Bericht kopieren", "Copia le informazioni per una segnalazione", "報告用の情報をコピー"],
    ["Fast forward", "Avanço rápido", "Avance rápido", "Avance rapide", "Vorspulen", "Avanti veloce", "早送り"],
    // the shortcuts
    ["Switch visible screen", "Alternar tela visível", "Cambiar pantalla visible", "Changer l’écran visible", "Sichtbaren Bildschirm wechseln", "Cambia schermo visibile", "表示画面を切り替える"],
    ["Menu", "Menu", "Menú", "Menu", "Menü", "Menu", "メニュー"],
    ["Save state to the slot", "Salvar estado no slot", "Guardar estado en la ranura", "Sauvegarder l’état dans l’emplacement", "Zustand im Platz speichern", "Salva lo stato nello slot", "スロットにステートセーブ"],
    ["Next save slot", "Próximo slot", "Siguiente ranura", "Emplacement suivant", "Nächster Platz", "Slot successivo", "次のスロット"],
    ["Load state from the slot", "Carregar estado do slot", "Cargar estado de la ranura", "Charger l’état de l’emplacement", "Zustand vom Platz laden", "Carica lo stato dallo slot", "スロットからステートロード"],
    ["Custom textures on / off", "Texturas personalizadas sim / não", "Texturas personalizadas sí / no", "Textures personnalisées oui / non", "Eigene Texturen an / aus", "Texture personalizzate sì / no", "カスタムテクスチャ オン / オフ"],
    ["Toggle fast forward", "Ligar / desligar o avanço rápido", "Activar / desactivar el avance rápido", "Activer / désactiver l’avance rapide", "Vorspulen an / aus", "Attiva / disattiva l’avanti veloce", "早送り オン / オフ"],
    ["Next screen layout", "Próximo layout de telas", "Siguiente disposición de pantallas", "Disposition des écrans suivante", "Nächste Bildschirmanordnung", "Disposizione schermi successiva", "次の画面レイアウト"],
    ["Texture dump on / off", "Dump de texturas sim / não", "Volcado de texturas sí / no", "Extraction des textures oui / non", "Textur-Dump an / aus", "Dump delle texture sì / no", "テクスチャダンプ オン / オフ"],
    ["Texture dump on", "Dump de texturas ligado", "Volcado de texturas activado", "Extraction des textures activée", "Textur-Dump an", "Dump delle texture attivato", "テクスチャダンプ オン"],
    ["Texture dump off", "Dump de texturas desligado", "Volcado de texturas desactivado", "Extraction des textures désactivée", "Textur-Dump aus", "Dump delle texture disattivato", "テクスチャダンプ オフ"],
    ["Blow into the mic, held", "Soprar no microfone (segurar)", "Soplar al micrófono (mantener)", "Souffler dans le micro (maintenir)", "Ins Mikrofon pusten (halten)", "Soffia nel microfono (tieni premuto)", "マイクに息を吹く（長押し）"],
    // the settings
    ["Done", "Concluído", "Hecho", "Terminé", "Fertig", "Fatto", "完了"],
    ["Display", "Tela", "Pantalla", "Affichage", "Anzeige", "Schermo", "表示"],
    ["Graphics", "Gráficos", "Gráficos", "Graphismes", "Grafik", "Grafica", "グラフィック"],
    ["Textures", "Texturas", "Texturas", "Textures", "Texturen", "Texture", "テクスチャ"],
    ["System", "Sistema", "Sistema", "Système", "System", "Sistema", "システム"],
    ["Sound", "Som", "Sonido", "Son", "Ton", "Audio", "サウンド"],
    ["Controls", "Controles", "Controles", "Commandes", "Steuerung", "Controlli", "操作"],
    ["On", "Sim", "Sí", "Oui", "An", "Sì", "オン"],
    ["Off", "Não", "No", "Non", "Aus", "No", "オフ"],
    ["The window and how the console's two screens are laid out in it, and the menus' language.",
     "A janela, como as duas telas do console ficam nela e o idioma dos menus.",
     "La ventana, cómo se colocan en ella las dos pantallas de la consola y el idioma de los menús.",
     "La fenêtre, la disposition des deux écrans de la console et la langue des menus.",
     "Das Fenster, wie die beiden Bildschirme der Konsole darin angeordnet sind, und die Sprache der Menüs.",
     "La finestra, come vi sono disposti i due schermi della console e la lingua dei menu.",
     "ウィンドウ、本体の2つの画面の配置、メニューの言語。"],
    ["How the 3D is drawn: on the GPU, at what resolution, and the console's 3D effect.",
     "Como o 3D é desenhado: na GPU, em que resolução, e o efeito 3D do console.",
     "Cómo se dibuja el 3D: en la GPU, a qué resolución, y el efecto 3D de la consola.",
     "Comment la 3D est dessinée : sur le GPU, à quelle résolution, et l’effet 3D de la console.",
     "Wie das 3D gezeichnet wird: auf der GPU, in welcher Auflösung, und der 3D-Effekt der Konsole.",
     "Come viene disegnato il 3D: sulla GPU, a quale risoluzione, e l’effetto 3D della console.",
     "3Dの描画方法：GPUで描くか、解像度、本体の3D効果。"],
    ["Custom textures replace the game's own with a texture pack, and the dump saves the game's textures to start one.",
     "Texturas personalizadas trocam as do jogo por um pacote de texturas, e o dump salva as texturas do jogo para começar um.",
     "Las texturas personalizadas sustituyen las del juego por un paquete de texturas, y el volcado guarda las del juego para empezar uno.",
     "Les textures personnalisées remplacent celles du jeu par un pack de textures, et l’extraction enregistre celles du jeu pour en commencer un.",
     "Eigene Texturen ersetzen die des Spiels durch ein Texturpaket, und der Dump speichert die Texturen des Spiels, um eines anzufangen.",
     "Le texture personalizzate sostituiscono quelle del gioco con un pacchetto di texture, e il dump salva quelle del gioco per iniziarne uno.",
     "カスタムテクスチャはゲームのテクスチャをテクスチャパックに置き換え、ダンプはパック作成用にゲームのテクスチャを保存します。"],
    ["The console the game runs on: its language, its cameras and microphone, and what runs the game's code.",
     "O console em que o jogo roda: o idioma, as câmeras e o microfone, e o que executa o código do jogo.",
     "La consola en la que se ejecuta el juego: su idioma, sus cámaras y micrófono, y qué ejecuta el código del juego.",
     "La console sur laquelle tourne le jeu : sa langue, ses caméras et son micro, et ce qui exécute le code du jeu.",
     "Die Konsole, auf der das Spiel läuft: ihre Sprache, Kameras und Mikrofon, und was den Code des Spiels ausführt.",
     "La console su cui gira il gioco: la lingua, le fotocamere e il microfono, e cosa esegue il codice del gioco.",
     "ゲームが動く本体：言語、カメラとマイク、ゲームのコードを実行する方式。"],
    ["The game's sound.", "O som do jogo.", "El sonido del juego.", "Le son du jeu.", "Der Ton des Spiels.", "L’audio del gioco.", "ゲームのサウンド。"],
    ["The keyboard's keys and the controller's buttons for each of the console's.",
     "As teclas do teclado e os botões do controle para cada botão do console.",
     "Las teclas del teclado y los botones del mando para cada botón de la consola.",
     "Les touches du clavier et les boutons de la manette pour chacun de ceux de la console.",
     "Die Tasten der Tastatur und die Knöpfe des Controllers für jeden Knopf der Konsole.",
     "I tasti della tastiera e i pulsanti del controller per ciascuno di quelli della console.",
     "本体の各ボタンに割り当てるキーボードのキーとコントローラーのボタン。"],
    ["Zakuro's own shortcuts, on the keyboard and on a controller. A controller shortcut can be one button or two held together, like L2 + R2 or L3 + R3. Esc always opens the menu.",
     "Os atalhos do Zakuro, no teclado e no controle. Um atalho de controle pode ser um botão ou dois segurados juntos, como L2 + R2 ou L3 + R3. Esc sempre abre o menu.",
     "Los atajos de Zakuro, en el teclado y en un mando. Un atajo de mando puede ser un botón o dos pulsados a la vez, como L2 + R2 o L3 + R3. Esc siempre abre el menú.",
     "Les raccourcis de Zakuro, au clavier et à la manette. Un raccourci manette peut être un bouton ou deux maintenus ensemble, comme L2 + R2 ou L3 + R3. Échap ouvre toujours le menu.",
     "Zakuros eigene Tastenkürzel, auf der Tastatur und am Controller. Ein Controller-Kürzel kann ein Knopf sein oder zwei zusammen gehaltene, wie L2 + R2 oder L3 + R3. Esc öffnet immer das Menü.",
     "Le scorciatoie di Zakuro, sulla tastiera e sul controller. Una scorciatoia del controller può essere un pulsante o due tenuti insieme, come L2 + R2 o L3 + R3. Esc apre sempre il menu.",
     "Zakuro独自のショートカット（キーボードとコントローラー）。コントローラーのショートカットは1つのボタン、またはL2 + R2やL3 + R3のように同時に押す2つのボタンにできます。Escでいつでもメニューが開きます。"],
    // Display
    ["Frame rate", "Taxa de quadros", "Fotogramas por segundo", "Fréquence d’images", "Bildrate", "Frequenza dei fotogrammi", "フレームレート"],
    ["Sets this game's target FPS. Turn off any separate frame-rate cheats before changing it.", "Define o FPS alvo deste jogo. Desative cheats de FPS separados antes de mudar a taxa.", "Fija los FPS objetivo de este juego. Desactiva los trucos de FPS antes de cambiar la tasa.", "Définit les FPS cibles du jeu. Désactivez les codes de fréquence d’images avant de modifier ce réglage.", "Legt die Zielbildrate fest. Deaktiviere separate Bildraten-Cheats vor dem Ändern.", "Imposta gli FPS del gioco. Disattiva i trucchi per gli FPS prima di modificare l’impostazione.", "ゲームの目標FPSを設定します。変更前に別のFPSチートを無効にしてください。"],
    ["Window", "Janela", "Ventana", "Fenêtre", "Fenster", "Finestra", "ウィンドウ"],
    ["Custom", "Personalizado", "Personalizado", "Personnalisée", "Eigene", "Personalizzata", "カスタム"],
    ["{n}× the console", "{n}× o console", "{n}× la consola", "{n}× la console", "{n}× die Konsole", "{n}× la console", "本体の{n}倍"],
    ["Window size", "Tamanho da janela", "Tamaño de la ventana", "Taille de la fenêtre", "Fenstergröße", "Dimensione della finestra", "ウィンドウサイズ"],
    ["or the whole screen", "ou a tela inteira", "o toda la pantalla", "ou tout l’écran", "oder der ganze Bildschirm", "o tutto lo schermo", "または全画面"],
    ["The window's size: a multiple of the console's screens, a common size, one you type in, or full screen. The Fullscreen shortcut (F11 by default) switches it while playing.",
     "O tamanho da janela: um múltiplo das telas do console, um tamanho comum, um que você digita, ou tela cheia. O atalho Tela cheia (F11 por padrão) alterna durante o jogo.",
     "El tamaño de la ventana: un múltiplo de las pantallas de la consola, un tamaño común, uno que escribas o pantalla completa. El atajo Pantalla completa (F11 por defecto) lo cambia mientras juegas.",
     "La taille de la fenêtre : un multiple des écrans de la console, une taille courante, une que vous tapez, ou le plein écran. Le raccourci Plein écran (F11 par défaut) le bascule en jeu.",
     "Die Fenstergröße: ein Vielfaches der Konsolenbildschirme, eine gängige Größe, eine eigene oder Vollbild. Das Kürzel Vollbild (standardmäßig F11) schaltet es beim Spielen um.",
     "La dimensione della finestra: un multiplo degli schermi della console, una dimensione comune, una che digiti o lo schermo intero. La scorciatoia Schermo intero (F11 di default) lo cambia durante il gioco.",
     "ウィンドウのサイズ：本体の画面の倍数、一般的なサイズ、入力したサイズ、またはフルスクリーン。フルスクリーンのショートカット（初期設定はF11）でプレイ中に切り替えられます。"],
    ["Custom…", "Personalizado…", "Personalizado…", "Personnalisée…", "Eigene…", "Personalizzata…", "カスタム…"],
    ["Custom size", "Tamanho personalizado", "Tamaño personalizado", "Taille personnalisée", "Eigene Größe", "Dimensione personalizzata", "カスタムサイズ"],
    ["width × height, in pixels", "largura × altura, em pixels", "ancho × alto, en píxeles", "largeur × hauteur, en pixels", "Breite × Höhe, in Pixeln", "larghezza × altezza, in pixel", "幅 × 高さ（ピクセル）"],
    ["Type the window's width and height, then Apply.", "Digite a largura e a altura da janela e clique em Aplicar.", "Escribe el ancho y el alto de la ventana y pulsa Aplicar.", "Tapez la largeur et la hauteur de la fenêtre, puis Appliquer.", "Gib Breite und Höhe des Fensters ein, dann Übernehmen.", "Digita larghezza e altezza della finestra, poi Applica.", "ウィンドウの幅と高さを入力して「適用」を押します。"],
    ["Apply", "Aplicar", "Aplicar", "Appliquer", "Übernehmen", "Applica", "適用"],
    ["VSync", "VSync", "VSync", "VSync", "VSync", "VSync", "垂直同期"],
    ["no tearing, in step with the monitor", "sem cortes na imagem, no ritmo do monitor", "sin cortes, al ritmo del monitor", "sans déchirure, au rythme de l'écran", "ohne Tearing, im Takt des Monitors", "senza strappi, al ritmo del monitor", "ティアリングなし、モニターに同期"],
    [
     "Classic and No queue show each picture in step with the monitor, without tearing. Classic lines pictures up and can stutter; No queue shows the newest one (where the graphics card can, else it is like Classic). Off doesn't wait and can tear. It changes at once.",
     "Clássico e Sem fila mostram cada imagem no ritmo do monitor, sem cortes. O Clássico enfileira as imagens e pode travar; o Sem fila mostra a mais nova (se a placa de vídeo permitir; senão é igual ao Clássico). Não: não espera e pode cortar. Muda na hora.",
     "Clásico y Sin cola muestran cada imagen al ritmo del monitor, sin cortes. Clásico pone las imágenes en cola y puede dar tirones; Sin cola muestra la más nueva (si la tarjeta gráfica puede; si no, es como Clásico). No: no espera y puede cortar. Cambia al momento.",
     "Classique et Sans file affichent chaque image au rythme de l'écran, sans déchirure. Classique met les images en file et peut saccader ; Sans file montre la plus récente (si la carte graphique le permet, sinon comme Classique). Non : n'attend pas et peut déchirer. Effet immédiat.",
     "Klassisch und Ohne Warteschlange zeigen jedes Bild im Takt des Monitors, ohne Tearing. Klassisch reiht die Bilder auf und kann ruckeln; Ohne Warteschlange zeigt das neueste (wenn die Grafikkarte es kann, sonst wie Klassisch). Aus: wartet nicht, Tearing möglich. Wirkt sofort.",
     "Classico e Senza coda mostrano ogni immagine al ritmo del monitor, senza strappi. Classico mette le immagini in coda e può andare a scatti; Senza coda mostra la più recente (se la scheda video lo consente, altrimenti come Classico). No: non aspetta e può strappare. Cambia subito.",
     "「従来」と「キューなし」はモニターに同期して表示し、ティアリングがありません。「従来」は画像を順番待ちさせるためカクつくことがあります。「キューなし」は最新の画像を表示します（非対応のGPUでは「従来」と同じ）。「オフ」は待たないのでティアリングが出ることがあります。すぐに反映されます。",
    ],
    ["Classic", "Clássico", "Clásico", "Classique", "Klassisch", "Classico", "従来"],
    ["No queue", "Sem fila", "Sin cola", "Sans file", "Ohne Warteschlange", "Senza coda", "キューなし"],
    ["Remember window position", "Lembrar a posição da janela", "Recordar la posición de la ventana", "Retenir la position de la fenêtre", "Fensterposition merken", "Ricorda la posizione della finestra", "ウィンドウの位置を記憶"],
    ["Opens the window where it was when the game last closed, instead of where Windows puts it.",
     "Abre a janela onde ela estava quando o jogo foi fechado, em vez de onde o sistema a coloca.",
     "Abre la ventana donde estaba al cerrar el juego la última vez, en lugar de donde la pone el sistema.",
     "Ouvre la fenêtre là où elle était à la dernière fermeture du jeu, au lieu de là où le système la place.",
     "Öffnet das Fenster dort, wo es beim letzten Schließen war, statt dort, wo das System es hinsetzt.",
     "Apre la finestra dov’era l’ultima volta che il gioco è stato chiuso, invece di dove la mette il sistema.",
     "システムが決める位置ではなく、前回ゲームを閉じたときの位置でウィンドウを開きます。"],
    ["Screens", "Telas", "Pantallas", "Écrans", "Bildschirme", "Schermi", "画面"],
    ["Layout", "Layout", "Disposición", "Disposition", "Anordnung", "Disposizione", "レイアウト"],
    ["a shortcut switches it while playing", "um atalho troca durante o jogo", "un atajo lo cambia mientras juegas", "un raccourci la change en jeu", "ein Kürzel wechselt sie beim Spielen", "una scorciatoia la cambia durante il gioco", "プレイ中にショートカットで切り替え"],
    ["How the top and bottom screens are arranged in the window. F9 (by default, Settings > Shortcuts) switches the layout.",
     "Como as telas de cima e de baixo ficam na janela. F9 (por padrão, Configurações > Atalhos) troca o layout.",
     "Cómo se colocan las pantallas superior e inferior en la ventana. F9 (por defecto, Ajustes > Atajos) cambia la disposición.",
     "Comment les écrans du haut et du bas sont disposés dans la fenêtre. F9 (par défaut, Paramètres > Raccourcis) change la disposition.",
     "Wie oberer und unterer Bildschirm im Fenster angeordnet sind. F9 (standardmäßig, Einstellungen > Tastenkürzel) wechselt die Anordnung.",
     "Come sono disposti nella finestra lo schermo superiore e quello inferiore. F9 (di default, Impostazioni > Scorciatoie) cambia la disposizione.",
     "上画面と下画面のウィンドウ内での配置。F9（初期設定、設定 > ショートカット）でレイアウトを切り替えます。"],
    ["Rotation", "Rotação", "Rotación", "Rotation", "Drehung", "Rotazione", "回転"],
    ["Turns the screens, for monitors on their side.", "Gira as telas, para monitores de lado.", "Gira las pantallas, para monitores en vertical.", "Tourne les écrans, pour les moniteurs posés sur le côté.", "Dreht die Bildschirme, für hochkant gestellte Monitore.", "Ruota gli schermi, per monitor in verticale.", "縦置きモニター用に画面を回転します。"],
    ["Top screen shape", "Formato da tela de cima", "Forma de la pantalla superior", "Format de l’écran du haut", "Form des oberen Bildschirms", "Formato dello schermo superiore", "上画面の形"],
    ["needs a widescreen code", "precisa de um código widescreen", "necesita un código de pantalla ancha", "nécessite un code écran large", "braucht einen Breitbild-Code", "richiede un codice widescreen", "ワイド画面コードが必要"],
    ["Shows the top screen wider than the console's. Games still draw it at the console's shape, so only change this with a widescreen code for the game.",
     "Mostra a tela de cima mais larga que a do console. Os jogos continuam desenhando no formato do console, então só mude isso com um código widescreen para o jogo.",
     "Muestra la pantalla superior más ancha que la de la consola. Los juegos la siguen dibujando con la forma de la consola, así que cámbialo solo con un código de pantalla ancha para el juego.",
     "Affiche l’écran du haut plus large que celui de la console. Les jeux le dessinent toujours au format de la console, ne changez donc ceci qu’avec un code écran large pour le jeu.",
     "Zeigt den oberen Bildschirm breiter als den der Konsole. Spiele zeichnen ihn weiter in der Form der Konsole, ändere das also nur mit einem Breitbild-Code für das Spiel.",
     "Mostra lo schermo superiore più largo di quello della console. I giochi lo disegnano comunque nel formato della console, quindi cambialo solo con un codice widescreen per il gioco.",
     "上画面を本体より横長に表示します。ゲームは本体の形で描画し続けるため、そのゲーム用のワイド画面コードがあるときだけ変更してください。"],
    ["Filter", "Filtro", "Filtro", "Filtre", "Filter", "Filtro", "フィルター"],
    ["How the screens' pixels look scaled up: smooth, sharp with soft edges, or plain squares.",
     "Como os pixels das telas ficam ampliados: suaves, nítidos com bordas suaves, ou quadrados simples.",
     "Cómo se ven ampliados los píxeles de las pantallas: suaves, nítidos con bordes suaves o cuadrados simples.",
     "L’aspect des pixels des écrans agrandis : lisses, nets aux bords adoucis, ou simples carrés.",
     "Wie die Pixel der Bildschirme vergrößert aussehen: weich, scharf mit weichen Kanten oder einfache Quadrate.",
     "Come appaiono ingranditi i pixel degli schermi: morbidi, nitidi con bordi smussati o semplici quadrati.",
     "拡大したときの画面のピクセルの見え方：なめらか、輪郭のやわらかいシャープ、または単純な四角。"],
    ["Whole-number scaling", "Escala por números inteiros", "Escalado por números enteros", "Mise à l’échelle entière", "Ganzzahlige Skalierung", "Scala per numeri interi", "整数倍スケーリング"],
    ["Every pixel gets the same size, with a border around the screens.", "Todos os pixels ficam do mesmo tamanho, com uma borda em volta das telas.", "Todos los píxeles tienen el mismo tamaño, con un borde alrededor de las pantallas.", "Chaque pixel a la même taille, avec une bordure autour des écrans.", "Jedes Pixel bekommt dieselbe Größe, mit einem Rand um die Bildschirme.", "Ogni pixel ha la stessa dimensione, con un bordo intorno agli schermi.", "すべてのピクセルが同じ大きさになり、画面の周りに枠ができます。"],
    ["Show frame rate", "Mostrar a taxa de quadros", "Mostrar los fotogramas por segundo", "Afficher les images par seconde", "Bildrate anzeigen", "Mostra i fotogrammi al secondo", "フレームレートを表示"],
    ["in the top left corner", "no canto superior esquerdo", "en la esquina superior izquierda", "dans le coin en haut à gauche", "oben links", "nell’angolo in alto a sinistra", "左上に表示"],
    ["Shows the frames drawn each second over the game.", "Mostra sobre o jogo os quadros desenhados a cada segundo.", "Muestra sobre el juego los fotogramas dibujados cada segundo.", "Affiche par-dessus le jeu les images dessinées chaque seconde.", "Zeigt über dem Spiel die pro Sekunde gezeichneten Bilder.", "Mostra sopra il gioco i fotogrammi disegnati ogni secondo.", "毎秒描画されるフレーム数をゲームの上に表示します。"],
    ["Language", "Idioma", "Idioma", "Langue", "Sprache", "Lingua", "言語"],
    ["Menu language", "Idioma dos menus", "Idioma de los menús", "Langue des menus", "Sprache der Menüs", "Lingua dei menu", "メニューの言語"],
    ["changes at once", "muda na hora", "cambia al instante", "change aussitôt", "wechselt sofort", "cambia subito", "すぐに切り替わります"],
    ["The language of these menus, which changes at once. The game's own text follows the console's language, in System.",
     "O idioma destes menus, que muda na hora. O texto do próprio jogo segue o idioma do console, em Sistema.",
     "El idioma de estos menús, que cambia al instante. El texto del propio juego sigue el idioma de la consola, en Sistema.",
     "La langue de ces menus, qui change aussitôt. Le texte du jeu lui-même suit la langue de la console, dans Système.",
     "Die Sprache dieser Menüs, die sofort wechselt. Der Text des Spiels selbst folgt der Sprache der Konsole, unter System.",
     "La lingua di questi menu, che cambia subito. Il testo del gioco segue la lingua della console, in Sistema.",
     "このメニューの言語で、すぐに切り替わります。ゲーム本体の文章は「システム」の本体の言語に従います。"],
    ["System's ({language})", "Do sistema ({language})", "La del sistema ({language})", "Celle du système ({language})", "Systemsprache ({language})", "Quella del sistema ({language})", "システムの言語（{language}）"],
    // the settings' names for what they pick
    ["Top over bottom", "De cima sobre a de baixo", "Superior sobre inferior", "Haut au-dessus du bas", "Oben über unten", "Superiore sopra inferiore", "上下に並べる"],
    ["Screens side by side", "Telas lado a lado", "Pantallas lado a lado", "Écrans côte à côte", "Bildschirme nebeneinander", "Schermi affiancati", "左右に並べる"],
    ["Top screen only", "Só a tela de cima", "Solo la pantalla superior", "Écran du haut seul", "Nur oberer Bildschirm", "Solo schermo superiore", "上画面のみ"],
    ["Bottom screen only", "Só a tela de baixo", "Solo la pantalla inferior", "Écran du bas seul", "Nur unterer Bildschirm", "Solo schermo inferiore", "下画面のみ"],
    ["Big top screen, small bottom one", "Tela de cima grande, a de baixo pequena", "Pantalla superior grande, inferior pequeña", "Grand écran du haut, petit écran du bas", "Großer oberer, kleiner unterer Bildschirm", "Schermo superiore grande, inferiore piccolo", "上画面を大きく、下画面を小さく"],
    ["Touch screen over the top one", "Tela de toque sobre a de cima", "Pantalla táctil sobre la superior", "Écran tactile sur celui du haut", "Touchscreen über dem oberen", "Touch screen sopra quello superiore", "上画面にタッチ画面を重ねる"],
    ["Touch screen size", "Tamanho da tela de toque", "Tamaño de la pantalla táctil", "Taille de l’écran tactile", "Größe des Touchscreens", "Dimensione del touch screen", "タッチ画面の大きさ"],
    ["The width of the touch screen drawn over the top one, as a share of it. F8 (by default, Settings > Shortcuts) shows and hides it.", "A largura da tela de toque desenhada sobre a de cima, em proporção a ela. F8 (por padrão, Configurações > Atalhos) mostra e esconde.", "El ancho de la pantalla táctil sobre la superior, en proporción a ella. F8 (por defecto, Ajustes > Atajos) la muestra y oculta.", "La largeur de l’écran tactile posé sur celui du haut, en proportion de celui-ci. F8 (par défaut, Paramètres > Raccourcis) l’affiche ou le masque.", "Die Breite des Touchscreens über dem oberen Bildschirm, als Anteil davon. F8 (Standard, Einstellungen > Kurzbefehle) blendet ihn ein und aus.", "La larghezza del touch screen sopra quello superiore, in proporzione. F8 (predefinito, Impostazioni > Scorciatoie) lo mostra e nasconde.", "上画面に重ねるタッチ画面の幅（上画面に対する割合）。F8（初期設定。設定 > ショートカット）で表示と非表示を切り替えます。"],
    ["Touch screen corner", "Canto da tela de toque", "Esquina de la pantalla táctil", "Coin de l’écran tactile", "Ecke des Touchscreens", "Angolo del touch screen", "タッチ画面の位置"],
    ["The corner of the top screen the touch screen is drawn over.", "O canto da tela de cima onde a tela de toque aparece.", "La esquina de la pantalla superior donde aparece la táctil.", "Le coin de l’écran du haut où apparaît l’écran tactile.", "Die Ecke des oberen Bildschirms, in der der Touchscreen erscheint.", "L’angolo dello schermo superiore dove appare il touch screen.", "タッチ画面を表示する上画面の角。"],
    ["Upper left", "Superior esquerdo", "Arriba a la izquierda", "En haut à gauche", "Oben links", "In alto a sinistra", "左上"],
    ["Upper right", "Superior direito", "Arriba a la derecha", "En haut à droite", "Oben rechts", "In alto a destra", "右上"],
    ["Lower left", "Inferior esquerdo", "Abajo a la izquierda", "En bas à gauche", "Unten links", "In basso a sinistra", "左下"],
    ["Lower right", "Inferior direito", "Abajo a la derecha", "En bas à droite", "Unten rechts", "In basso a destra", "右下"],
    ["Show / hide the touch screen", "Mostrar / esconder a tela de toque", "Mostrar / ocultar la pantalla táctil", "Afficher / masquer l’écran tactile", "Touchscreen ein-/ausblenden", "Mostra / nascondi il touch screen", "タッチ画面の表示／非表示"],
    ["Pick the touch screen over the top one with the layout shortcut", "Escolha a tela de toque sobre a de cima com o atalho de layout", "Elige la táctil sobre la superior con el atajo de disposición", "Choisissez l’écran tactile sur celui du haut avec le raccourci de disposition", "Wähle den Touchscreen über dem oberen mit dem Anordnungs-Kürzel", "Scegli il touch screen sopra quello superiore con la scorciatoia di disposizione", "配置ショートカットでタッチ画面の重ね表示を選んでください"],
    ["Swap the overlaid screens", "Trocar as telas sobrepostas", "Intercambiar las pantallas superpuestas", "Intervertir les écrans superposés", "Überlagerte Bildschirme tauschen", "Scambia gli schermi sovrapposti", "重ねた画面を入れ替える"],
    ["0 degree", "0 graus", "0 grados", "0 degré", "0 Grad", "0 gradi", "0度"],
    ["90 degree", "90 graus", "90 grados", "90 degrés", "90 Grad", "90 gradi", "90度"],
    ["180 degree", "180 graus", "180 grados", "180 degrés", "180 Grad", "180 gradi", "180度"],
    ["270 degree", "270 graus", "270 grados", "270 degrés", "270 Grad", "270 gradi", "270度"],
    ["Smooth", "Suave", "Suave", "Lisse", "Weich", "Morbido", "なめらか"],
    ["Sharp", "Nítido", "Nítido", "Net", "Scharf", "Nitido", "シャープ"],
    ["Pixels", "Pixels", "Píxeles", "Pixels", "Pixel", "Pixel", "ピクセル"],
    ["The console's, 5:3", "O do console, 5:3", "La de la consola, 5:3", "Celui de la console, 5:3", "Wie die Konsole, 5:3", "Quello della console, 5:3", "本体と同じ 5:3"],
    ["Red and cyan glasses", "Óculos vermelho e ciano", "Gafas rojas y cian", "Lunettes rouge et cyan", "Rot-Cyan-Brille", "Occhiali rosso e ciano", "赤青メガネ"],
    ["Side by side", "Lado a lado", "Lado a lado", "Côte à côte", "Nebeneinander", "Affiancato", "サイドバイサイド"],
    ["Side by side, half width", "Lado a lado, meia largura", "Lado a lado, medio ancho", "Côte à côte, demi-largeur", "Nebeneinander, halbe Breite", "Affiancato, metà larghezza", "サイドバイサイド（半幅）"],
    ["Alternate rows", "Linhas alternadas", "Líneas alternas", "Lignes alternées", "Abwechselnde Zeilen", "Righe alternate", "ラインごとに交互"],
    ["Japanese", "Japonês", "Japonés", "Japonais", "Japanisch", "Giapponese", "日本語"],
    ["English", "Inglês", "Inglés", "Anglais", "Englisch", "Inglese", "英語"],
    ["French", "Francês", "Francés", "Français", "Französisch", "Francese", "フランス語"],
    ["German", "Alemão", "Alemán", "Allemand", "Deutsch", "Tedesco", "ドイツ語"],
    ["Italian", "Italiano", "Italiano", "Italien", "Italienisch", "Italiano", "イタリア語"],
    ["Spanish", "Espanhol", "Español", "Espagnol", "Spanisch", "Spagnolo", "スペイン語"],
    ["Chinese (Simplified)", "Chinês (simplificado)", "Chino (simplificado)", "Chinois (simplifié)", "Chinesisch (vereinfacht)", "Cinese (semplificato)", "中国語（簡体字）"],
    ["Korean", "Coreano", "Coreano", "Coréen", "Koreanisch", "Coreano", "韓国語"],
    ["Dutch", "Holandês", "Neerlandés", "Néerlandais", "Niederländisch", "Olandese", "オランダ語"],
    ["Portuguese", "Português", "Portugués", "Portugais", "Portugiesisch", "Portoghese", "ポルトガル語"],
    ["Russian", "Russo", "Ruso", "Russe", "Russisch", "Russo", "ロシア語"],
    ["Chinese (Traditional)", "Chinês (tradicional)", "Chino (tradicional)", "Chinois (traditionnel)", "Chinesisch (traditionell)", "Cinese (tradizionale)", "中国語（繁体字）"],
    ["The computer's camera", "A câmera do computador", "La cámara del ordenador", "La caméra de l’ordinateur", "Die Kamera des Computers", "La fotocamera del computer", "コンピューターのカメラ"],
    ["A picture", "Uma imagem", "Una imagen", "Une image", "Ein Bild", "Un’immagine", "画像"],
    ["Nothing", "Nada", "Nada", "Rien", "Nichts", "Niente", "なし"],
    ["The computer's microphone", "O microfone do computador", "El micrófono del ordenador", "Le micro de l’ordinateur", "Das Mikrofon des Computers", "Il microfono del computer", "コンピューターのマイク"],
    // Graphics
    ["Rendering", "Renderização", "Renderizado", "Rendu", "Darstellung", "Rendering", "レンダリング"],
    ["Presented with", "Apresentado com", "Presentado con", "Affiché avec", "Dargestellt mit", "Presentato con", "表示API"],
    ["after restart", "ao reabrir", "al reiniciar el programa", "après redémarrage", "nach Neustart", "al riavvio", "再起動後に反映"],
    ["The graphics API the window is drawn with. Vulkan is faster and has frame interpolation; OpenGL is the fallback for old drivers.",
     "A API gráfica usada para desenhar a janela. Vulkan é mais rápida e tem interpolação de quadros; OpenGL é a alternativa para drivers antigos.",
     "La API gráfica con la que se dibuja la ventana. Vulkan es más rápida y tiene interpolación de fotogramas; OpenGL es la alternativa para drivers antiguos.",
     "L’API graphique qui dessine la fenêtre. Vulkan est plus rapide et a l’interpolation d’images ; OpenGL est la solution de repli pour les anciens pilotes.",
     "Die Grafik-API, mit der das Fenster gezeichnet wird. Vulkan ist schneller und hat Bildinterpolation; OpenGL ist der Ausweg für alte Treiber.",
     "L’API grafica con cui viene disegnata la finestra. Vulkan è più veloce e ha l’interpolazione dei fotogrammi; OpenGL è il ripiego per i driver vecchi.",
     "ウィンドウの描画に使うグラフィックAPI。Vulkanは高速でフレーム補間があり、OpenGLは古いドライバー用の代替です。"],
    ["Draw the 3D on the GPU", "Desenhar o 3D na GPU", "Dibujar el 3D en la GPU", "Dessiner la 3D sur le GPU", "3D auf der GPU zeichnen", "Disegna il 3D sulla GPU", "3DをGPUで描画"],
    ["after Reset", "após Reiniciar", "tras Reiniciar", "après Réinitialiser", "nach Neu starten", "dopo Riavvia", "リセット後に反映"],
    ["Draws the game's 3D on the graphics card, at any resolution and with texture packs. Off, it is drawn on the CPU at the console's own resolution.",
     "Desenha o 3D do jogo na placa de vídeo, em qualquer resolução e com pacotes de texturas. Desligado, é desenhado na CPU na resolução do próprio console.",
     "Dibuja el 3D del juego en la tarjeta gráfica, a cualquier resolución y con paquetes de texturas. Desactivado, se dibuja en la CPU a la resolución de la consola.",
     "Dessine la 3D du jeu sur la carte graphique, à toute résolution et avec les packs de textures. Désactivé, elle est dessinée sur le CPU à la résolution de la console.",
     "Zeichnet das 3D des Spiels auf der Grafikkarte, in jeder Auflösung und mit Texturpaketen. Aus, wird es auf der CPU in der Auflösung der Konsole gezeichnet.",
     "Disegna il 3D del gioco sulla scheda video, a qualsiasi risoluzione e con i pacchetti di texture. Disattivato, viene disegnato sulla CPU alla risoluzione della console.",
     "ゲームの3Dをグラフィックカードで、任意の解像度とテクスチャパック付きで描画します。オフのときはCPUで本体と同じ解像度で描画します。"],
    ["Internal resolution", "Resolução interna", "Resolución interna", "Résolution interne", "Interne Auflösung", "Risoluzione interna", "内部解像度"],
    ["of the 3D", "do 3D", "del 3D", "de la 3D", "des 3D", "del 3D", "3Dの解像度"],
    ["How many times the console's resolution the 3D is drawn at. Past what the window shows, the extra pixels smooth the edges, at a cost to the GPU that grows fast.",
     "Quantas vezes a resolução do console o 3D é desenhado. Além do que a janela mostra, os pixels extras suavizam as bordas, com um custo para a GPU que cresce rápido.",
     "Cuántas veces la resolución de la consola se dibuja el 3D. Más allá de lo que muestra la ventana, los píxeles extra suavizan los bordes, con un coste para la GPU que crece rápido.",
     "Combien de fois la résolution de la console la 3D est dessinée. Au-delà de ce que montre la fenêtre, les pixels en plus lissent les bords, pour un coût GPU qui augmente vite.",
     "Wie viele Male die Auflösung der Konsole das 3D gezeichnet wird. Über das hinaus, was das Fenster zeigt, glätten die zusätzlichen Pixel die Kanten, auf Kosten der GPU, die schnell wachsen.",
     "Quante volte la risoluzione della console viene disegnato il 3D. Oltre ciò che mostra la finestra, i pixel in più ammorbidiscono i bordi, con un costo per la GPU che cresce in fretta.",
     "3Dを本体の何倍の解像度で描画するか。ウィンドウに表示される以上の分は輪郭をなめらかにしますが、GPUの負荷は急に増えます。"],
    ["3D effect", "Efeito 3D", "Efecto 3D", "Effet 3D", "3D-Effekt", "Effetto 3D", "3D効果"],
    ["after the next game", "a partir do próximo jogo", "desde el siguiente juego", "dès le prochain jeu", "ab dem nächsten Spiel", "dal prossimo gioco", "次のゲームから反映"],
    ["The top screen in 3D, for games that draw it: red and cyan for glasses of those colors, side by side for 3D TVs and headsets, alternate rows for passive 3D monitors.",
     "A tela de cima em 3D, nos jogos que a desenham assim: vermelho e ciano para óculos dessas cores, lado a lado para TVs 3D e headsets, linhas alternadas para monitores 3D passivos.",
     "La pantalla superior en 3D, en los juegos que la dibujan: rojo y cian para gafas de esos colores, lado a lado para televisores 3D y cascos, líneas alternas para monitores 3D pasivos.",
     "L’écran du haut en 3D, pour les jeux qui la dessinent : rouge et cyan pour les lunettes de ces couleurs, côte à côte pour les TV 3D et casques, lignes alternées pour les moniteurs 3D passifs.",
     "Der obere Bildschirm in 3D, bei Spielen, die es zeichnen: Rot-Cyan für Brillen in diesen Farben, nebeneinander für 3D-Fernseher und Headsets, abwechselnde Zeilen für passive 3D-Monitore.",
     "Lo schermo superiore in 3D, nei giochi che lo disegnano: rosso e ciano per occhiali di quei colori, affiancato per TV 3D e visori, righe alternate per monitor 3D passivi.",
     "3D対応ゲームの上画面を立体表示します。赤青はその色のメガネ用、サイドバイサイドは3Dテレビやヘッドセット用、ライン交互はパッシブ3Dモニター用です。"],
    ["Depth", "Profundidade", "Profundidad", "Profondeur", "Tiefe", "Profondità", "奥行き"],
    ["the console's 3D slider", "o controle de 3D do console", "el control 3D de la consola", "le curseur 3D de la console", "der 3D-Regler der Konsole", "il cursore 3D della console", "本体の3Dボリューム"],
    ["How deep games draw the 3D.", "O quanto os jogos aprofundam o 3D.", "Cuánta profundidad dan los juegos al 3D.", "La profondeur que les jeux donnent à la 3D.", "Wie tief Spiele das 3D zeichnen.", "Quanta profondità i giochi danno al 3D.", "ゲームが描く3Dの奥行き。"],
    ["Swap eyes", "Trocar os olhos", "Intercambiar los ojos", "Inverser les yeux", "Augen tauschen", "Scambia gli occhi", "左右の目を入れ替え"],
    ["the layout shortcuts still switch screens", "os atalhos de layout ainda trocam as telas", "los atajos de disposición siguen cambiando pantallas", "les raccourcis de disposition changent toujours d’écran", "die Anordnungskürzel wechseln weiter Bildschirme", "le scorciatoie di disposizione cambiano ancora schermo", "レイアウトのショートカットは画面切り替えのまま"],
    ["Each eye gets the other's picture, for viewing cross-eyed or glasses worn the other way round.",
     "Cada olho recebe a imagem do outro, para ver com os olhos cruzados ou com óculos usados ao contrário.",
     "Cada ojo recibe la imagen del otro, para ver con los ojos cruzados o con gafas puestas al revés.",
     "Chaque œil reçoit l’image de l’autre, pour la vision croisée ou des lunettes portées à l’envers.",
     "Jedes Auge bekommt das Bild des anderen, für Kreuzblick oder verkehrt herum getragene Brillen.",
     "Ogni occhio riceve l’immagine dell’altro, per la visione incrociata o occhiali indossati al contrario.",
     "左右の目の画像を入れ替えます。交差法や逆向きにかけたメガネ用です。"],
    // Textures
    ["Texture pack", "Pacote de texturas", "Paquete de texturas", "Pack de textures", "Texturpaket", "Pacchetto di texture", "テクスチャパック"],
    ["Use custom textures", "Usar texturas personalizadas", "Usar texturas personalizadas", "Utiliser les textures personnalisées", "Eigene Texturen verwenden", "Usa texture personalizzate", "カスタムテクスチャを使う"],
    ["F5 switches it while playing", "F5 alterna durante o jogo", "F5 lo cambia mientras juegas", "F5 le bascule en jeu", "F5 schaltet es beim Spielen um", "F5 lo cambia durante il gioco", "プレイ中はF5で切り替え"],
    ["needs the 3D on the GPU", "precisa do 3D na GPU", "necesita el 3D en la GPU", "nécessite la 3D sur le GPU", "braucht das 3D auf der GPU", "richiede il 3D sulla GPU", "3DのGPU描画が必要"],
    ["Draws the texture pack in the textures folder in place of the game's own textures. Only PNG pictures are read. The pictures load in the background, so the game's texture may show for a moment the first time.",
     "Desenha o pacote de texturas da pasta textures no lugar das texturas do jogo. Só imagens PNG são lidas. As imagens carregam em segundo plano, então a textura do jogo pode aparecer por um instante na primeira vez.",
     "Dibuja el paquete de texturas de la carpeta textures en lugar de las texturas del juego. Solo se leen imágenes PNG. Las imágenes se cargan en segundo plano, así que la textura del juego puede verse un momento la primera vez.",
     "Dessine le pack de textures du dossier textures à la place des textures du jeu. Seules les images PNG sont lues. Les images se chargent en arrière-plan, la texture du jeu peut donc apparaître un instant la première fois.",
     "Zeichnet das Texturpaket im Ordner textures anstelle der Texturen des Spiels. Nur PNG-Bilder werden gelesen. Die Bilder laden im Hintergrund, daher kann beim ersten Mal kurz die Textur des Spiels zu sehen sein.",
     "Disegna il pacchetto di texture della cartella textures al posto delle texture del gioco. Vengono lette solo immagini PNG. Le immagini si caricano in background, quindi la prima volta la texture del gioco può apparire per un istante.",
     "texturesフォルダーのテクスチャパックをゲームのテクスチャの代わりに描画します。読み込むのはPNG画像のみです。画像はバックグラウンドで読み込まれるため、初回は一瞬ゲームのテクスチャが見えることがあります。"],
    ["Dump", "Dump", "Volcado", "Extraction", "Dump", "Dump", "ダンプ"],
    ["Dump textures", "Fazer dump das texturas", "Volcar texturas", "Extraire les textures", "Texturen dumpen", "Esegui il dump delle texture", "テクスチャをダンプ"],
    ["saved while you play", "salvas enquanto você joga", "se guardan mientras juegas", "enregistrées pendant le jeu", "beim Spielen gespeichert", "salvate mentre giochi", "プレイ中に保存"],
    ["Saves each texture the game draws, once, as a PNG, to start a texture pack from. New textures cost a moment each, so leave it off while just playing.",
     "Salva cada textura que o jogo desenha, uma vez, como PNG, para começar um pacote de texturas. Cada textura nova custa um instante, então deixe desligado quando for só jogar.",
     "Guarda cada textura que dibuja el juego, una vez, como PNG, para empezar un paquete de texturas. Cada textura nueva cuesta un instante, así que déjalo desactivado si solo vas a jugar.",
     "Enregistre une fois chaque texture que le jeu dessine, en PNG, pour commencer un pack de textures. Chaque nouvelle texture coûte un instant, laissez donc ceci désactivé pour simplement jouer.",
     "Speichert jede Textur, die das Spiel zeichnet, einmal als PNG, um ein Texturpaket anzufangen. Jede neue Textur kostet einen Moment, lass es also aus, wenn du nur spielst.",
     "Salva una volta ogni texture disegnata dal gioco, come PNG, per iniziare un pacchetto di texture. Ogni nuova texture costa un istante, quindi lascialo disattivato se giochi e basta.",
     "パック作成用に、ゲームが描く各テクスチャを1回ずつPNGで保存します。新しいテクスチャごとに一瞬止まるので、普通に遊ぶときはオフにしてください。"],
    ["Dump size", "Tamanho do dump", "Tamaño del volcado", "Taille d’extraction", "Dump-Größe", "Dimensione del dump", "ダンプのサイズ"],
    ["times the texture's own", "vezes o da textura", "veces el de la textura", "fois celle de la texture", "mal die der Textur", "volte quella della texture", "テクスチャの何倍か"],
    ["Saves the dumped pictures larger, each pixel repeated, as a canvas to paint the higher-resolution version on.",
     "Salva as imagens do dump maiores, cada pixel repetido, como uma tela para pintar a versão em alta resolução.",
     "Guarda las imágenes volcadas más grandes, cada píxel repetido, como lienzo para pintar la versión de mayor resolución.",
     "Enregistre les images extraites en plus grand, chaque pixel répété, comme toile pour peindre la version haute résolution.",
     "Speichert die gedumpten Bilder größer, jedes Pixel wiederholt, als Leinwand für die höher aufgelöste Version.",
     "Salva le immagini del dump più grandi, ogni pixel ripetuto, come tela su cui dipingere la versione ad alta risoluzione.",
     "ダンプ画像をピクセルを繰り返して大きく保存し、高解像度版を描くための下地にします。"],
    ["Open the textures folder", "Abrir a pasta de texturas", "Abrir la carpeta de texturas", "Ouvrir le dossier des textures", "Texturordner öffnen", "Apri la cartella delle texture", "テクスチャフォルダーを開く"],
    ["Open the dump folder", "Abrir a pasta do dump", "Abrir la carpeta de volcado", "Ouvrir le dossier d’extraction", "Dump-Ordner öffnen", "Apri la cartella del dump", "ダンプフォルダーを開く"],
    // System
    ["Console", "Console", "Consola", "Console", "Konsole", "Console", "本体"],
    ["The console's system language, which the game picks its text and files by.", "O idioma de sistema do console, pelo qual o jogo escolhe seus textos e arquivos.", "El idioma del sistema de la consola, con el que el juego elige sus textos y archivos.", "La langue système de la console, d’après laquelle le jeu choisit ses textes et fichiers.", "Die Systemsprache der Konsole, nach der das Spiel seine Texte und Dateien wählt.", "La lingua di sistema della console, in base alla quale il gioco sceglie testi e file.", "本体のシステム言語。ゲームはこれに合わせて文章とファイルを選びます。"],
    ["Game code", "Código do jogo", "Código del juego", "Code du jeu", "Spielcode", "Codice del gioco", "ゲームのコード"],
    ["Recompiled runs the game's code compiled for this PC, at full speed; whatever it doesn't cover still runs in the interpreter. Interpreter only is slower, for comparing when something looks wrong.",
     "Recompilado executa o código do jogo compilado para este PC, em velocidade total; o que ele não cobre ainda roda no interpretador. Só o interpretador é mais lento, para comparar quando algo parece errado.",
     "Recompilado ejecuta el código del juego compilado para este PC, a toda velocidad; lo que no cubre sigue ejecutándose en el intérprete. Solo intérprete es más lento, para comparar cuando algo se ve mal.",
     "Recompilé exécute le code du jeu compilé pour ce PC, à pleine vitesse ; ce qu’il ne couvre pas passe encore par l’interpréteur. Interpréteur seul est plus lent, pour comparer quand quelque chose semble faux.",
     "Rekompiliert führt den für diesen PC kompilierten Code des Spiels mit voller Geschwindigkeit aus; was er nicht abdeckt, läuft weiter im Interpreter. Nur Interpreter ist langsamer, zum Vergleichen, wenn etwas falsch aussieht.",
     "Ricompilato esegue il codice del gioco compilato per questo PC, a piena velocità; ciò che non copre gira ancora nell’interprete. Solo interprete è più lento, per confrontare quando qualcosa sembra sbagliato.",
     "「再コンパイル」はこのPC用にコンパイルされたゲームのコードを全速で実行し、対応していない部分はインタープリターで動かします。「インタープリターのみ」は遅く、表示がおかしいときの比較用です。"],
    ["Recompiled", "Recompilado", "Recompilado", "Recompilé", "Rekompiliert", "Ricompilato", "再コンパイル"],
    ["Interpreter only", "Só o interpretador", "Solo intérprete", "Interpréteur seul", "Nur Interpreter", "Solo interprete", "インタープリターのみ"],
    ["Fast forward limit", "Limite do avanço rápido", "Límite del avance rápido", "Limite de l’avance rapide", "Grenze beim Vorspulen", "Limite dell’avanti veloce", "早送りの上限"],
    ["a shortcut toggles it", "um atalho liga e desliga", "un atajo lo activa", "un raccourci l’active", "ein Kürzel schaltet es", "una scorciatoia lo attiva", "ショートカットで切り替え"],
    ["Maximum speed relative to normal play. 200% is twice as fast. Click to type a percentage or drag to adjust. The sound plays sped up by the same amount at its normal pitch. Tab or R3 toggle it by default (Settings > Shortcuts).",
     "Velocidade máxima em relação ao jogo normal. 200% é duas vezes mais rápido. Clique para digitar uma porcentagem ou arraste para ajustar. O som toca acelerado na mesma medida, com o tom normal. Tab ou R3 ligam e desligam por padrão (Configurações > Atalhos).",
     "Velocidad máxima respecto al juego normal. 200% es el doble de rápido. Haz clic para escribir un porcentaje o arrastra para ajustarlo. El sonido se acelera lo mismo con su tono normal. Tab o R3 lo activan por defecto (Ajustes > Atajos).",
     "Vitesse maximale par rapport au jeu normal. 200 % est deux fois plus rapide. Cliquez pour taper un pourcentage ou faites glisser pour ajuster. Le son est accéléré d’autant, à sa hauteur normale. Tab ou R3 l’activent par défaut (Paramètres > Raccourcis).",
     "Höchstgeschwindigkeit im Verhältnis zum normalen Spiel. 200 % ist doppelt so schnell. Klicken, um einen Prozentwert einzugeben, oder ziehen, um ihn zu ändern. Der Ton läuft genauso schneller, in normaler Tonhöhe. Tab oder R3 schalten es standardmäßig (Einstellungen > Tastenkürzel).",
     "Velocità massima rispetto al gioco normale. 200% è il doppio. Fai clic per digitare una percentuale o trascina per regolarla. L’audio accelera della stessa misura, con l’intonazione normale. Tab o R3 lo attivano di default (Impostazioni > Scorciatoie).",
     "通常プレイに対する最高速度。200%で2倍速です。クリックして数値を入力するか、ドラッグして調整します。音も同じだけ速くなり、音程はそのままです。初期設定ではTabまたはR3で切り替えます（設定 > ショートカット）。"],
    ["Cameras and microphone", "Câmeras e microfone", "Cámaras y micrófono", "Caméras et micro", "Kameras und Mikrofon", "Fotocamere e microfono", "カメラとマイク"],
    ["Cameras", "Câmeras", "Cámaras", "Caméras", "Kameras", "Fotocamere", "カメラ"],
    ["What the console's cameras see. The computer's camera turns on only while a game takes pictures.", "O que as câmeras do console veem. A câmera do computador só liga enquanto um jogo tira fotos.", "Lo que ven las cámaras de la consola. La cámara del ordenador solo se enciende mientras un juego toma fotos.", "Ce que voient les caméras de la console. La caméra de l’ordinateur ne s’allume que lorsqu’un jeu prend des photos.", "Was die Kameras der Konsole sehen. Die Kamera des Computers geht nur an, während ein Spiel Bilder macht.", "Cosa vedono le fotocamere della console. La fotocamera del computer si accende solo mentre un gioco scatta foto.", "本体のカメラに映るもの。コンピューターのカメラはゲームが撮影している間だけオンになります。"],
    ["Picture", "Imagem", "Imagen", "Image", "Bild", "Immagine", "画像"],
    ["none", "nenhuma", "ninguna", "aucune", "keins", "nessuna", "なし"],
    ["The picture the cameras see, a QR code's say.", "A imagem que as câmeras veem, a de um QR code, por exemplo.", "La imagen que ven las cámaras, la de un código QR por ejemplo.", "L’image que voient les caméras, celle d’un QR code par exemple.", "Das Bild, das die Kameras sehen, zum Beispiel ein QR-Code.", "L’immagine che vedono le fotocamere, ad esempio un codice QR.", "カメラに映る画像（QRコードなど）。"],
    ["Choose…", "Escolher…", "Elegir…", "Choisir…", "Auswählen…", "Scegli…", "選択…"],
    ["Microphone", "Microfone", "Micrófono", "Micro", "Mikrofon", "Microfono", "マイク"],
    ["M blows into it", "M sopra nele", "M sopla en él", "M souffle dedans", "M pustet hinein", "M ci soffia dentro", "Mで息を吹く"],
    ["What the console's microphone hears. Holding M blows into it either way, for games that ask you to.", "O que o microfone do console ouve. Segurar M sopra nele de qualquer forma, para jogos que pedem isso.", "Lo que oye el micrófono de la consola. Mantener M sopla en él igualmente, para los juegos que lo piden.", "Ce qu’entend le micro de la console. Maintenir M souffle dedans dans tous les cas, pour les jeux qui le demandent.", "Was das Mikrofon der Konsole hört. M gedrückt halten pustet in jedem Fall hinein, für Spiele, die das verlangen.", "Cosa sente il microfono della console. Tenere premuto M ci soffia dentro in ogni caso, per i giochi che lo chiedono.", "本体のマイクが拾う音。どちらの場合も、Mを押し続けると息を吹きかけたことになります（求めるゲーム用）。"],
    ["Swap confirm and cancel", "Trocar botões de confirmar e cancelar", "Intercambiar aceptar y cancelar", "Inverser valider et annuler", "Bestätigen und Abbrechen tauschen", "Scambia conferma e annulla", "決定とキャンセルを入れ替える"],
    ["Which button confirms in these menus. Off: A confirms and B cancels, as on a Nintendo controller. On: the other way round, for a PlayStation controller where X should confirm and O cancel. The game's buttons don't change.", "Qual botão confirma nestes menus. Desligado: A confirma e B cancela, como num controle da Nintendo. Ligado: o contrário, para um controle de PlayStation em que X deve confirmar e O cancelar. Os botões do jogo não mudam.", "Qué botón acepta en estos menús. Desactivado: A acepta y B cancela, como en un mando de Nintendo. Activado: al revés, para un mando de PlayStation en el que X deba aceptar y O cancelar. Los botones del juego no cambian.", "Quel bouton valide dans ces menus. Désactivé : A valide et B annule, comme sur une manette Nintendo. Activé : l'inverse, pour une manette PlayStation où X doit valider et O annuler. Les boutons du jeu ne changent pas.", "Welche Taste in diesen Menüs bestätigt. Aus: A bestätigt und B bricht ab, wie bei einem Nintendo-Controller. An: umgekehrt, für einen PlayStation-Controller, bei dem X bestätigen und O abbrechen soll. Die Tasten des Spiels ändern sich nicht.", "Quale pulsante conferma in questi menu. Disattivato: A conferma e B annulla, come su un controller Nintendo. Attivato: al contrario, per un controller PlayStation in cui X deve confermare e O annullare. I pulsanti del gioco non cambiano.", "このメニューで決定に使うボタンです。オフ：任天堂のコントローラーと同じく、Aで決定、Bでキャンセル。オン：逆になります。PlayStationのコントローラーで×を決定、○をキャンセルにしたい場合に使います。ゲーム中のボタンは変わりません。"],
    ["CPU clock", "Clock da CPU", "Reloj de la CPU", "Horloge du CPU", "CPU-Takt", "Clock della CPU", "CPUクロック"],
    ["an overclock", "um overclock", "un overclock", "un overclock", "eine Übertaktung", "un overclock", "オーバークロック"],
    ["Lets the console's CPU do more between two refreshes, like Citra's clock setting: games that slow down where there's a lot going on (battles, busy places, a higher frame rate) keep their speed. Only the recompiled code runs faster. Higher costs your PC more, and a game that times itself by how much its CPU gets done could act up; 100% is the console's.",
     "Deixa a CPU do console fazer mais entre duas atualizações, como a opção de clock do Citra: jogos que ficam lentos quando há muita coisa acontecendo (batalhas, lugares movimentados, taxa de quadros maior) mantêm a velocidade. Só o código recompilado roda mais rápido. Mais alto exige mais do seu PC, e um jogo que se cronometra pelo trabalho da CPU pode se comportar mal; 100% é o do console.",
     "Deja que la CPU de la consola haga más entre dos refrescos, como el ajuste de reloj de Citra: los juegos que se ralentizan cuando pasan muchas cosas (batallas, lugares concurridos, más fotogramas por segundo) mantienen su velocidad. Solo el código recompilado va más rápido. Más alto exige más a tu PC, y un juego que se cronometra por el trabajo de su CPU podría fallar; 100% es el de la consola.",
     "Laisse le CPU de la console en faire plus entre deux rafraîchissements, comme le réglage d’horloge de Citra : les jeux qui ralentissent quand il se passe beaucoup de choses (combats, lieux chargés, fréquence d’images plus haute) gardent leur vitesse. Seul le code recompilé va plus vite. Plus haut demande plus à votre PC, et un jeu qui se cadence sur le travail de son CPU pourrait mal se comporter ; 100 % est celui de la console.",
     "Lässt die CPU der Konsole zwischen zwei Bildwechseln mehr tun, wie Citras Takteinstellung: Spiele, die bei viel Betrieb langsamer werden (Kämpfe, belebte Orte, höhere Bildrate), halten ihr Tempo. Nur der rekompilierte Code läuft schneller. Höher kostet deinen PC mehr, und ein Spiel, das sich nach der Arbeit seiner CPU taktet, könnte sich seltsam verhalten; 100 % ist der der Konsole.",
     "Lascia che la CPU della console faccia di più tra due aggiornamenti, come l’impostazione del clock di Citra: i giochi che rallentano quando succedono molte cose (battaglie, luoghi affollati, più fotogrammi al secondo) mantengono la velocità. Solo il codice ricompilato va più veloce. Più alto chiede di più al tuo PC, e un gioco che si cronometra sul lavoro della sua CPU potrebbe comportarsi male; 100% è quello della console.",
     "Citraのクロック設定のように、本体のCPUが2回の更新の間により多く処理できるようにします。処理が多い場面（戦闘、混み合った場所、高いフレームレート）で遅くなるゲームも速度を保てます。速くなるのは再コンパイルされたコードだけです。高くするほどPCの負荷が増え、CPUの処理量で時間を計るゲームは誤動作することがあります。100%が本体と同じです。"],
    // Sound
    ["Volume", "Volume", "Volumen", "Volume", "Lautstärke", "Volume", "音量"],
    ["How loud the game is.", "O volume do jogo.", "El volumen del juego.", "Le volume du jeu.", "Wie laut das Spiel ist.", "Il volume del gioco.", "ゲームの音量。"],
    ["Mute", "Mudo", "Silenciar", "Muet", "Stumm", "Muto", "ミュート"],
    ["No sound at all.", "Nenhum som.", "Sin ningún sonido.", "Aucun son.", "Gar kein Ton.", "Nessun suono.", "音を出しません。"],
    // Controls
    ["Right stick also presses the D-pad", "Analógico direito também aciona o direcional", "La palanca derecha también acciona la cruceta", "Le stick droit actionne aussi la croix", "Rechter Stick betätigt auch das Steuerkreuz", "Lo stick destro aziona anche la croce", "右スティックで十字ボタンも操作"],
    ["Maps the right stick to the D-pad for this game.", "Mapeia o analógico direito para o direcional neste jogo.", "Asigna la palanca derecha a la cruceta en este juego.", "Associe le stick droit à la croix pour ce jeu.", "Ordnet den rechten Stick in diesem Spiel dem Steuerkreuz zu.", "Associa lo stick destro alla croce in questo gioco.", "このゲームで右スティックを十字ボタンに割り当てます。"],
    ["Invert horizontal D-pad mapping", "Inverter mapeamento horizontal do direcional", "Invertir el eje horizontal de la cruceta", "Inverser le mappage horizontal de la croix", "Horizontale Steuerkreuz-Zuordnung umkehren", "Inverti la mappatura orizzontale della croce", "十字ボタンの左右の割り当てを反転"],
    ["Invert vertical D-pad mapping", "Inverter mapeamento vertical do direcional", "Invertir el eje vertical de la cruceta", "Inverser le mappage vertical de la croix", "Vertikale Steuerkreuz-Zuordnung umkehren", "Inverti la mappatura verticale della croce", "十字ボタンの上下の割り当てを反転"],
    ["Test: hold a key or button", "Teste: segure uma tecla ou botão", "Prueba: mantén una tecla o botón", "Test : maintenez une touche ou un bouton", "Test: eine Taste oder einen Knopf halten", "Prova: tieni premuto un tasto o un pulsante", "テスト：キーかボタンを押し続ける"],
    ["nothing", "nada", "nada", "rien", "nichts", "niente", "なし"],
    ["Held now: {now}", "Segurando agora: {now}", "Pulsado ahora: {now}", "Maintenu : {now}", "Jetzt gehalten: {now}", "Premuto ora: {now}", "押しているもの：{now}"],
    ["Keyboard", "Teclado", "Teclado", "Clavier", "Tastatur", "Tastiera", "キーボード"],
    ["Controller", "Controle", "Mando", "Manette", "Controller", "Controller", "コントローラー"],
    ["press a key…", "pressione uma tecla…", "pulsa una tecla…", "appuyez sur une touche…", "Taste drücken…", "premi un tasto…", "キーを押して…"],
    ["press a button…", "pressione um botão…", "pulsa un botón…", "appuyez sur un bouton…", "Knopf drücken…", "premi un pulsante…", "ボタンを押して…"],
    ["Button {n}", "Botão {n}", "Botón {n}", "Bouton {n}", "Knopf {n}", "Pulsante {n}", "ボタン {n}"],
    ["Default keys", "Teclas padrão", "Teclas por defecto", "Touches par défaut", "Standardtasten", "Tasti predefiniti", "キーを初期設定に戻す"],
    ["Default controller", "Controle padrão", "Mando por defecto", "Manette par défaut", "Standard-Controller", "Controller predefinito", "コントローラーを初期設定に戻す"],
    ["The circle pad is the left stick, and Home opens the menu. Drag with the right mouse button to tilt the console, for games that use the motion sensors.",
     "O circle pad é o analógico esquerdo, e Home abre o menu. Arraste com o botão direito do mouse para inclinar o console, nos jogos que usam os sensores de movimento.",
     "El circle pad es el stick izquierdo, y Home abre el menú. Arrastra con el botón derecho del ratón para inclinar la consola, en los juegos que usan los sensores de movimiento.",
     "Le pad circulaire est le stick gauche, et Home ouvre le menu. Glissez avec le bouton droit de la souris pour incliner la console, pour les jeux qui utilisent les capteurs de mouvement.",
     "Das Schiebepad ist der linke Stick, und Home öffnet das Menü. Mit der rechten Maustaste ziehen neigt die Konsole, für Spiele mit Bewegungssensoren.",
     "Il circle pad è lo stick sinistro, e Home apre il menu. Trascina con il tasto destro del mouse per inclinare la console, nei giochi che usano i sensori di movimento.",
     "スライドパッドは左スティック、Homeでメニューが開きます。モーションセンサーを使うゲームでは、マウスの右ボタンでドラッグすると本体を傾けられます。"],
    ["Click a key or button, then press the one to use for it. Esc cancels.", "Clique numa tecla ou botão e pressione o que deve ser usado. Esc cancela.", "Haz clic en una tecla o botón y pulsa el que quieras usar. Esc cancela.", "Cliquez sur une touche ou un bouton, puis appuyez sur celui à utiliser. Échap annule.", "Klicke auf eine Taste oder einen Knopf und drücke dann den gewünschten. Esc bricht ab.", "Fai clic su un tasto o pulsante, poi premi quello da usare. Esc annulla.", "キーかボタンをクリックし、割り当てるものを押します。Escでキャンセル。"],
    ["Start", "Start", "Start", "Start", "Start", "Start", "スタート"],
    ["Select", "Select", "Select", "Select", "Select", "Select", "セレクト"],
    ["D-pad up", "Direcional cima", "Cruceta arriba", "Croix haut", "Steuerkreuz oben", "Croce su", "十字ボタン上"],
    ["D-pad down", "Direcional baixo", "Cruceta abajo", "Croix bas", "Steuerkreuz unten", "Croce giù", "十字ボタン下"],
    ["D-pad left", "Direcional esquerda", "Cruceta izquierda", "Croix gauche", "Steuerkreuz links", "Croce sinistra", "十字ボタン左"],
    ["D-pad right", "Direcional direita", "Cruceta derecha", "Croix droite", "Steuerkreuz rechts", "Croce destra", "十字ボタン右"],
    ["Circle pad up", "Circle pad cima", "Circle pad arriba", "Pad circulaire haut", "Schiebepad oben", "Circle pad su", "スライドパッド上"],
    ["Circle pad down", "Circle pad baixo", "Circle pad abajo", "Pad circulaire bas", "Schiebepad unten", "Circle pad giù", "スライドパッド下"],
    ["Circle pad left", "Circle pad esquerda", "Circle pad izquierda", "Pad circulaire gauche", "Schiebepad links", "Circle pad sinistra", "スライドパッド左"],
    ["Circle pad right", "Circle pad direita", "Circle pad derecha", "Pad circulaire droite", "Schiebepad rechts", "Circle pad destra", "スライドパッド右"],
    ["C-stick up", "C-stick cima", "C-stick arriba", "Stick C haut", "C-Stick oben", "C-stick su", "Cスティック上"],
    ["C-stick down", "C-stick baixo", "C-stick abajo", "Stick C bas", "C-Stick unten", "C-stick giù", "Cスティック下"],
    ["C-stick left", "C-stick esquerda", "C-stick izquierda", "Stick C gauche", "C-Stick links", "C-stick sinistra", "Cスティック左"],
    ["C-stick right", "C-stick direita", "C-stick derecha", "Stick C droite", "C-Stick rechts", "C-stick destra", "Cスティック右"],
    // Shortcuts
    ["unbound", "sem atalho", "sin asignar", "non assigné", "nicht belegt", "non assegnato", "未設定"],
    ["Unbind the key", "Remover a tecla", "Quitar la tecla", "Retirer la touche", "Taste entfernen", "Rimuovi il tasto", "キーを解除"],
    ["press 1 or 2 buttons…", "pressione 1 ou 2 botões…", "pulsa 1 o 2 botones…", "appuyez sur 1 ou 2 boutons…", "1 oder 2 Knöpfe drücken…", "premi 1 o 2 pulsanti…", "ボタンを1つか2つ押して…"],
    ["Unbind the controller", "Remover o controle", "Quitar el mando", "Retirer la manette", "Controller entfernen", "Rimuovi il controller", "コントローラーを解除"],
    ["Default shortcuts", "Atalhos padrão", "Atajos por defecto", "Raccourcis par défaut", "Standardkürzel", "Scorciatoie predefinite", "ショートカットを初期設定に戻す"],
    ["For a controller combination, hold the buttons together, then let go: it takes the first two. A key or combination another shortcut had moves to this one. Buttons held for a combination don't reach the game while it's held.",
     "Para uma combinação no controle, segure os botões juntos e solte: valem os dois primeiros. Uma tecla ou combinação que outro atalho tinha passa para este. Os botões de uma combinação não chegam ao jogo enquanto ela está segurada.",
     "Para una combinación de mando, mantén los botones a la vez y suéltalos: cuenta con los dos primeros. Una tecla o combinación que tenía otro atajo pasa a este. Los botones de una combinación no llegan al juego mientras se mantienen.",
     "Pour une combinaison à la manette, maintenez les boutons ensemble puis relâchez : les deux premiers comptent. Une touche ou combinaison d’un autre raccourci passe à celui-ci. Les boutons d’une combinaison n’atteignent pas le jeu tant qu’elle est maintenue.",
     "Für eine Controller-Kombination die Knöpfe zusammen halten und loslassen: Die ersten zwei zählen. Eine Taste oder Kombination eines anderen Kürzels wechselt zu diesem. Knöpfe einer gehaltenen Kombination erreichen das Spiel nicht.",
     "Per una combinazione del controller, tieni premuti i pulsanti insieme e rilasciali: contano i primi due. Un tasto o una combinazione di un’altra scorciatoia passa a questa. I pulsanti di una combinazione non arrivano al gioco finché è tenuta premuta.",
     "コントローラーの組み合わせは、ボタンを同時に押してから離します（最初の2つが使われます）。ほかのショートカットに割り当て済みのキーや組み合わせはこちらに移ります。組み合わせを押している間、そのボタンはゲームに届きません。"],
    ["Click a key or a controller cell, then press the key, or the one or two buttons (L2 + R2, L3 + R3…). × unbinds it. Esc cancels.",
     "Clique numa célula de teclado ou de controle e pressione a tecla, ou o botão ou os dois botões (L2 + R2, L3 + R3…). × remove. Esc cancela.",
     "Haz clic en una celda de teclado o de mando y pulsa la tecla, o uno o dos botones (L2 + R2, L3 + R3…). × la quita. Esc cancela.",
     "Cliquez sur une case clavier ou manette, puis appuyez sur la touche, ou sur un ou deux boutons (L2 + R2, L3 + R3…). × la retire. Échap annule.",
     "Klicke auf ein Tastatur- oder Controller-Feld und drücke die Taste oder einen oder zwei Knöpfe (L2 + R2, L3 + R3…). × entfernt sie. Esc bricht ab.",
     "Fai clic su una cella della tastiera o del controller, poi premi il tasto, o uno o due pulsanti (L2 + R2, L3 + R3…). × la rimuove. Esc annulla.",
     "キーボードかコントローラーの欄をクリックし、キー、または1つか2つのボタン（L2 + R2、L3 + R3など）を押します。×で解除、Escでキャンセル。"],
    // the cheats
    ["Enhancements", "Melhorias", "Mejoras", "Améliorations", "Verbesserungen", "Miglioramenti", "改善"],
    ["No cheats yet. Add one below, or put the cheat file Citra or Azahar has for this game in the cheats folder.",
     "Nenhum cheat ainda. Adicione um abaixo, ou coloque na pasta cheats o arquivo de cheats que o Citra ou o Azahar tem para este jogo.",
     "Aún no hay trucos. Añade uno abajo o pon en la carpeta cheats el archivo de trucos que Citra o Azahar tiene para este juego.",
     "Pas encore de codes. Ajoutez-en un ci-dessous, ou placez dans le dossier cheats le fichier de codes de Citra ou d’Azahar pour ce jeu.",
     "Noch keine Cheats. Füge unten einen hinzu oder lege die Cheat-Datei, die Citra oder Azahar für dieses Spiel hat, in den Ordner cheats.",
     "Ancora nessun trucco. Aggiungine uno qui sotto, o metti nella cartella cheats il file di trucchi che Citra o Azahar ha per questo gioco.",
     "まだチートはありません。下で追加するか、CitraやAzaharのこのゲーム用チートファイルをcheatsフォルダーに入れてください。"],
    ["Add a cheat", "Adicionar um cheat", "Añadir un truco", "Ajouter un code", "Cheat hinzufügen", "Aggiungi un trucco", "チートを追加"],
    ["Name", "Nome", "Nombre", "Nom", "Name", "Nome", "名前"],
    ["Add", "Adicionar", "Añadir", "Ajouter", "Hinzufügen", "Aggiungi", "追加"],
    ["Reload", "Recarregar", "Recargar", "Recharger", "Neu laden", "Ricarica", "再読み込み"],
    ["Read the cheats again from their file, after changing it.", "Lê os cheats do arquivo de novo, depois de alterá-lo.", "Vuelve a leer los trucos de su archivo, tras cambiarlo.", "Relit les codes depuis leur fichier, après l’avoir modifié.", "Liest die Cheats nach einer Änderung erneut aus ihrer Datei.", "Rilegge i trucchi dal loro file, dopo averlo modificato.", "ファイルを変更したあと、チートを読み込み直します。"],
    ["Open the cheats folder", "Abrir a pasta de cheats", "Abrir la carpeta de trucos", "Ouvrir le dossier des codes", "Cheat-Ordner öffnen", "Apri la cartella dei trucchi", "チートフォルダーを開く"],
    // what shows for a moment over the game
    ["{name} set to {shown}", "{name} definido como {shown}", "{name} asignado a {shown}", "{name} réglé sur {shown}", "{name} auf {shown} gesetzt", "{name} impostato su {shown}", "{name} を {shown} に設定"],
    ["Save slot {n}  ·  {when}", "Slot {n}  ·  {when}", "Ranura {n}  ·  {when}", "Emplacement {n}  ·  {when}", "Platz {n}  ·  {when}", "Slot {n}  ·  {when}", "スロット {n}  ·  {when}"],
    ["Custom textures off", "Texturas personalizadas desligadas", "Texturas personalizadas desactivadas", "Textures personnalisées désactivées", "Eigene Texturen aus", "Texture personalizzate disattivate", "カスタムテクスチャ オフ"],
    ["Custom textures on", "Texturas personalizadas ligadas", "Texturas personalizadas activadas", "Textures personnalisées activées", "Eigene Texturen an", "Texture personalizzate attivate", "カスタムテクスチャ オン"],
    ["Custom textures need the 3D drawn on the GPU", "Texturas personalizadas precisam do 3D desenhado na GPU", "Las texturas personalizadas necesitan el 3D dibujado en la GPU", "Les textures personnalisées nécessitent la 3D dessinée sur le GPU", "Eigene Texturen brauchen das 3D auf der GPU", "Le texture personalizzate richiedono il 3D disegnato sulla GPU", "カスタムテクスチャには3DのGPU描画が必要です"],
    ["Custom textures on, but there is no pack in the textures folder", "Texturas personalizadas ligadas, mas não há pacote na pasta textures", "Texturas personalizadas activadas, pero no hay paquete en la carpeta textures", "Textures personnalisées activées, mais il n’y a pas de pack dans le dossier textures", "Eigene Texturen an, aber im Ordner textures ist kein Paket", "Texture personalizzate attivate, ma non c’è nessun pacchetto nella cartella textures", "カスタムテクスチャ オン（texturesフォルダーにパックがありません）"],
    ["Saved to slot {n}", "Salvo no slot {n}", "Guardado en la ranura {n}", "Sauvegardé dans l’emplacement {n}", "In Platz {n} gespeichert", "Salvato nello slot {n}", "スロット {n} にセーブしました"],
    ["Loaded slot {n}", "Slot {n} carregado", "Ranura {n} cargada", "Emplacement {n} chargé", "Platz {n} geladen", "Slot {n} caricato", "スロット {n} をロードしました"],
    ["The state could not be saved, {error}", "Não foi possível salvar o estado: {error}", "No se pudo guardar el estado: {error}", "L’état n’a pas pu être sauvegardé : {error}", "Der Zustand konnte nicht gespeichert werden: {error}", "Impossibile salvare lo stato: {error}", "ステートをセーブできませんでした：{error}"],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_whole_and_once() {
        let mut seen = std::collections::HashSet::new();
        for row in TABLE {
            assert!(seen.insert(row[0]), "twice: {}", row[0]);
            for text in row {
                assert!(!text.is_empty(), "{row:?}");
            }
            // the {names} of a row are in each of its languages
            let names: Vec<&str> = row[0].split('{').skip(1).filter_map(|s| s.split('}').next()).collect();
            for text in row {
                for name in &names {
                    assert!(text.contains(&format!("{{{name}}}")), "{name} missing in {text}");
                }
            }
        }
    }

    #[test]
    fn languages_by_code() {
        assert_eq!(index("pt-BR"), Some(1));
        assert_eq!(index("ja_JP.UTF-8"), Some(6));
        assert_eq!(index("DE"), Some(4));
        assert_eq!(index("ko"), None);
        set("fr");
        assert_eq!(tr("Continue"), "Reprendre");
        assert_eq!(trf("Slot {n}", &[("n", "3")]), "Emplacement 3");
        assert_eq!(tr("not in the table"), "not in the table");
        set("en");
        assert_eq!(tr("Continue"), "Continue");
    }
}
