/*
 * Typeshelf for Sketch.
 *
 * When a document opens (OpenDocument action), lists the fonts of its text layers and asks
 * Typeshelf, running on this computer, to activate the ones Sketch lacks: from the library, or
 * downloaded from Google Fonts. Plugins ▸ Typeshelf ▸ Activate Missing Fonts does the
 * same on demand.
 *
 * It also takes orders from Typeshelf: applying a font to the selected text layers, and
 * sending their text there (also Plugins ▸ Typeshelf ▸ Preview in Typeshelf). A plugin cannot
 * be called, so a loop started with Sketch asks Typeshelf what it wants every second.
 *
 * Sketch keeps the PostScript name of a missing font in the text, so names are read from each
 * run of text; NSFont then tells whether this Sketch session can use the font. Sketch has no
 * fetch(): requests go through NSURLSession, answered on the main queue, while a fiber keeps
 * the script alive.
 */
// Sketch preprocesses this file before running it and rejects an index starting with a call,
// as in `names[String(x)]`: keep such keys in a variable first. It also turns the property
// `.id` into `.var`: write `["id"]`.
var sketch = require("sketch");
var Settings = require("sketch/settings");
var UI = require("sketch/ui");

var BASE = "http://127.0.0.1:47391";
var DEFAULTS = { auto: true, google: true, persistent: false };
var POLL_MS = 1000;
var IDLE_MS = 5000; // while Typeshelf does not answer
var APPLY_RETRY_MS = 750;
var APPLY_RETRIES = 8;

function pref(key) {
  var value = Settings.settingForKey("typeshelf." + key);
  return typeof value === "boolean" ? value : DEFAULTS[key];
}

