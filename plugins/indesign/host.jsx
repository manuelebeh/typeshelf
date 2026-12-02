/*
 * ExtendScript side of the Typeshelf panel for InDesign and InCopy (the same DOM serves both).
 *
 * typeshelfDocumentFonts() returns the document name on the first line, then one line per font:
 * "1<TAB>PostScriptName" when InDesign has the font, "0<TAB>…" when it is missing or substituted,
 * "?<TAB>…" for anything else (Typeshelf then asks the operating system). A third column gives
 * the version, when InDesign knows it.
 *
 * InDesign lists every font of a document in Document.fonts, including the missing ones, with a
 * status (FontStatus): that is exactly what a panel needs, whatever the document was last saved with.
 */
function typeshelfDocumentFonts() {
  if (app.documents.length === 0) return "";
  var doc = app.activeDocument;
  var lines = [doc.name];
  var seen = {};
  var fonts = doc.fonts;
  for (var i = 0; i < fonts.length && i < 1000; i++) {
    try {
      var font = fonts[i];
      var name = font.postscriptName;
      if (!name || seen[name]) continue;
      seen[name] = true;
      var status = font.status;
      var flag = "?";
      if (status === FontStatus.INSTALLED) flag = "1";
      else if (status === FontStatus.NOT_AVAILABLE || status === FontStatus.SUBSTITUTED) flag = "0";
      var version = "";
      try {
        // A missing font only has what the document remembers of it, if anything.
        version = String(font.version || "").replace(/[\t\r\n]+/g, " ");
      } catch (e) {
        version = "";
      }
      lines.push(flag + "\t" + name + (version ? "\t" + version : ""));
    } catch (e) {
      /* unreadable font: skipped */
    }
  }
  return lines.join("\n");
}

/** Changes when another document is opened or brought forward, so the panel can check it. */
function typeshelfDocumentKey() {
  if (app.documents.length === 0) return "";
  var doc = app.activeDocument;
  return doc.id + "|" + doc.name;
}

/*
 * The selected text: what the Type tool highlights (Text, Word, Paragraph…), or the text of each
 * text frame selected with the Selection tool. An insertion point selects nothing.
 */
function typeshelfTextTargets() {
  var targets = [];
  var selected = app.selection;
  if (!selected) return targets;
  for (var i = 0; i < selected.length; i++) {
    try {
      var item = selected[i];
      var kind = item.constructor.name;
      if (kind === "TextFrame") item = item.texts[0];
      else if (kind === "InsertionPoint" || item.appliedFont === undefined) continue;
      if (item && item.contents && item.contents.length > 0) targets.push(item);
    } catch (e) {
      /* not a text */
    }
  }
  return targets;
}

/* "#rrggbb" from a colour, converted roughly from CMYK; "" for the others (tints, gradients, Lab). */
function typeshelfHex(color) {
  var rgb;
  try {
    var v = color.colorValue;
    var space = String(color.space);
    if (space === "RGB") rgb = [v[0], v[1], v[2]];
    else if (space === "CMYK") {
      var k = 1 - v[3] / 100;
      rgb = [255 * (1 - v[0] / 100) * k, 255 * (1 - v[1] / 100) * k, 255 * (1 - v[2] / 100) * k];
    } else return "";
  } catch (e) {
    return "";
  }
  var out = "#";
  for (var i = 0; i < 3; i++) out += (256 + Math.max(0, Math.min(255, Math.round(rgb[i])))).toString(16).slice(1);
  return out;
}

/* The OpenType settings Typeshelf can show. Each is read on its own: versions differ. */
function typeshelfFeatures(t) {
  var features = [];
  function when(read, feature) {
    try {
      if (read()) features.push(feature);
    } catch (e) {
      /* not in this version */
    }
  }
  var figures = "";
  try {
    figures = String(t.otfFigureStyle);
  } catch (e) {
    /* unknown */
  }
  when(function () { return t.ligatures === false; }, "liga 0");
  when(function () { return t.otfDiscretionaryLigature === true; }, "dlig");
  when(function () { return t.otfFraction === true; }, "frac");
  when(function () { return t.otfStylisticAlternate === true; }, "salt");
  when(function () { return figures.indexOf("OLDSTYLE") >= 0; }, "onum");
  when(function () { return figures.indexOf("TABULAR") === 0; }, "tnum");
  return features.join(",");
}

