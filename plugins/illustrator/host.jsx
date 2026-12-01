/*
 * ExtendScript side of the Typeshelf panel for Illustrator.
 * Returns the document name on the first line, then one line per font used:
 * "1<TAB>PostScriptName" when Illustrator renders it, "?<TAB>PostScriptName" otherwise, followed
 * by "<TAB>version" when the document's metadata records one (stFnt:versionString).
 *
 * Illustrator raises an error ('GFKU') when a script reads the font of text whose font is
 * missing, so the list comes mainly from the document's XMP metadata, where Illustrator
 * records every font used (xmpTPg:Fonts → stFnt:fontName) when it saves. Fonts of live text
 * that Illustrator can read are added, which covers text typed since the last save.
 *
 * Whether a font is installed cannot be asked to Illustrator either: when a document uses a
 * missing font, app.textFonts gains a placeholder with that name. Only fonts read from live
 * text are known to be present ("1"); the panel asks Typeshelf about the others ("?").
 */
function typeshelfDocumentFonts() {
  if (app.documents.length === 0) return "";
  var doc = app.activeDocument;
  var seen = {};
  var names = [];

  var rendered = {};

  function add(name) {
    if (name && !seen[name]) {
      seen[name] = true;
      names.push(name);
    }
  }

  var xmp = "";
  try {
    xmp = doc.XMPString;
  } catch (e) {
    /* no metadata */
  }
  // One list item per font: its name and version are read from the same one.
  var versions = {};
  var items = xmp.split("</rdf:li>");
  for (var n = 0; n < items.length; n++) {
    var named = /<stFnt:fontName>([^<]+)<\/stFnt:fontName>/.exec(items[n]);
    if (!named) continue;
    add(named[1]);
    var version = /<stFnt:versionString>([^<]+)<\/stFnt:versionString>/.exec(items[n]);
    if (version) versions[named[1]] = version[1].replace(/[\t\r\n]+/g, " ");
  }

  // One font per text frame is enough here: missing fonts are already in the metadata.
  var frames = doc.textFrames;
  for (var i = 0; i < frames.length && i < 2000; i++) {
    try {
      var name = frames[i].textRange.characterAttributes.textFont.name;
      rendered[name] = true;
      add(name);
    } catch (e) {
      /* missing or mixed font: covered by the metadata */
    }
  }

  var lines = [doc.name];
  for (var k = 0; k < names.length; k++) {
    var line = (rendered[names[k]] ? "1" : "?") + "\t" + names[k];
    lines.push(versions[names[k]] ? line + "\t" + versions[names[k]] : line);
  }
  return lines.join("\n");
}

/*
 * The selected text: the range highlighted with the Type tool, or the whole content of each
 * text object selected with the Selection tool. Empty ranges are left out.
 */
function typeshelfSelectedRanges() {
  var selected = app.activeDocument.selection;
  var ranges = [];
  if (!selected) return ranges;
  // A highlighted range is not an array, although it has a length.
  if (selected.typename === "TextRange") {
    if (selected.length > 0) ranges.push(selected);
    return ranges;
  }
  for (var i = 0; i < selected.length; i++) {
    if (selected[i].typename === "TextFrame" && selected[i].characters.length > 0) ranges.push(selected[i].textRange);
  }
  return ranges;
}

/* "#rrggbb" from a fill colour, converted roughly from CMYK and grey; "" for the others. */
function typeshelfHex(color) {
  var rgb;
  if (color.typename === "RGBColor") rgb = [color.red, color.green, color.blue];
  else if (color.typename === "CMYKColor") {
    var k = 1 - color.black / 100;
    rgb = [255 * (1 - color.cyan / 100) * k, 255 * (1 - color.magenta / 100) * k, 255 * (1 - color.yellow / 100) * k];
  } else if (color.typename === "GrayColor") {
    var level = 255 * (1 - color.gray / 100);
    rgb = [level, level, level];
  } else return "";
  var out = "#";
  for (var i = 0; i < 3; i++) out += (256 + Math.max(0, Math.min(255, Math.round(rgb[i])))).toString(16).slice(1);
  return out;
}