// English texts are the keys. A language is picked from the system language; English is the fallback.
var KEYS = ["Typeshelf is not open or does not accept plugins ({error})", "Error {status}", "No document open.", "All the fonts of the document are available.", "This document uses no fonts.", "Activating {n} font…", "Typeshelf asks first: see its window.", "Activating {n} fonts…", "{n} font activated.", "{n} fonts activated.", "no font activated.", "Not found: {names}", "Reopen the document to see them.", "Activate automatically when a document opens", "Look for missing ones on Google Fonts", "Keep them active after Typeshelf quits", "Typeshelf must be open to activate fonts.", "Cancel", "Select some text first."];
var TEXTS = {
  "fr": ["Typeshelf n'est pas ouvert ou n'accepte pas les plugins ({error})", "Erreur {status}", "Aucun document ouvert.", "Toutes les polices du document sont disponibles.", "Ce document n'utilise aucune police.", "Activation de {n} police…", "Typeshelf demande d'abord : voyez sa fenêtre.", "Activation de {n} polices…", "{n} police activée.", "{n} polices activées.", "aucune police activée.", "Introuvable : {names}", "Rouvrez le document pour les voir.", "Activer automatiquement à l'ouverture d'un document", "Chercher les absentes sur Google Fonts", "Les garder actives après la fermeture de Typeshelf", "Typeshelf doit être ouvert pour activer les polices.", "Annuler", "Sélectionnez d'abord du texte."],
  "de": ["Typeshelf ist nicht geöffnet oder akzeptiert keine Plugins ({error})", "Fehler {status}", "Kein Dokument geöffnet.", "Alle Schriften des Dokuments sind verfügbar.", "Dieses Dokument verwendet keine Schriften.", "{n} Schrift wird aktiviert …", "Typeshelf fragt zuerst nach: siehe sein Fenster.", "{n} Schriften werden aktiviert …", "{n} Schrift aktiviert.", "{n} Schriften aktiviert.", "keine Schrift aktiviert.", "Nicht gefunden: {names}", "Öffne das Dokument erneut, um sie zu sehen.", "Beim Öffnen eines Dokuments automatisch aktivieren", "Fehlende bei Google Fonts suchen", "Aktiv lassen, nachdem Typeshelf beendet wurde", "Typeshelf muss geöffnet sein, um Schriften zu aktivieren.", "Abbrechen", "Wähle zuerst Text aus."],
  "es": ["Typeshelf no está abierto o no acepta plugins ({error})", "Error {status}", "Ningún documento abierto.", "Todas las fuentes del documento están disponibles.", "Este documento no usa ninguna fuente.", "Activando {n} fuente…", "Typeshelf pregunta primero: mira su ventana.", "Activando {n} fuentes…", "{n} fuente activada.", "{n} fuentes activadas.", "ninguna fuente activada.", "No encontradas: {names}", "Vuelve a abrir el documento para verlas.", "Activar automáticamente al abrir un documento", "Buscar las que faltan en Google Fonts", "Mantenerlas activas después de cerrar Typeshelf", "Typeshelf debe estar abierto para activar fuentes.", "Cancelar", "Selecciona primero algo de texto."],
  "it": ["Typeshelf non è aperto o non accetta plugin ({error})", "Errore {status}", "Nessun documento aperto.", "Tutti i font del documento sono disponibili.", "Questo documento non usa font.", "Attivazione di {n} font…", "Typeshelf chiede prima: guarda la sua finestra.", "Attivazione di {n} font…", "{n} font attivato.", "{n} font attivati.", "nessun font attivato.", "Non trovati: {names}", "Riapri il documento per vederli.", "Attiva automaticamente all'apertura di un documento", "Cerca quelli mancanti su Google Fonts", "Mantienili attivi dopo la chiusura di Typeshelf", "Typeshelf deve essere aperto per attivare i font.", "Annulla", "Seleziona prima del testo."],
  "nl": ["Typeshelf is niet geopend of accepteert geen plug-ins ({error})", "Fout {status}", "Geen document geopend.", "Alle lettertypen van het document zijn beschikbaar.", "Dit document gebruikt geen lettertypen.", "{n} lettertype activeren…", "Typeshelf vraagt eerst: zie het venster.", "{n} lettertypen activeren…", "{n} lettertype geactiveerd.", "{n} lettertypen geactiveerd.", "geen lettertype geactiveerd.", "Niet gevonden: {names}", "Open het document opnieuw om ze te zien.", "Automatisch activeren bij het openen van een document", "Ontbrekende zoeken op Google Fonts", "Actief houden nadat Typeshelf is afgesloten", "Typeshelf moet geopend zijn om lettertypen te activeren.", "Annuleer", "Selecteer eerst wat tekst."],
  "pl": ["Typeshelf nie jest otwarty lub nie akceptuje wtyczek ({error})", "Błąd {status}", "Brak otwartego dokumentu.", "Wszystkie czcionki dokumentu są dostępne.", "Ten dokument nie używa czcionek.", "Aktywowanie czcionek: {n}…", "Typeshelf najpierw pyta: zobacz jego okno.", "Aktywowanie czcionek: {n}…", "Aktywowano czcionki: {n}.", "Aktywowano czcionki: {n}.", "nie aktywowano żadnej czcionki.", "Nie znaleziono: {names}", "Otwórz dokument ponownie, aby je zobaczyć.", "Aktywuj automatycznie po otwarciu dokumentu", "Szukaj brakujących w Google Fonts", "Zachowaj je aktywne po zamknięciu Typeshelf", "Typeshelf musi być otwarty, aby aktywować czcionki.", "Anuluj", "Najpierw zaznacz tekst."],
  "pt": ["O Typeshelf não está aberto ou não aceita plugins ({error})", "Erro {status}", "Nenhum documento aberto.", "Todas as fontes do documento estão disponíveis.", "Este documento não usa fontes.", "Ativando {n} fonte…", "O Typeshelf pergunta primeiro: veja a janela dele.", "Ativando {n} fontes…", "{n} fonte ativada.", "{n} fontes ativadas.", "nenhuma fonte ativada.", "Não encontradas: {names}", "Reabra o documento para vê-las.", "Ativar automaticamente ao abrir um documento", "Procurar as ausentes no Google Fonts", "Mantê-las ativas depois que o Typeshelf for fechado", "O Typeshelf precisa estar aberto para ativar fontes.", "Cancelar", "Selecione algum texto primeiro."],
  "tr": ["Typeshelf açık değil veya eklentileri kabul etmiyor ({error})", "Hata {status}", "Açık belge yok.", "Belgenin tüm yazı tipleri kullanılabilir.", "Bu belge hiçbir yazı tipi kullanmıyor.", "{n} yazı tipi etkinleştiriliyor…", "Typeshelf önce soruyor: penceresine bakın.", "{n} yazı tipi etkinleştiriliyor…", "{n} yazı tipi etkinleştirildi.", "{n} yazı tipi etkinleştirildi.", "hiçbir yazı tipi etkinleştirilmedi.", "Bulunamadı: {names}", "Görmek için belgeyi yeniden açın.", "Bir belge açıldığında otomatik etkinleştir", "Eksik olanları Google Fonts'ta ara", "Typeshelf kapandıktan sonra etkin tut", "Yazı tiplerini etkinleştirmek için Typeshelf açık olmalı.", "İptal", "Önce biraz metin seçin."],
  "ru": ["Typeshelf не открыт или не принимает плагины ({error})", "Ошибка {status}", "Нет открытого документа.", "Все шрифты документа доступны.", "Этот документ не использует шрифты.", "Активация шрифтов: {n}…", "Typeshelf сначала спрашивает: посмотрите его окно.", "Активация шрифтов: {n}…", "Активировано шрифтов: {n}.", "Активировано шрифтов: {n}.", "ни один шрифт не активирован.", "Не найдено: {names}", "Откройте документ заново, чтобы их увидеть.", "Активировать автоматически при открытии документа", "Искать недостающие в Google Fonts", "Оставлять их активными после выхода из Typeshelf", "Для активации шрифтов Typeshelf должен быть открыт.", "Отмена", "Сначала выделите текст."],
  "uk": ["Typeshelf не відкрито або він не приймає плагіни ({error})", "Помилка {status}", "Немає відкритого документа.", "Усі шрифти документа доступні.", "Цей документ не використовує шрифти.", "Активація шрифтів: {n}…", "Typeshelf спершу питає: подивіться його вікно.", "Активація шрифтів: {n}…", "Активовано шрифтів: {n}.", "Активовано шрифтів: {n}.", "жодного шрифту не активовано.", "Не знайдено: {names}", "Відкрийте документ знову, щоб їх побачити.", "Активувати автоматично під час відкриття документа", "Шукати відсутні в Google Fonts", "Залишати їх активними після виходу з Typeshelf", "Щоб активувати шрифти, Typeshelf має бути відкритий.", "Скасувати", "Спершу виділіть текст."],
  "ja": ["Typeshelf が開いていないか、プラグインを受け付けていません（{error}）", "エラー {status}", "開いている書類がありません。", "書類のフォントはすべて利用可能です。", "この書類はフォントを使用していません。", "{n} 個のフォントを有効化中…", "Typeshelf が先に確認します。そのウインドウを見てください。", "{n} 個のフォントを有効化中…", "{n} 個のフォントを有効にしました。", "{n} 個のフォントを有効にしました。", "有効にしたフォントはありません。", "見つかりません：{names}", "表示するには書類を開き直してください。", "書類を開いたときに自動で有効にする", "不足分を Google Fonts で探す", "Typeshelf を終了した後も有効にしておく", "フォントを有効にするには Typeshelf を開いておく必要があります。", "キャンセル", "先にテキストを選択してください。"],
  "ko": ["Typeshelf가 열려 있지 않거나 플러그인을 받지 않습니다({error})", "오류 {status}", "열려 있는 문서가 없습니다.", "문서의 모든 폰트를 사용할 수 있습니다.", "이 문서는 폰트를 사용하지 않습니다.", "폰트 {n}개 활성화 중…", "Typeshelf가 먼저 묻습니다. 해당 창을 확인하세요.", "폰트 {n}개 활성화 중…", "폰트 {n}개 활성화됨.", "폰트 {n}개 활성화됨.", "활성화된 폰트가 없습니다.", "찾을 수 없음: {names}", "보려면 문서를 다시 여세요.", "문서를 열 때 자동으로 활성화", "누락된 항목을 Google Fonts에서 찾기", "Typeshelf를 종료한 뒤에도 활성 상태 유지", "폰트를 활성화하려면 Typeshelf가 열려 있어야 합니다.", "취소", "먼저 텍스트를 선택하세요."],
  "zh-Hans": ["Typeshelf 未打开或不接受插件（{error}）", "错误 {status}", "没有打开的文档。", "文档的所有字体都可用。", "此文档没有使用任何字体。", "正在启用 {n} 个字体…", "Typeshelf 会先询问：请查看它的窗口。", "正在启用 {n} 个字体…", "已启用 {n} 个字体。", "已启用 {n} 个字体。", "没有启用任何字体。", "未找到：{names}", "请重新打开文档以查看它们。", "打开文档时自动启用", "在 Google Fonts 上查找缺失的字体", "Typeshelf 退出后仍保持启用", "必须打开 Typeshelf 才能启用字体。", "取消", "请先选择一些文本。"],
  "zh-Hant": ["Typeshelf 未開啟或不接受外掛程式（{error}）", "錯誤 {status}", "沒有開啟的文件。", "文件的所有字體都可用。", "此文件沒有使用任何字體。", "正在啟用 {n} 個字體…", "Typeshelf 會先詢問：請查看它的視窗。", "正在啟用 {n} 個字體…", "已啟用 {n} 個字體。", "已啟用 {n} 個字體。", "沒有啟用任何字體。", "找不到：{names}", "請重新開啟文件以查看它們。", "開啟文件時自動啟用", "在 Google Fonts 上尋找缺少的字體", "Typeshelf 結束後仍保持啟用", "必須開啟 Typeshelf 才能啟用字體。", "取消", "請先選取一些文字。"],
};