/* A number, or "" when the range mixes values (InDesign then answers with an enumeration). */
function typeshelfNumber(value) {
  return typeof value === "number" ? value : "";
}

/* "key<TAB>value" lines, values percent-encoded: the text may hold tabs and line breaks. */
function typeshelfSelection() {
  if (app.documents.length === 0) return "error\tno_document";
  var targets = typeshelfTextTargets();
  if (!targets.length) return "error\tno_selection";
  var t = targets[0];
  var lines = ["text\t" + encodeURIComponent(t.contents), "count\t" + targets.length];
  function add(key, read) {
    try {
      var value = read(t);
      if (value !== "" && value !== undefined && value !== null) lines.push(key + "\t" + encodeURIComponent(value));
    } catch (e) {
      /* unknown */
    }
  }
  add("font", function (r) {
    var font = r.appliedFont;
    // A range of several fonts answers with an enumeration, not a font.
    return font && font.postscriptName ? font.postscriptName : "";
  });
  add("size", function (r) {
    return typeshelfNumber(r.pointSize);
  });
  add("tracking", function (r) {
    return typeshelfNumber(r.tracking);
  });
  add("leading", function (r) {
    var leading = typeshelfNumber(r.leading);
    // Automatic leading is a percentage of the size (120% by default).
    return leading === "" && typeof r.pointSize === "number" ? r.pointSize * 1.2 : leading;
  });
  add("color", function (r) {
    return typeshelfHex(r.fillColor);
  });
  add("scaleX", function (r) {
    return typeof r.horizontalScale === "number" ? r.horizontalScale / 100 : "";
  });
  add("scaleY", function (r) {
    return typeof r.verticalScale === "number" ? r.verticalScale / 100 : "";
  });
  add("case", function (r) {
    if (r.capitalization === Capitalization.ALL_CAPS) return "upper";
    if (r.capitalization === Capitalization.SMALL_CAPS) return "smallCaps";
    if (r.capitalization === Capitalization.CAP_TO_SMALL_CAP) return "allSmallCaps";
    return "";
  });
  add("features", typeshelfFeatures);
  // InDesign centres strokes on the outline, like Illustrator: half of one shows beyond the letters.
  add("strokeColor", function (r) {
    return r.strokeWeight > 0 ? typeshelfHex(r.strokeColor) : "";
  });
  add("strokeWidth", function (r) {
    return r.strokeWeight > 0 ? r.strokeWeight / 2 : "";
  });
  add("align", function (r) {
    var j = r.paragraphs[0].justification;
    if (j === Justification.LEFT_ALIGN) return "left";
    if (j === Justification.CENTER_ALIGN) return "center";
    if (j === Justification.RIGHT_ALIGN) return "right";
    return typeof j === "number" || String(j).indexOf("JUSTIFIED") >= 0 ? "justify" : "";
  });
  add("approximate", function (r) {
    return typeof r.appliedFont !== "object" || typeof r.pointSize !== "number" ? "mixed" : "";
  });
  return lines.join("\n");
}

/* The font whose PostScript name is `name`, or null while the application does not know it (yet). */
function typeshelfFindFont(name) {
  var names = app.fonts.everyItem().postscriptName;
  for (var i = 0; i < names.length; i++) {
    if (names[i] === name) return app.fonts[i];
  }
  return null;
}

/* Applies a font, by PostScript name, to the selected text, as one step of the history. */
function typeshelfApplyFont(name) {
  if (app.documents.length === 0) return "error\tno_document";
  var targets = typeshelfTextTargets();
  if (!targets.length) return "error\tno_selection";
  var font = typeshelfFindFont(name);
  if (!font) return "retry\t1";
  var refused = false;
  function apply() {
    for (var i = 0; i < targets.length; i++) {
      targets[i].appliedFont = font;
      try {
        // A font that cannot be set leaves the previous one in place.
        if (targets[i].appliedFont.postscriptName !== name) refused = true;
      } catch (e) {
        refused = true;
      }
    }
  }
  try {
    app.doScript(apply, ScriptLanguage.JAVASCRIPT, [], UndoModes.ENTIRE_SCRIPT, "Typeshelf: apply font");
  } catch (e) {
    apply();
  }
  return refused ? "error\tfont_refused" : "count\t" + targets.length;
}