/* "key<TAB>value" lines, values percent-encoded: the text may hold tabs and line breaks. */
function typeshelfSelection() {
  if (app.documents.length === 0) return "error\tno_document";
  var ranges = typeshelfSelectedRanges();
  if (!ranges.length) return "error\tno_selection";
  var lines = ["text\t" + encodeURIComponent(ranges[0].contents), "count\t" + ranges.length];
  function add(key, read) {
    // Reading the style of a missing font raises an error: that value is simply left out.
    try {
      var value = read(ranges[0].characters[0].characterAttributes);
      if (value !== "") lines.push(key + "\t" + encodeURIComponent(value));
    } catch (e) {
      /* unknown */
    }
  }
  add("font", function (a) {
    return a.textFont.name;
  });
  add("size", function (a) {
    return a.size;
  });
  add("tracking", function (a) {
    return a.tracking;
  });
  add("color", function (a) {
    return typeshelfHex(a.fillColor);
  });
  add("leading", function (a) {
    return a.autoLeading ? a.size * 1.2 : a.leading;
  });
  add("scaleX", function (a) {
    return a.horizontalScale / 100;
  });
  add("scaleY", function (a) {
    return a.verticalScale / 100;
  });
  add("case", function (a) {
    var caps = String(a.capitalization).split(".").pop();
    return { ALLCAPS: "upper", SMALLCAPS: "smallCaps", ALLSMALLCAPS: "allSmallCaps" }[caps] || "";
  });
  add("features", typeshelfFeatures);
  // Illustrator centres strokes on the outline: half of one shows beyond the letters.
  add("strokeColor", function (a) {
    return a.strokeWeight > 0 ? typeshelfHex(a.strokeColor) : "";
  });
  add("strokeWidth", function (a) {
    return a.strokeWeight / 2;
  });
  add("align", function () {
    var justification = String(ranges[0].paragraphs[0].paragraphAttributes.justification).split(".").pop();
    if (justification.indexOf("FULLJUSTIFY") === 0) return "justify";
    return { LEFT: "left", CENTER: "center", RIGHT: "right" }[justification] || "";
  });
  add("approximate", function () {
    var approximate = [];
    if (String(ranges[0].story.textFrames[0].kind).indexOf("PATHTEXT") >= 0) approximate.push("path");
    if (typeshelfIsMixed(ranges[0])) approximate.push("mixed");
    return approximate.join(",");
  });
  try {
    typeshelfPlace(ranges, lines);
  } catch (e) {
    /* without a place, the text is previewed alone */
  }
  return lines.join("\n");
}

/*
 * Where the first text stands on its artboard, and a picture of that artboard without the
 * selected texts. Illustrator's y axis points up, Typeshelf's down.
 */
function typeshelfPlace(ranges, lines) {
  var doc = app.activeDocument;
  var frame = ranges[0].story.textFrames[0];
  var bounds = frame.geometricBounds; // left, top, right, bottom
  var centre = [(bounds[0] + bounds[2]) / 2, (bounds[1] + bounds[3]) / 2];
  var index = doc.artboards.getActiveArtboardIndex();
  for (var i = 0; i < doc.artboards.length; i++) {
    var r = doc.artboards[i].artboardRect;
    if (centre[0] >= r[0] && centre[0] <= r[2] && centre[1] <= r[1] && centre[1] >= r[3]) {
      index = i;
      break;
    }
  }
  var artboard = doc.artboards[index].artboardRect;
  var width = bounds[2] - bounds[0];
  var height = bounds[1] - bounds[3];
  var angle = Math.atan2(frame.matrix.mValueB, frame.matrix.mValueA);
  if (Math.abs(angle) > 0.001) {
    // The bounds of a rotated text are those of its slanted box: find the box again.
    var a = ranges[0].characters[0].characterAttributes;
    var tall = (a.autoLeading ? a.size * 1.2 : a.leading) * ranges[0].contents.split("\r").length;
    var c = Math.abs(Math.cos(angle));
    var s = Math.abs(Math.sin(angle));
    var long_ = c > s ? (width - tall * s) / c : (height - tall * c) / s;
    width = Math.max(long_, tall);
    height = tall;
  }
  var size = [artboard[2] - artboard[0], artboard[1] - artboard[3]];
  lines.push("frameX\t" + (centre[0] - width / 2 - artboard[0]));
  lines.push("frameY\t" + (artboard[1] - centre[1] - height / 2));
  lines.push("frameW\t" + width);
  lines.push("frameH\t" + height);
  lines.push("rotation\t" + (-angle * 180) / Math.PI);
  lines.push("wrap\t" + (String(frame.kind).indexOf("AREATEXT") >= 0 ? 1 : 0));
  lines.push("artboardW\t" + size[0]);
  lines.push("artboardH\t" + size[1]);
  var file = typeshelfExport(doc, ranges, index, Math.max(size[0], size[1]));
  if (file) lines.push("backdrop\t" + encodeURIComponent(file));
}

