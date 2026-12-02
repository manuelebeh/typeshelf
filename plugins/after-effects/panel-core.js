/*
 * Typeshelf panel shared by every Typeshelf plugin (Photoshop, Illustrator, After Effects, InDesign, Figma).
 * Source of truth: plugins/shared/panel-core.js; `npm run plugins:sync` copies it
 * into each plugin folder, which must stay self-contained to be installed.
 *
 * The host adapter provides:
 *   name                      "Photoshop", "Illustrator"…
 *   call(method, path, body)  → Promise<parsed JSON>, rejects with an Error
 *   documentFonts()           → Promise<{ name, fonts: [{ name, installed, version? }] } | null>
 *                               version: of the font the document was made with, where the
 *                               application tells it
 *                               installed: true, false, or null when the host cannot tell
 *                               (Typeshelf then asks the operating system)
 *                               appLists: the app lists the font, but its list may be stale
 *                               (Photoshop keeps deactivated fonts); it then counts as
 *                               missing only if the system lacks it and Typeshelf holds it,
 *                               so fonts private to the app are not reported
 *   onDocumentChange(cb)      calls cb when a document is opened or brought forward
 *
 * and, optionally, what Typeshelf may ask of the application (the panel then polls for it):
 *   applyFont(psName)         → Promise<{ count } | { retry: true } | { error }>
 *                               retry: the application does not list the font yet
 *   selection()               → Promise<{ text, font, size, color, tracking, count } | { error }>
 *                               the selected text and the style of its first character, plus
 *                               any of leading, align, case, features, scaleX, scaleY, stroke,
 *                               shadow, approximate, frame, artboard and backdrop
 *                               (see "Local API" in plugins/README.md)
 * where error is "no_document", "no_selection" or a message.
 */