function pickLanguage() {
  var tag = String(NSLocale.preferredLanguages().firstObject() || "en").toLowerCase().replace(/_/g, "-").split("-");
  var lang = tag[0];
  if (lang === "zh") return tag.slice(1).some(function (p) { return ["hant", "tw", "hk", "mo"].indexOf(p) >= 0; }) ? "zh-Hant" : "zh-Hans";
  return TEXTS[lang] ? lang : "en";
}
var TABLE = {};
(function () {
  var lang = pickLanguage();
  if (TEXTS[lang]) KEYS.forEach(function (key, i) { TABLE[key] = TEXTS[lang][i]; });
})();

function t(text, vars) {
  var out = TABLE[text] || text;
  Object.keys(vars || {}).forEach(function (key) {
    out = out.split("{" + key + "}").join(String(vars[key]));
  });
  return out;
}

function say(text) {
  UI.message("Typeshelf: " + text);
}

/**
 * PostScript names of the fonts the document uses. When a font is neither installed nor
 * embedded in the file, Sketch draws its text with a system font and only its document data
 * remembers the name it was saved with (fontNames, not part of the documented API). Reading the
 * text runs is the fallback.
 */
function documentFonts(document) {
  var data = document.sketchObject.documentData().immutableModelObject();
  if (data.respondsToSelector(NSSelectorFromString("fontNames"))) {
    var stored = data.fontNames().allObjects();
    var list = [];
    for (var k = 0; k < stored.count(); k++) list.push(String(stored.objectAtIndex(k)));
    return list.sort();
  }
  var names = {};
  sketch.find("Text", document).forEach(function (layer) {
    var text = layer.sketchObject.attributedStringValue();
    var length = Number(text.length());
    if (!length) {
      var ps = layer.sketchObject.fontPostscriptName();
      var key = ps && String(ps);
      if (key) names[key] = true;
      return;
    }
    for (var i = 0; i < length; ) {
      var range = MOPointer.alloc().init();
      var font = text.attribute_atIndex_effectiveRange(NSFontAttributeName, i, range);
      var used = font && String(font.fontName());
      if (used) names[used] = true;
      var r = range.value();
      i = Number(r.location) + Math.max(Number(r.length), 1);
    }
  });
  return Object.keys(names).sort();
}