/*
 * Exports the artboard with the selected texts made transparent (hiding them would deselect
 * them), then puts everything back. Returns the path of the picture, or null.
 */
function typeshelfExport(doc, ranges, index, side) {
  var file = new File(Folder.temp + "/typeshelf-backdrop.png");
  var saved = doc.saved;
  var active = doc.artboards.getActiveArtboardIndex();
  var hidden = [];
  var exported = false;
  try {
    if (file.exists) file.remove();
    for (var i = 0; i < ranges.length; i++) {
      var frame = ranges[i].story.textFrames[0];
      // Not seen anyway, or already hidden through another range of its story.
      if (frame.opacity === 0) continue;
      hidden.push({ frame: frame, opacity: frame.opacity });
      frame.opacity = 0;
    }
    doc.artboards.setActiveArtboardIndex(index);
    var options = new ExportOptionsPNG24();
    options.artBoardClipping = true;
    options.antiAliasing = true;
    options.transparency = false;
    options.horizontalScale = options.verticalScale = Math.min(100, (1600 / side) * 100);
    doc.exportFile(file, ExportType.PNG24, options);
    exported = true;
    return file.exists ? file.fsName : null;
  } catch (e) {
    return null;
  } finally {
    /*
     * The export records the hidden texts as a step of the history: setting their opacity back
     * would add a second one, and the user's next Undo would hide them again. Undoing the step
     * instead leaves one that changes nothing. Without that step (nothing hidden, or no export),
     * Undo would revert the user's own work.
     */
    if (exported && hidden.length) app.undo();
    for (var k = hidden.length - 1; k >= 0; k--) if (hidden[k].frame.opacity !== hidden[k].opacity) hidden[k].frame.opacity = hidden[k].opacity;
    doc.artboards.setActiveArtboardIndex(active);
    // Nothing changed: the document is as saved as it was.
    if (saved) doc.saved = true;
  }
}

/* The OpenType settings Typeshelf can show. Each is read on its own: versions differ. */
function typeshelfFeatures(a) {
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
    figures = String(a.figureStyle).split(".").pop();
  } catch (e) {
    /* unknown */
  }
  when(function () { return a.ligature === false; }, "liga 0");
  when(function () { return a.discretionaryLigature; }, "dlig");
  when(function () { return a.fractions; }, "frac");
  when(function () { return a.stylisticAlternates; }, "salt");
  when(function () { return figures.indexOf("OLDSTYLE") >= 0; }, "onum");
  when(function () { return figures.indexOf("TABULAR") === 0; }, "tnum");
  return features.join(",");
}

/* Whether the range changes font or size; only the first characters are compared. */
function typeshelfIsMixed(range) {
  var characters = range.characters;
  var first = characters[0].characterAttributes;
  for (var i = 1; i < characters.length && i < 200; i++) {
    var a = characters[i].characterAttributes;
    if (a.textFont.name !== first.textFont.name || a.size !== first.size) return true;
  }
  return false;
}

/* False when the first letter of the range did not get the font. */
function typeshelfTookFont(range, name) {
  var letter = range.contents.search(/\S/);
  if (letter < 0) return true;
  try {
    return range.characters[letter].characterAttributes.textFont.name === name;
  } catch (e) {
    return false;
  }
}

/* Applies a font, by PostScript name, to the selected text. */
function typeshelfApplyFont(name) {
  if (app.documents.length === 0) return "error\tno_document";
  var ranges = typeshelfSelectedRanges();
  if (!ranges.length) return "error\tno_selection";
  var font;
  try {
    font = app.textFonts.getByName(name);
  } catch (e) {
    return "retry\t1";
  }
  for (var i = 0; i < ranges.length; i++) ranges[i].characterAttributes.textFont = font;
  app.redraw();
  // A font without these letters is silently left off them, but not off the spaces: undo it all.
  for (var r = 0; r < ranges.length; r++) {
    if (!typeshelfTookFont(ranges[r], name)) {
      app.undo();
      app.redraw();
      return "error\tfont_refused";
    }
  }
  return "count\t" + ranges.length;
}