(function (root) {
  "use strict";

  // English texts are the keys. A language is picked from the system language; English is the fallback.
  var KEYS = ["Installed", "Missing", "Activated", "Not found", "Error", "To check", "Other version", "The document uses version {wanted}, this computer {found}", "{n} of another version", "{n} of another version (several)", "Connecting to Typeshelf…", "Typeshelf connected", "Typeshelf is not open", "No document open.", "This document uses no fonts.", "Document", "Activating…", "Typeshelf asks first: see its window.", "Activate {n} font", "Activate {n} fonts", "Nothing to activate", "Check again", "Activate automatically on open", "Look for missing ones on Google Fonts", "Duration", "Until Typeshelf quits", "Permanently", "Could not read the document: {error}", "{n} font activated", "{n} fonts activated", "{n} not found", "{n} not found (several)", "None of these fonts is in Typeshelf", "None of these fonts is in Typeshelf or on Google Fonts", "Typeshelf is not responding", "Typeshelf is not open or does not accept plugins.", "Error {status}", "Typeshelf does not recognise this plugin: install it again from Typeshelf.", "the application script failed", "Preview in Typeshelf", "Select some text first."];
  var TEXTS = {
    "fr": ["Installée", "Manquante", "Activée", "Introuvable", "Erreur", "À vérifier", "Autre version", "Le document utilise la version {wanted}, cet ordinateur la {found}", "{n} d'une autre version", "{n} d'une autre version", "Connexion à Typeshelf…", "Typeshelf connecté", "Typeshelf n'est pas ouvert", "Aucun document ouvert.", "Ce document n'utilise aucune police.", "Document", "Activation…", "Typeshelf demande d'abord : voyez sa fenêtre.", "Activer {n} police", "Activer {n} polices", "Rien à activer", "Revérifier", "Activer automatiquement à l'ouverture", "Chercher les absentes sur Google Fonts", "Durée", "Jusqu'à la fermeture de Typeshelf", "Durablement", "Lecture du document impossible : {error}", "{n} police activée", "{n} polices activées", "{n} introuvable", "{n} introuvables", "Aucune de ces polices n'est dans Typeshelf", "Aucune de ces polices n'est dans Typeshelf ni sur Google Fonts", "Typeshelf ne répond pas", "Typeshelf n'est pas ouvert ou n'accepte pas les plugins.", "Erreur {status}", "Typeshelf ne reconnaît pas ce plugin : réinstallez-le depuis Typeshelf.", "script de l'application en erreur", "Aperçu dans Typeshelf", "Sélectionnez d'abord du texte."],
    "de": ["Installiert", "Fehlt", "Aktiviert", "Nicht gefunden", "Fehler", "Zu prüfen", "Andere Version", "Das Dokument verwendet Version {wanted}, dieser Computer hat {found}", "{n} in einer anderen Version", "{n} in einer anderen Version", "Verbindung zu Typeshelf wird hergestellt …", "Typeshelf verbunden", "Typeshelf ist nicht geöffnet", "Kein Dokument geöffnet.", "Dieses Dokument verwendet keine Schriften.", "Dokument", "Wird aktiviert …", "Typeshelf fragt zuerst nach: siehe sein Fenster.", "{n} Schrift aktivieren", "{n} Schriften aktivieren", "Nichts zu aktivieren", "Erneut prüfen", "Beim Öffnen automatisch aktivieren", "Fehlende bei Google Fonts suchen", "Dauer", "Bis Typeshelf beendet wird", "Dauerhaft", "Das Dokument konnte nicht gelesen werden: {error}", "{n} Schrift aktiviert", "{n} Schriften aktiviert", "{n} nicht gefunden", "{n} nicht gefunden", "Keine dieser Schriften ist in Typeshelf", "Keine dieser Schriften ist in Typeshelf oder bei Google Fonts", "Typeshelf antwortet nicht", "Typeshelf ist nicht geöffnet oder akzeptiert keine Plugins.", "Fehler {status}", "Typeshelf erkennt dieses Plugin nicht: Installiere es erneut über Typeshelf.", "das Skript der Anwendung ist fehlgeschlagen", "Vorschau in Typeshelf", "Wähle zuerst Text aus."],
    "es": ["Instalada", "Falta", "Activada", "No encontrada", "Error", "Por revisar", "Otra versión", "El documento usa la versión {wanted}, este equipo tiene la {found}", "{n} de otra versión", "{n} de otra versión", "Conectando con Typeshelf…", "Typeshelf conectado", "Typeshelf no está abierto", "Ningún documento abierto.", "Este documento no usa ninguna fuente.", "Documento", "Activando…", "Typeshelf pregunta primero: mira su ventana.", "Activar {n} fuente", "Activar {n} fuentes", "Nada que activar", "Volver a comprobar", "Activar automáticamente al abrir", "Buscar las que faltan en Google Fonts", "Duración", "Hasta que se cierre Typeshelf", "Permanente", "No se pudo leer el documento: {error}", "{n} fuente activada", "{n} fuentes activadas", "{n} no encontrada", "{n} no encontradas", "Ninguna de estas fuentes está en Typeshelf", "Ninguna de estas fuentes está en Typeshelf ni en Google Fonts", "Typeshelf no responde", "Typeshelf no está abierto o no acepta plugins.", "Error {status}", "Typeshelf no reconoce este plugin: vuelve a instalarlo desde Typeshelf.", "falló el script de la aplicación", "Vista previa en Typeshelf", "Selecciona primero algo de texto."],
    "it": ["Installata", "Mancante", "Attivata", "Non trovata", "Errore", "Da controllare", "Altra versione", "Il documento usa la versione {wanted}, questo computer ha la {found}", "{n} di un'altra versione", "{n} di un'altra versione", "Connessione a Typeshelf…", "Typeshelf connesso", "Typeshelf non è aperto", "Nessun documento aperto.", "Questo documento non usa font.", "Documento", "Attivazione…", "Typeshelf chiede prima: guarda la sua finestra.", "Attiva {n} font", "Attiva {n} font", "Niente da attivare", "Ricontrolla", "Attiva automaticamente all'apertura", "Cerca quelle mancanti su Google Fonts", "Durata", "Fino alla chiusura di Typeshelf", "Permanente", "Impossibile leggere il documento: {error}", "{n} font attivato", "{n} font attivati", "{n} non trovato", "{n} non trovati", "Nessuno di questi font è in Typeshelf", "Nessuno di questi font è in Typeshelf o su Google Fonts", "Typeshelf non risponde", "Typeshelf non è aperto o non accetta plugin.", "Errore {status}", "Typeshelf non riconosce questo plugin: reinstallalo da Typeshelf.", "lo script dell'applicazione è fallito", "Anteprima in Typeshelf", "Seleziona prima del testo."],
    "nl": ["Geïnstalleerd", "Ontbreekt", "Geactiveerd", "Niet gevonden", "Fout", "Na te kijken", "Andere versie", "Het document gebruikt versie {wanted}, deze computer heeft {found}", "{n} van een andere versie", "{n} van een andere versie", "Verbinden met Typeshelf…", "Typeshelf verbonden", "Typeshelf is niet geopend", "Geen document geopend.", "Dit document gebruikt geen lettertypen.", "Document", "Activeren…", "Typeshelf vraagt eerst: zie het venster.", "{n} lettertype activeren", "{n} lettertypen activeren", "Niets te activeren", "Opnieuw controleren", "Automatisch activeren bij openen", "Ontbrekende zoeken op Google Fonts", "Duur", "Tot Typeshelf wordt afgesloten", "Permanent", "Kon het document niet lezen: {error}", "{n} lettertype geactiveerd", "{n} lettertypen geactiveerd", "{n} niet gevonden", "{n} niet gevonden", "Geen van deze lettertypen staat in Typeshelf", "Geen van deze lettertypen staat in Typeshelf of op Google Fonts", "Typeshelf reageert niet", "Typeshelf is niet geopend of accepteert geen plug-ins.", "Fout {status}", "Typeshelf herkent deze plug-in niet: installeer hem opnieuw vanuit Typeshelf.", "het script van de app is mislukt", "Voorvertoning in Typeshelf", "Selecteer eerst wat tekst."],
    "pl": ["Zainstalowana", "Brakuje", "Aktywowana", "Nie znaleziono", "Błąd", "Do sprawdzenia", "Inna wersja", "Dokument używa wersji {wanted}, ten komputer ma {found}", "Z innej wersji: {n}", "Z innej wersji: {n}", "Łączenie z Typeshelf…", "Typeshelf połączony", "Typeshelf nie jest otwarty", "Brak otwartego dokumentu.", "Ten dokument nie używa czcionek.", "Dokument", "Aktywowanie…", "Typeshelf najpierw pyta: zobacz jego okno.", "Aktywuj czcionki: {n}", "Aktywuj czcionki: {n}", "Nic do aktywowania", "Sprawdź ponownie", "Aktywuj automatycznie po otwarciu", "Szukaj brakujących w Google Fonts", "Czas trwania", "Do zamknięcia Typeshelf", "Na stałe", "Nie można odczytać dokumentu: {error}", "Aktywowano czcionki: {n}", "Aktywowano czcionki: {n}", "Nie znaleziono: {n}", "Nie znaleziono: {n}", "Żadna z tych czcionek nie jest w Typeshelf", "Żadna z tych czcionek nie jest w Typeshelf ani w Google Fonts", "Typeshelf nie odpowiada", "Typeshelf nie jest otwarty lub nie akceptuje wtyczek.", "Błąd {status}", "Typeshelf nie rozpoznaje tej wtyczki: zainstaluj ją ponownie z Typeshelf.", "skrypt aplikacji zakończył się błędem", "Podgląd w Typeshelf", "Najpierw zaznacz tekst."],
    "pt": ["Instalada", "Ausente", "Ativada", "Não encontrada", "Erro", "Para conferir", "Outra versão", "O documento usa a versão {wanted}, este computador tem a {found}", "{n} de outra versão", "{n} de outra versão", "Conectando ao Typeshelf…", "Typeshelf conectado", "O Typeshelf não está aberto", "Nenhum documento aberto.", "Este documento não usa fontes.", "Documento", "Ativando…", "O Typeshelf pergunta primeiro: veja a janela dele.", "Ativar {n} fonte", "Ativar {n} fontes", "Nada para ativar", "Conferir novamente", "Ativar automaticamente ao abrir", "Procurar as ausentes no Google Fonts", "Duração", "Até o Typeshelf ser fechado", "Permanente", "Não foi possível ler o documento: {error}", "{n} fonte ativada", "{n} fontes ativadas", "{n} não encontrada", "{n} não encontradas", "Nenhuma destas fontes está no Typeshelf", "Nenhuma destas fontes está no Typeshelf nem no Google Fonts", "O Typeshelf não está respondendo", "O Typeshelf não está aberto ou não aceita plugins.", "Erro {status}", "O Typeshelf não reconhece este plugin: instale-o novamente pelo Typeshelf.", "o script do aplicativo falhou", "Pré-visualizar no Typeshelf", "Selecione algum texto primeiro."],
    "tr": ["Yüklü", "Eksik", "Etkinleştirildi", "Bulunamadı", "Hata", "Kontrol edilecek", "Başka sürüm", "Belge {wanted} sürümünü kullanıyor, bu bilgisayarda {found} var", "Başka sürümden: {n}", "Başka sürümden: {n}", "Typeshelf'e bağlanılıyor…", "Typeshelf bağlı", "Typeshelf açık değil", "Açık belge yok.", "Bu belge hiçbir yazı tipi kullanmıyor.", "Belge", "Etkinleştiriliyor…", "Typeshelf önce soruyor: penceresine bakın.", "{n} yazı tipini etkinleştir", "{n} yazı tipini etkinleştir", "Etkinleştirilecek bir şey yok", "Yeniden denetle", "Açılışta otomatik etkinleştir", "Eksik olanları Google Fonts'ta ara", "Süre", "Typeshelf kapanana kadar", "Kalıcı olarak", "Belge okunamadı: {error}", "{n} yazı tipi etkinleştirildi", "{n} yazı tipi etkinleştirildi", "{n} bulunamadı", "{n} bulunamadı", "Bu yazı tiplerinden hiçbiri Typeshelf'te yok", "Bu yazı tiplerinden hiçbiri Typeshelf'te veya Google Fonts'ta yok", "Typeshelf yanıt vermiyor", "Typeshelf açık değil veya eklentileri kabul etmiyor.", "Hata {status}", "Typeshelf bu eklentiyi tanımıyor: Typeshelf'ten yeniden yükleyin.", "uygulama betiği başarısız oldu", "Typeshelf'te önizle", "Önce biraz metin seçin."],
    "ru": ["Установлен", "Отсутствует", "Активирован", "Не найден", "Ошибка", "Требует проверки", "Другая версия", "Документ использует версию {wanted}, на этом компьютере {found}", "Другой версии: {n}", "Другой версии: {n}", "Подключение к Typeshelf…", "Typeshelf подключён", "Typeshelf не открыт", "Нет открытого документа.", "Этот документ не использует шрифты.", "Документ", "Активация…", "Typeshelf сначала спрашивает: посмотрите его окно.", "Активировать шрифты: {n}", "Активировать шрифты: {n}", "Нечего активировать", "Проверить снова", "Активировать автоматически при открытии", "Искать недостающие в Google Fonts", "Срок", "До выхода из Typeshelf", "Постоянно", "Не удалось прочитать документ: {error}", "Активировано шрифтов: {n}", "Активировано шрифтов: {n}", "Не найдено: {n}", "Не найдено: {n}", "Ни один из этих шрифтов не найден в Typeshelf", "Ни один из этих шрифтов не найден ни в Typeshelf, ни в Google Fonts", "Typeshelf не отвечает", "Typeshelf не открыт или не принимает плагины.", "Ошибка {status}", "Typeshelf не распознаёт этот плагин: установите его заново из Typeshelf.", "сбой скрипта приложения", "Предпросмотр в Typeshelf", "Сначала выделите текст."],
    "uk": ["Встановлено", "Відсутній", "Активовано", "Не знайдено", "Помилка", "Потребує перевірки", "Інша версія", "Документ використовує версію {wanted}, на цьому комп'ютері {found}", "Іншої версії: {n}", "Іншої версії: {n}", "Підключення до Typeshelf…", "Typeshelf підключено", "Typeshelf не відкрито", "Немає відкритого документа.", "Цей документ не використовує шрифти.", "Документ", "Активація…", "Typeshelf спершу питає: подивіться його вікно.", "Активувати шрифти: {n}", "Активувати шрифти: {n}", "Нічого активувати", "Перевірити знову", "Активувати автоматично під час відкриття", "Шукати відсутні в Google Fonts", "Тривалість", "До виходу з Typeshelf", "Постійно", "Не вдалося прочитати документ: {error}", "Активовано шрифтів: {n}", "Активовано шрифтів: {n}", "Не знайдено: {n}", "Не знайдено: {n}", "Жодного з цих шрифтів немає в Typeshelf", "Жодного з цих шрифтів немає ні в Typeshelf, ні в Google Fonts", "Typeshelf не відповідає", "Typeshelf не відкрито або він не приймає плагіни.", "Помилка {status}", "Typeshelf не розпізнає цей плагін: встановіть його знову з Typeshelf.", "збій скрипта застосунку", "Попередній перегляд у Typeshelf", "Спершу виділіть текст."],
    "ja": ["インストール済み", "不足", "有効化済み", "見つかりません", "エラー", "要確認", "別のバージョン", "書類はバージョン {wanted} を使用していますが、このコンピュータにあるのは {found} です", "{n} 個が別のバージョン", "{n} 個が別のバージョン", "Typeshelf に接続中…", "Typeshelf に接続しました", "Typeshelf が開いていません", "開いている書類がありません。", "この書類はフォントを使用していません。", "書類", "有効化中…", "Typeshelf が先に確認します。そのウインドウを見てください。", "{n} 個のフォントを有効にする", "{n} 個のフォントを有効にする", "有効にするものはありません", "再確認", "開いたときに自動で有効にする", "不足分を Google Fonts で探す", "期間", "Typeshelf を終了するまで", "永続", "書類を読み取れませんでした：{error}", "{n} 個のフォントを有効にしました", "{n} 個のフォントを有効にしました", "{n} 個が見つかりません", "{n} 個が見つかりません", "これらのフォントはどれも Typeshelf にありません", "これらのフォントはどれも Typeshelf にも Google Fonts にもありません", "Typeshelf が応答しません", "Typeshelf が開いていないか、プラグインを受け付けていません。", "エラー {status}", "Typeshelf はこのプラグインを認識しません。Typeshelf から再インストールしてください。", "アプリのスクリプトが失敗しました", "Typeshelf でプレビュー", "先にテキストを選択してください。"],
    "ko": ["설치됨", "누락", "활성화됨", "찾을 수 없음", "오류", "확인 필요", "다른 버전", "문서는 버전 {wanted}을(를) 사용하지만 이 컴퓨터에는 {found}이(가) 있습니다", "{n}개는 다른 버전", "{n}개는 다른 버전", "Typeshelf에 연결 중…", "Typeshelf 연결됨", "Typeshelf가 열려 있지 않습니다", "열려 있는 문서가 없습니다.", "이 문서는 폰트를 사용하지 않습니다.", "문서", "활성화 중…", "Typeshelf가 먼저 묻습니다. 해당 창을 확인하세요.", "폰트 {n}개 활성화", "폰트 {n}개 활성화", "활성화할 항목 없음", "다시 확인", "열 때 자동으로 활성화", "누락된 항목을 Google Fonts에서 찾기", "기간", "Typeshelf를 종료할 때까지", "영구", "문서를 읽을 수 없습니다: {error}", "폰트 {n}개 활성화됨", "폰트 {n}개 활성화됨", "{n}개 찾을 수 없음", "{n}개 찾을 수 없음", "이 폰트들은 Typeshelf에 하나도 없습니다", "이 폰트들은 Typeshelf에도 Google Fonts에도 하나도 없습니다", "Typeshelf가 응답하지 않습니다", "Typeshelf가 열려 있지 않거나 플러그인을 받지 않습니다.", "오류 {status}", "Typeshelf가 이 플러그인을 인식하지 못합니다. Typeshelf에서 다시 설치하세요.", "앱 스크립트가 실패했습니다", "Typeshelf에서 미리보기", "먼저 텍스트를 선택하세요."],
    "zh-Hans": ["已安装", "缺失", "已启用", "未找到", "错误", "待检查", "其他版本", "文档使用版本 {wanted}，此电脑上是 {found}", "{n} 个为其他版本", "{n} 个为其他版本", "正在连接 Typeshelf…", "Typeshelf 已连接", "Typeshelf 未打开", "没有打开的文档。", "此文档没有使用任何字体。", "文档", "正在启用…", "Typeshelf 会先询问：请查看它的窗口。", "启用 {n} 个字体", "启用 {n} 个字体", "没有需要启用的", "重新检查", "打开时自动启用", "在 Google Fonts 上查找缺失的字体", "时长", "直到 Typeshelf 退出", "永久", "无法读取文档：{error}", "已启用 {n} 个字体", "已启用 {n} 个字体", "{n} 个未找到", "{n} 个未找到", "这些字体都不在 Typeshelf 中", "这些字体既不在 Typeshelf 中，也不在 Google Fonts 上", "Typeshelf 没有响应", "Typeshelf 未打开或不接受插件。", "错误 {status}", "Typeshelf 无法识别此插件：请从 Typeshelf 重新安装。", "应用的脚本失败", "在 Typeshelf 中预览", "请先选择一些文本。"],
    "zh-Hant": ["已安裝", "缺少", "已啟用", "找不到", "錯誤", "待檢查", "其他版本", "文件使用版本 {wanted}，這部電腦上是 {found}", "{n} 個為其他版本", "{n} 個為其他版本", "正在連線到 Typeshelf…", "Typeshelf 已連線", "Typeshelf 未開啟", "沒有開啟的文件。", "此文件沒有使用任何字體。", "文件", "正在啟用…", "Typeshelf 會先詢問：請查看它的視窗。", "啟用 {n} 個字體", "啟用 {n} 個字體", "沒有需要啟用的", "重新檢查", "開啟時自動啟用", "在 Google Fonts 上尋找缺少的字體", "時長", "直到 Typeshelf 結束", "永久", "無法讀取文件：{error}", "已啟用 {n} 個字體", "已啟用 {n} 個字體", "{n} 個找不到", "{n} 個找不到", "這些字體都不在 Typeshelf 中", "這些字體既不在 Typeshelf 中，也不在 Google Fonts 上", "Typeshelf 沒有回應", "Typeshelf 未開啟或不接受外掛程式。", "錯誤 {status}", "Typeshelf 無法辨識此外掛程式：請從 Typeshelf 重新安裝。", "App 的指令碼失敗", "在 Typeshelf 中預覽", "請先選取一些文字。"],
  };

  function pickLanguage() {
    var tag = ((typeof navigator !== "undefined" && navigator.language) || "en").toLowerCase().replace(/_/g, "-").split("-");
    var lang = tag[0];
    if (lang === "zh") return tag.slice(1).some(function (p) { return ["hant", "tw", "hk", "mo"].indexOf(p) >= 0; }) ? "zh-Hant" : "zh-Hans";
    if (lang === "pt") return "pt";
    return TEXTS[lang] ? lang : "en";
  }
  var LANGUAGE = pickLanguage();
  var TABLE = {};
  if (TEXTS[LANGUAGE]) for (var i = 0; i < KEYS.length; i++) TABLE[KEYS[i]] = TEXTS[LANGUAGE][i];

  function t(text, vars) {
    var out = TABLE[text] || text.replace(/ \(several\)$/, "");
    for (var k in vars || {}) out = out.split("{" + k + "}").join(String(vars[k]));
    return out;
  }

  var STATUS_TEXT = {
    installed: "Installed",
    missing: "Missing",
    activated: "Activated",
    google: "Google Fonts",
    unavailable: "Not found",
    error: "Error",
    other: "Other version",
    unknown: "To check",
  };

  var POLL_MS = 1000;
  var IDLE_MS = 5000; // while Typeshelf does not answer
  var APPLY_RETRY_MS = 750;
  var APPLY_RETRIES = 8;

  function messageOf(e) {
    return e && e.message ? e.message : String(e);
  }

  function create(host, container) {
    var prefs = loadPrefs();
    // results: what activating did; status: what Typeshelf says of each font of the document.
    var state = { connected: null, connectionError: "", doc: null, results: {}, status: {}, busy: false, message: "" };
    var checking = false;
    var can = [];
    if (host.applyFont) can.push("apply");
    if (host.selection) can.push("selection");
    var commands = Promise.resolve();
    var pollFailures = 0;

    function loadPrefs() {
      var p = { auto: true, google: true, scope: "temporary" };
      try {
        var saved = JSON.parse(localStorage.getItem("typeshelf-prefs") || "{}");
        if (typeof saved.auto === "boolean") p.auto = saved.auto;
        if (typeof saved.google === "boolean") p.google = saved.google;
        if (saved.scope === "persistent") p.scope = "persistent";
      } catch (e) {
        /* defaults */
      }
      return p;
    }

    function savePrefs() {
      try {
        localStorage.setItem("typeshelf-prefs", JSON.stringify(prefs));
      } catch (e) {
        /* storage unavailable */
      }
    }

    function esc(value) {
      return String(value).replace(/[&<>"']/g, function (c) {
        return "&#" + c.charCodeAt(0) + ";";
      });
    }

    /** Missing fonts, and those Typeshelf can put in the version the document uses. */
    function toActivate() {
      if (!state.doc) return [];
      return state.doc.fonts
        .filter(function (f) {
          var s = state.status[f.name];
          return f.installed === false || !!(s && s.otherVersion && s.canMatch);
        })
        .map(function (f) {
          return f.version ? { name: f.name, version: f.version } : { name: f.name };
        });
    }

    function otherVersion(font) {
      var r = state.results[font.name];
      var s = state.status[font.name];
      return !!((s && s.otherVersion) || (r && r.versionMismatch));
    }

    function statusOf(font) {
      var r = state.results[font.name];
      if (typeof font.installed !== "boolean") return "unknown";
      if (otherVersion(font)) return "other";
      if (font.installed) return r && r.status === "activated" ? (r.source === "google" ? "google" : "activated") : "installed";
      if (!r) return "missing";
      if (r.status === "error") return "error";
      if (r.status === "missing") return "unavailable";
      // Activated by Typeshelf but the app has not refreshed its font list yet.
      return r.source === "google" ? "google" : "activated";
    }

    function detailOf(font) {
      var r = state.results[font.name];
      if (r && r.message) return r.message;
      var s = state.status[font.name];
      if (!s || !s.otherVersion || !s.version) return "";
      var number = function (v) {
        return (String(v).match(/\d+(\.\d+)*/) || [""])[0];
      };
      return t("The document uses version {wanted}, this computer {found}", { wanted: number(font.version), found: number(s.version) });
    }

    function render() {
      var missing = toActivate();
      var fonts = state.doc ? state.doc.fonts.slice() : [];
      fonts.sort(function (a, b) {
        return Number(a.installed) - Number(b.installed) || a.name.localeCompare(b.name);
      });
      var connection =
        state.connected === null
          ? '<span class="dot"></span>' + t("Connecting to Typeshelf…")
          : state.connected
            ? '<span class="dot ok"></span>' + t("Typeshelf connected")
            : '<span class="dot off"></span>' + t("Typeshelf is not open");
      var list = !state.doc
        ? '<p class="muted">' + t("No document open.") + "</p>"
        : !fonts.length
          ? '<p class="muted">' + t("This document uses no fonts.") + "</p>"
          : '<ul class="fonts">' +
            fonts
              .map(function (f) {
                var s = statusOf(f);
                var detail = detailOf(f);
                var title = detail ? ' title="' + esc(detail) + '"' : "";
                return '<li><span class="name">' + esc(f.name) + '</span><span class="chip ' + s + '"' + title + ">" + t(STATUS_TEXT[s]) + "</span></li>";
              })
              .join("") +
            "</ul>";
      var activateOff = state.busy || !missing.length || !state.connected;
      // Plain <div> rows: UXP does not lay out a checkbox inside a flex <label>.
      var option = function (id, on, text) {
        return '<div class="opt"><input type="checkbox" id="' + id + '"' + (on ? " checked" : "") + " /><span>" + text + "</span></div>";
      };
      container.innerHTML =
        '<div class="connection">' + connection + "</div>" +
        (state.connected === false && state.connectionError ? '<p class="detail">' + esc(state.connectionError) + "</p>" : "") +
        (state.doc ? '<div class="doc"><span class="muted">' + t("Document") + "</span> " + esc(state.doc.name) + "</div>" : "") +
        list +
        (state.message ? '<p class="message">' + esc(state.message) + "</p>" : "") +
        '<div class="actions">' +
        '<button id="ts-activate" class="primary' + (activateOff ? ' is-disabled" disabled' : '"') + ">" +
        (state.busy ? t("Activating…") : missing.length ? t(missing.length > 1 ? "Activate {n} fonts" : "Activate {n} font", { n: missing.length }) : t("Nothing to activate")) +
        "</button>" +
        '<button id="ts-check"' + (state.busy ? ' class="is-disabled" disabled' : "") + ">" + t("Check again") + "</button>" +
        (host.selection ? '<button id="ts-preview"' + (state.connected ? "" : ' class="is-disabled" disabled') + ">" + t("Preview in Typeshelf") + "</button>" : "") +
        "</div>" +
        '<div class="options">' +
        option("ts-auto", prefs.auto, t("Activate automatically on open")) +
        option("ts-google", prefs.google, t("Look for missing ones on Google Fonts")) +
        '<div class="opt"><span>' + t("Duration") + '</span><select id="ts-scope">' +
        '<option value="temporary"' + (prefs.scope === "temporary" ? " selected" : "") + ">" + t("Until Typeshelf quits") + "</option>" +
        '<option value="persistent"' + (prefs.scope === "persistent" ? " selected" : "") + ">" + t("Permanently") + "</option>" +
        "</select></div>" +
        "</div>";
    }

    function ping() {
      return host.call("GET", "/v1/status").then(
        function () {
          state.connected = true;
          state.connectionError = "";
        },
        function (e) {
          state.connected = false;
          state.connectionError = messageOf(e);
        },
      );
    }

    function check(auto) {
      if (checking) return Promise.resolve();
      checking = true;
      return Promise.all([
        host.documentFonts().then(
          function (doc) {
            if (!state.doc || !doc || state.doc.name !== doc.name) state.results = {};
            if (!doc) state.status = {};
            state.doc = doc;
          },
          function (e) {
            state.doc = null;
            state.message = t("Could not read the document: {error}", { error: e.message });
          },
        ),
        ping(),
      ])
        .then(report)
        .then(function () {
        checking = false;
        render();
        if (auto && prefs.auto && state.connected && toActivate().some(function (f) {
          return !state.results[f.name];
        })) {
          return activate(true);
        }
      });
    }

    /**
     * Tells Typeshelf every font of the document, which it shows there, and learns which are of
     * another version. Fonts the host cannot judge are checked against the operating system.
     */
    function report() {
      var doc = state.doc;
      if (!doc || !doc.fonts.length || !state.connected) return;
      var fonts = doc.fonts.slice(0, 500).map(function (f) {
        var asked = { name: f.name, installed: typeof f.installed === "boolean" ? f.installed : null, appLists: !!f.appLists };
        if (f.version) asked.version = f.version;
        return asked;
      });
      return host.call("POST", "/v1/fonts/status", { document: doc.name, fonts: fonts }).then(
        function (res) {
          state.status = {};
          (res.results || []).forEach(function (r) {
            state.status[r.name] = r;
          });
          doc.fonts.forEach(function (f) {
            var r = state.status[f.name];
            if (r && typeof f.installed !== "boolean") f.installed = !!r.available || (!!f.appLists && !r.inLibrary);
          });
        },
        function () {
          state.status = {}; // unknown fonts stay "To check"
        },
      );
    }

    /** `auto`: the panel asks on its own as the document opens, not because the user clicked. */
    function activate(auto) {
      var fonts = toActivate();
      if (!fonts.length || state.busy) return Promise.resolve();
      state.busy = true;
      state.message = "";
      render();
      return host
        .call("POST", "/v1/fonts/activate", {
          fonts: fonts,
          document: state.doc.name,
          scope: prefs.scope,
          google: prefs.google,
          auto: !!auto,
        })
        .then(
          function (res) {
            if (res.asked) {
              // Typeshelf asks before turning anything on: its window lists the fonts.
              state.message = t("Typeshelf asks first: see its window.");
              return;
            }
            var results = res.results || [];
            results.forEach(function (r) {
              state.results[r.name] = r;
            });
            var done = results.filter(function (r) {
              return r.status === "activated" || r.status === "active" || r.status === "system";
            });
            var left = fonts.length - done.length;
            var other = done.filter(function (r) {
              return r.versionMismatch;
            }).length;
            var count = function (n, one, many) {
              return t(n > 1 ? many : one, { n: n });
            };
            state.message = done.length
              ? count(done.length, "{n} font activated", "{n} fonts activated") +
                (other ? ", " + count(other, "{n} of another version", "{n} of another version (several)") : "") +
                (left ? ", " + count(left, "{n} not found", "{n} not found (several)") : "") +
                "."
              : t(prefs.google ? "None of these fonts is in Typeshelf or on Google Fonts" : "None of these fonts is in Typeshelf") + ".";
          },
          function (e) {
            state.connected = false;
            state.message = e.message;
          },
        )
        .then(function () {
          state.busy = false;
          render();
          // Give the application a moment to notice the new fonts, then refresh the list.
          setTimeout(function () {
            check(false);
          }, 1500);
        });
    }

    function applyFont(name, retries) {
      return Promise.resolve()
        .then(function () {
          return host.applyFont(name);
        })
        .then(function (r) {
          if (r.error) return { ok: false, error: r.error };
          if (!r.retry) return { ok: true, count: r.count };
          // A font activated a moment ago may not be listed yet.
          if (retries <= 0) return { ok: false, error: "font_unavailable" };
          return new Promise(function (resolve) {
            setTimeout(resolve, APPLY_RETRY_MS);
          }).then(function () {
            return applyFont(name, retries - 1);
          });
        });
    }

    function readSelection() {
      return Promise.resolve()
        .then(function () {
          return host.selection();
        })
        .then(function (r) {
          return r.error ? { ok: false, error: r.error } : { ok: true, count: r.count, selection: r };
        });
    }

    /** Carries out one command from Typeshelf and reports how it went. */
    function run(command) {
      var report = function (outcome) {
        outcome.id = command.id;
        outcome.kind = command.kind;
        return host.call("POST", "/v1/bridge/result", outcome);
      };
      var work = command.kind === "apply" ? applyFont(command.font, APPLY_RETRIES) : readSelection();
      return work
        .then(report, function (e) {
          return report({ ok: false, error: messageOf(e) });
        })
        .then(
          function () {
            if (command.kind === "apply") check(false);
          },
          function () {
            /* Typeshelf quit meanwhile: nothing to report to */
          },
        );
    }

    function setConnected(connected) {
      if (state.connected === connected) return;
      state.connected = connected;
      render();
      // Fonts left "To check" can be judged now.
      if (connected) check(false);
    }

    /** Typeshelf cannot call the application: ask it what it wants, over and over. */
    function poll() {
      host
        .call("POST", "/v1/bridge/poll", { document: state.doc ? state.doc.name : null, can: can })
        .then(
          function (res) {
            pollFailures = 0;
            setConnected(true);
            (res.commands || []).forEach(function (command) {
              commands = commands.then(function () {
                return run(command);
              });
            });
            return POLL_MS;
          },
          function () {
            // One failure may only be a busy server: check before saying it is gone.
            if (++pollFailures !== 3) return pollFailures > 3 ? IDLE_MS : POLL_MS;
            var before = state.connected;
            return ping().then(function () {
              if (state.connected !== before) render();
              return IDLE_MS;
            });
          },
        )
        .then(function (delay) {
          setTimeout(poll, delay);
        });
    }

    /** The panel's button: shows the selected text in every font of the library. */
    function sendSelection() {
      state.message = "";
      readSelection()
        .then(function (outcome) {
          if (outcome.ok) return host.call("POST", "/v1/bridge/selection", { selection: outcome.selection });
          state.message =
            outcome.error === "no_selection" ? t("Select some text first.") : outcome.error === "no_document" ? t("No document open.") : outcome.error;
        })
        .catch(function (e) {
          state.message = messageOf(e);
        })
        .then(render);
    }

    container.addEventListener("click", function (e) {
      var id = e.target && e.target.id;
      if (id === "ts-activate") activate();
      else if (id === "ts-check") check(false);
      else if (id === "ts-preview") sendSelection();
    });
    container.addEventListener("change", function (e) {
      var t = e.target;
      if (t.id === "ts-auto") prefs.auto = !!t.checked;
      else if (t.id === "ts-google") prefs.google = !!t.checked;
      else if (t.id === "ts-scope") prefs.scope = t.value === "persistent" ? "persistent" : "temporary";
      else return;
      savePrefs();
    });

    var pending = null;
    host.onDocumentChange(function () {
      // Hosts fire several events in a row when a document opens.
      clearTimeout(pending);
      pending = setTimeout(function () {
        check(true);
      }, 400);
    });

    render();
    check(true);
    if (can.length) poll();
    return { check: check, activate: activate };
  }

  // UXP loads this file with require(); CEP with a <script> tag. With Node.js enabled, CEP
  // pages also see a global `module`, so the window export must not depend on its absence.
  create.t = t;
  if (typeof module !== "undefined" && module.exports) module.exports = create;
  if (root) root.TypeshelfPanel = create;
})(typeof window !== "undefined" ? window : this);