/** Whether this Sketch session can draw the font. */
function usable(name) {
  var font = NSFont.fontWithName_size(name, 12);
  return !!font && String(font.fontName()) === name;
}

function request(method, path, body, done, timeout) {
  var fiber = require("sketch/async").createFiber();
  var req = NSMutableURLRequest.requestWithURL(NSURL.URLWithString(BASE + path));
  req.setHTTPMethod(method);
  req.setTimeoutInterval(timeout || (method === "GET" ? 3 : 120)); // Google Fonts downloads can take a while
  req.setValue_forHTTPHeaderField("Sketch", "X-Typeshelf-Client");
  if (body) {
    req.setValue_forHTTPHeaderField("application/json", "Content-Type");
    req.setHTTPBody(NSString.stringWithString(JSON.stringify(body)).dataUsingEncoding(NSUTF8StringEncoding));
  }
  var session = NSURLSession.sessionWithConfiguration_delegate_delegateQueue(
    NSURLSessionConfiguration.ephemeralSessionConfiguration(),
    null,
    NSOperationQueue.mainQueue(),
  );
  var handler = __mocha__.createBlock_function("v32@?0@8@16@24", function (data, response, error) {
    var value = {};
    var failure = null;
    try {
      if (error) {
        failure = t("Typeshelf is not open or does not accept plugins ({error})", { error: error.localizedDescription() });
      } else {
        try {
          value = JSON.parse(String(NSString.alloc().initWithData_encoding(data, NSUTF8StringEncoding)));
        } catch (e) {
          /* empty body */
        }
        var status = Number(response.statusCode());
        if (status < 200 || status >= 300) failure = value.error || t("Error {status}", { status: status });
      }
      done(failure, value);
    } catch (e) {
      say(String(e));
    } finally {
      session.finishTasksAndInvalidate();
      fiber.cleanup();
    }
  });
  session.dataTaskWithRequest_completionHandler(req, handler).resume();
}

function check(document, manual) {
  if (!document) {
    if (manual) say(t("No document open."));
    return;
  }
  var names = documentFonts(document);
  var missing = names.filter(function (name) {
    return !usable(name);
  });
  var title = documentName(document);
  // Typeshelf shows the fonts of the document; activating comes after, so it adds to the list.
  var report = function (then) {
    if (!names.length) return then();
    var fonts = names.slice(0, 500).map(function (name) {
      return { name: name, installed: usable(name) };
    });
    request("POST", "/v1/fonts/status", { document: title, fonts: fonts }, then, 3);
  };
  if (!missing.length) {
    report(function () {});
    if (manual) say(names.length ? t("All the fonts of the document are available.") : t("This document uses no fonts."));
    return;
  }
  say(t(missing.length > 1 ? "Activating {n} fonts…" : "Activating {n} font…", { n: missing.length }));
  var body = { fonts: missing, document: title, scope: pref("persistent") ? "persistent" : "temporary", google: pref("google"), auto: !manual };
  var activate = function (done) {
    report(function () {
      request("POST", "/v1/fonts/activate", body, done);
    });
  };
  activate(function (error, res) {
    if (error) {
      say(error);
      return;
    }
    if (res.asked) {
      say(t("Typeshelf asks first: see its window."));
      return;
    }
    var activated = (res.results || [])
      .filter(function (r) {
        return r.status === "activated" || r.status === "active" || r.status === "system";
      })
      .map(function (r) {
        return r.name;
      });
    var left = missing.filter(function (name) {
      return activated.indexOf(name) < 0;
    });
    var text = activated.length ? t(activated.length > 1 ? "{n} fonts activated." : "{n} font activated.", { n: activated.length }) : t("no font activated.");
    if (left.length) text += " " + t("Not found: {names}", { names: left.join(", ") });
    var ready = activated.filter(usable).length > 0;
    if (ready && !reopen(document, "Typeshelf: " + text)) text += " " + t("Reopen the document to see them.");
    say(text);
  });
}

/**
 * Sketch keeps drawing a font that was missing when the document opened with its stand-in,
 * even once the font is active; reading the file again shows the real one. Closing a document
 * saves it in place, so only a document without unsaved changes is reopened, and at most once
 * a minute (the reopened document is checked again on opening).
 */
function reopen(document, message) {
  var native = document.sketchObject;
  var url = native.fileURL();
  if (!url || native.isDocumentEdited()) return false;
  var path = String(url.path());
  var guard = NSThread.mainThread().threadDictionary();
  var key = "typeshelf.reopened:" + path;
  var last = guard.objectForKey(key);
  if (last && Date.now() - Number(last) < 60000) return false;
  guard.setObject_forKey(String(Date.now()), key);
  native.close();
  sketch.Document.open(path, function () {
    UI.message(message);
  });
  return true;
}

/** The document in front; the first one open when Sketch itself is in the background. */
function frontDocument() {
  var native = NSDocumentController.sharedDocumentController().currentDocument() || NSApp.orderedDocuments().firstObject();
  return native ? sketch.fromNative(native) : null;
}

function documentName(document) {
  return document ? String(document.sketchObject.displayName()) : null;
}

/** The selected text layers, or why there are none. */
function selectedText() {
  var document = frontDocument();
  if (!document) return { error: "no_document" };
  var layers = document.selectedLayers.layers.filter(function (layer) {
    return layer.type === "Text" && layer.text.length > 0;
  });
  return layers.length ? { document: document, layers: layers } : { error: "no_selection" };
}

/** Neither the layer nor a group around it is hidden. */
function isShown(layer) {
  for (var item = layer; item && item.type !== "Page"; item = item.parent) {
    if (item.hidden) return false;
  }
  return true;
}

/** "#rrggbb" from Sketch's "#rrggbbaa". */
function hex(color) {
  return color ? String(color).slice(0, 7) : null;
}

function enabled(items) {
  return (items || []).filter(function (item) {
    return item.enabled !== false;
  });
}

// Core Text names features by (type, selector); these are the ones Typeshelf can show.
var FEATURES = { "37:1": "smcp", "38:1": "c2sc", "21:0": "onum", "21:1": "lnum", "6:0": "tnum", "6:1": "pnum", "1:3": "liga 0", "1:4": "dlig" };

function fontFeatures(font) {
  var settings = font.fontDescriptor().fontAttributes().objectForKey("NSCTFontFeatureSettingsAttribute");
  var features = [];
  for (var i = 0; settings && i < settings.count(); i++) {
    var setting = settings.objectAtIndex(i);
    var tag = setting.objectForKey("CTFeatureOpenTypeTag");
    if (tag) {
      var value = setting.objectForKey("CTFeatureOpenTypeValue");
      features.push(String(tag) + (value !== null && Number(value) === 0 ? " 0" : ""));
      continue;
    }
    var pair = Number(setting.objectForKey("CTFeatureTypeIdentifier")) + ":" + Number(setting.objectForKey("CTFeatureSelectorIdentifier"));
    var name = FEATURES[pair];
    if (name) features.push(name);
  }
  return features;
}

/** The outline, shadow and colour fill of a text layer; the other effects cannot be shown. */
function layerStyle(style) {
  var border = enabled(style.borders)[0];
  var shadow = enabled(style.shadows)[0];
  var fill = enabled(style.fills)[0];
  var out = { stroke: null, shadow: null, color: null, other: false };
  if (border) {
    if (border.position === "Inside" || border.fillType !== "Color") out.other = true;
    else out.stroke = { color: hex(border.color), width: border.position === "Outside" ? border.thickness : border.thickness / 2 };
  }
  if (shadow) out.shadow = { color: hex(shadow.color), x: shadow.x, y: shadow.y, blur: shadow.blur };
  if (fill) {
    if (fill.fillType === "Color") out.color = hex(fill.color);
    else out.other = true;
  }
  if (enabled(style.innerShadows).length || (style.blur && style.blur.enabled)) out.other = true;
  return out;
}

/** The artboard (or frame) holding the layer: its ancestor lying directly on the page. */
function artboardOf(layer) {
  var item = layer;
  while (item.parent && item.parent.type !== "Page") item = item.parent;
  return item["id"] === layer["id"] ? null : item;
}

/** The box of the layer, from the top left of its artboard; rotations of its groups are ignored. */
function frameOf(layer, artboard) {
  var x = layer.frame.x;
  var y = layer.frame.y;
  for (var parent = layer.parent; parent["id"] !== artboard["id"]; parent = parent.parent) {
    x += parent.frame.x;
    y += parent.frame.y;
  }
  var rotation = (layer.transform && layer.transform.rotation) || 0;
  return { x: x, y: y, width: layer.frame.width, height: layer.frame.height, rotation: rotation, wrap: !!layer.fixedWidth };
}

/** A PNG of the artboard without those layers, which are shown again. */
function pictureWithout(artboard, layers) {
  var scale = Math.min(2, 1600 / Math.max(artboard.frame.width, artboard.frame.height));
  var shown = layers.filter(function (layer) {
    return !layer.hidden;
  });
  try {
    shown.forEach(function (layer) {
      layer.hidden = true;
    });
    return sketch.export(artboard, { formats: "png", output: false, scales: String(scale) }).toString("base64");
  } finally {
    shown.forEach(function (layer) {
      layer.hidden = false;
    });
  }
}

/** The selected text and the style of its first character. */
function readSelection() {
  var found = selectedText();
  if (found.error) return { ok: false, error: found.error };
  // The preview is of a text one sees: of a hidden one only when all are.
  var layer = found.layers.filter(isShown)[0] || found.layers[0];
  var style = layer.style;
  var attributed = layer.sketchObject.attributedStringValue();
  var run = MOPointer.alloc().init();
  var first = attributed.attribute_atIndex_effectiveRange(NSFontAttributeName, 0, run);
  var selection = {
    text: String(layer.text),
    font: first ? String(first.fontName()) : null,
    size: style.fontSize || null,
    color: hex(style.textColor),
    // Sketch spaces letters in points, Typeshelf in thousandths of an em.
    tracking: style.kerning && style.fontSize ? (style.kerning / style.fontSize) * 1000 : 0,
    count: found.layers.length,
  };
  // A detail Sketch does not give must not keep the text from being previewed.
  try {
    var effects = layerStyle(style);
    var approximate = [];
    if (first && Number(run.value().length) < Number(attributed.length())) approximate.push("mixed");
    if (effects.other) approximate.push("effects");
    selection.leading = style.lineHeight || null;
    selection.align = style.alignment === "justified" ? "justify" : style.alignment || null;
    selection.case = style.textTransform === "uppercase" ? "upper" : null;
    selection.features = first ? fontFeatures(first) : [];
    selection.stroke = effects.stroke;
    selection.shadow = effects.shadow;
    if (effects.color) selection.color = effects.color;
    selection.approximate = approximate;
  } catch (e) {
    log("Typeshelf: " + e);
  }
  // Without its place or its picture, the text is still previewed.
  try {
    var artboard = artboardOf(layer);
    if (artboard) {
      selection.frame = frameOf(layer, artboard);
      selection.artboard = { width: artboard.frame.width, height: artboard.frame.height };
      selection.backdrop = { image: pictureWithout(artboard, found.layers) };
    }
  } catch (e) {
    log("Typeshelf: " + e);
  }
  return { ok: true, count: found.layers.length, selection: selection };
}

/** Whether the font has every letter of the text; spaces and emoji do not count. */
function covers(font, text) {
  var characters = font.coveredCharacterSet();
  return Array.from(String(text)).every(function (c) {
    var code = c.codePointAt(0);
    if (/\s/.test(c) || code < 32 || code > 0xffff || code === 0x200d || code === 0xfe0f) return true;
    return !!characters.longCharacterIsMember(code);
  });
}

/**
 * Changes the font of a whole layer, run of text by run: setFontPostscriptName would give all of
 * them the size of the first.
 */
function setFont(native, name) {
  var text = native.attributedStringValue();
  var length = Number(text.length());
  for (var i = 0; i < length; ) {
    var range = MOPointer.alloc().init();
    var old = text.attribute_atIndex_effectiveRange(NSFontAttributeName, i, range);
    var run = range.value();
    var end = Math.max(Number(run.location) + Number(run.length), i + 1);
    native.addAttribute_value_forRange(NSFontAttributeName, NSFont.fontWithName_size(name, old.pointSize()), NSMakeRange(i, end - i));
    i = end;
  }
}

/** Sets the font of whole layers; everything done at once is one undo step. */
function applyFont(name) {
  var found = selectedText();
  if (found.error) return { ok: false, error: found.error };
  if (!usable(name)) return { retry: true };
  var font = NSFont.fontWithName_size(name, 12);
  // Checked first: Sketch would draw the missing letters with another font.
  var refused = found.layers.some(function (layer) {
    return !covers(font, layer.text);
  });
  if (refused) return { ok: false, error: "font_refused" };
  // Names the entry of the Undo menu; Sketch records the history by itself.
  var history = found.document.sketchObject.historyMaker();
  if (history.respondsToSelector(NSSelectorFromString("registerHistoryMomentTitle:"))) history.registerHistoryMomentTitle("Typeshelf");
  found.layers.forEach(function (layer) {
    setFont(layer.sketchObject, name);
    layer.sketchObject.adjustFrameToFit();
  });
  return { ok: true, count: found.layers.length };
}

/** Carries out one command from Typeshelf, reports how it went, then calls `done`. */
function run(command, retries, done) {
  var outcome;
  try {
    outcome = command.kind === "apply" ? applyFont(command.font) : readSelection();
  } catch (e) {
    outcome = { ok: false, error: String(e) };
  }
  if (outcome.retry) {
    // A font activated a moment ago may not be listed yet.
    if (retries > 0) {
      setTimeout(function () {
        run(command, retries - 1, done);
      }, APPLY_RETRY_MS);
      return;
    }
    outcome = { ok: false, error: "font_unavailable" };
  }
  outcome["id"] = command["id"];
  outcome.kind = command.kind;
  try {
    request("POST", "/v1/bridge/result", outcome, function () {}, 3);
  } finally {
    done();
  }
}

/**
 * Commands run one at a time, in order: one waiting for its font must not be overtaken, and then
 * undone, by the next.
 */
function commandQueue() {
  var pending = [];
  var busy = false;
  function next() {
    if (busy || !pending.length) return;
    busy = true;
    run(pending.shift(), APPLY_RETRIES, function () {
      busy = false;
      next();
    });
  }
  return function (command) {
    pending.push(command);
    next();
  };
}

/**
 * Starts the loop that asks Typeshelf for commands, unless one is already running. Each plugin
 * run has its own JavaScript context: the thread dictionary is what they share.
 */
function startBridge() {
  var shared = NSThread.mainThread().threadDictionary();
  var last = shared.objectForKey("typeshelf.polled");
  if (last && Date.now() - Number(last) < 2 * IDLE_MS) return;
  var me = String(Date.now()) + String(Math.random());
  shared.setObject_forKey(me, "typeshelf.loop");
  coscript.setShouldKeepAround(true);
  var enqueue = commandQueue();

  function poll() {
    // A newer loop took over.
    if (String(shared.objectForKey("typeshelf.loop")) !== me) return;
    shared.setObject_forKey(String(Date.now()), "typeshelf.polled");
    var name = null;
    try {
      name = documentName(frontDocument());
    } catch (e) {
      /* closing */
    }
    request(
      "POST",
      "/v1/bridge/poll",
      { document: name, can: ["apply", "selection"] },
      function (error, res) {
        setTimeout(poll, error ? IDLE_MS : POLL_MS);
        if (!error) {
          (res.commands || []).forEach(enqueue);
        }
      },
      3,
    );
  }
  poll();
}

function onStartup() {
  startBridge();
}

function onPreview() {
  startBridge();
  var outcome = readSelection();
  if (!outcome.ok) {
    say(t(outcome.error === "no_document" ? "No document open." : "Select some text first."));
    return;
  }
  request("POST", "/v1/bridge/selection", { selection: outcome.selection }, function (error) {
    if (error) say(error);
  });
}

function onOpenDocument(context) {
  // Sketch only runs the startup action when it launches: a plugin just installed starts here.
  startBridge();
  if (!pref("auto")) return;
  var native = context.actionContext && context.actionContext.document;
  if (native) check(sketch.fromNative(native), false);
}

function onActivate() {
  startBridge();
  check(sketch.getSelectedDocument(), true);
}

function onSettings() {
  var options = [
    ["auto", t("Activate automatically when a document opens")],
    ["google", t("Look for missing ones on Google Fonts")],
    ["persistent", t("Keep them active after Typeshelf quits")],
  ];
  var view = NSView.alloc().initWithFrame(NSMakeRect(0, 0, 380, options.length * 24));
  var boxes = options.map(function (option, index) {
    var box = NSButton.checkboxWithTitle_target_action(option[1], null, null);
    box.setFrame(NSMakeRect(0, (options.length - 1 - index) * 24, 380, 20));
    box.setState(pref(option[0]) ? NSControlStateValueOn : NSControlStateValueOff);
    view.addSubview(box);
    return box;
  });
  var alert = NSAlert.alloc().init();
  alert.setMessageText("Typeshelf");
  alert.setInformativeText(t("Typeshelf must be open to activate fonts."));
  alert.addButtonWithTitle("OK");
  alert.addButtonWithTitle(t("Cancel"));
  alert.setAccessoryView(view);
  if (alert.runModal() !== NSAlertFirstButtonReturn) return;
  options.forEach(function (option, index) {
    Settings.setSettingForKey("typeshelf." + option[0], boxes[index].state() === NSControlStateValueOn);
  });
}
