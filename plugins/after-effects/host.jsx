/*
 * ExtendScript side of the Typeshelf panel for After Effects.
 *
 * typeshelfDocumentFonts() returns the project name on the first line, then one line per font:
 * "1<TAB>PostScriptName" when After Effects has the font, "0<TAB>…" when it substitutes it,
 * followed by "<TAB>version" for the fonts After Effects has.
 * After Effects 24.5 and later list the fonts of a project (project.usedFonts) and flag the
 * ones it lacks (FontObject.isSubstitute). Older versions only give the font name of each text
 * layer ("?"), and Typeshelf asks the operating system.
 *
 * typeshelfSelection() and typeshelfApplyFont(psName) work on the text layers selected in the
 * active composition: scripts cannot read which characters are highlighted.
 */
function typeshelfProjectName() {
  var project = app.project;
  if (!project) return "";
  return project.file ? decodeURI(project.file.name) : "Projet sans titre";
}

/** Changes when another project is opened, so the panel can check it. */
function typeshelfProjectKey() {
  var project = app.project;
  if (!project) return "";
  return project.file ? project.file.fsName : "untitled:" + project.numItems;
}

function typeshelfDocumentFonts() {
  var project = app.project;
  if (!project) return "";
  var lines = [typeshelfProjectName()];
  var seen = {};

  function add(flag, name, version) {
    if (name && !seen[name]) {
      seen[name] = true;
      lines.push(flag + "\t" + name + (version ? "\t" + String(version).replace(/[\t\r\n]+/g, " ") : ""));
    }
  }

  var used = null;
  try {
    used = project.usedFonts;
  } catch (e) {
    /* before After Effects 24.5 */
  }

  if (used) {
    for (var i = 0; i < used.length; i++) {
      var font = used[i].font;
      var version = "";
      try {
        // A substitute's version is not the one the project was made with.
        if (!font.isSubstitute) version = font.version;
      } catch (e) {
        version = "";
      }
      add(font.isSubstitute ? "0" : "1", font.postScriptName, version);
    }
    return lines.join("\n");
  }

  for (var c = 1; c <= project.numItems; c++) {
    var item = project.item(c);
    if (!(item instanceof CompItem)) continue;
    for (var l = 1; l <= item.numLayers; l++) {
      var layer = item.layer(l);
      if (!(layer instanceof TextLayer)) continue;
      try {
        add("?", layer.property("ADBE Text Properties").property("ADBE Text Document").value.font);
      } catch (e) {
        /* unreadable text layer */
      }
    }
  }
  return lines.join("\n");
}

/* The active composition and its selected text layers, or why there are none. */
function typeshelfSelectedText() {
  var project = app.project;
  if (!project || !project.numItems) return { error: "no_document" };
  var comp = project.activeItem;
  var layers = [];
  if (comp instanceof CompItem) {
    var selected = comp.selectedLayers;
    for (var i = 0; i < selected.length; i++) {
      if (selected[i] instanceof TextLayer && typeshelfSourceText(selected[i]).value.text.length > 0) layers.push(selected[i]);
    }
  }
  return layers.length ? { layers: layers } : { error: "no_selection" };
}

function typeshelfSourceText(layer) {
  return layer.property("ADBE Text Properties").property("ADBE Text Document");
}

/* "#rrggbb" from [r, g, b] between 0 and 1. */
function typeshelfHex(color) {
  var out = "#";
  for (var i = 0; i < 3; i++) out += (256 + Math.max(0, Math.min(255, Math.round(color[i] * 255)))).toString(16).slice(1);
  return out;
}

/*
 * Where the text stands in the composition. Parented and 3D layers are not placed: their
 * position says nothing about where they show.
 */
function typeshelfPlace(comp, layer, doc, lines) {
  if (layer.parent || layer.threeDLayer) return false;
  var transform = layer.property("ADBE Transform Group");
  var position = transform.property("ADBE Position").value;
  var anchor = transform.property("ADBE Anchor Point").value;
  var scale = transform.property("ADBE Scale").value;
  var degrees = transform.property("ADBE Rotate Z").value;
  var rect = layer.sourceRectAtTime(comp.time, false);
  var left = rect.left;
  var width = rect.width;
  if (doc.boxText) {
    left = doc.boxTextPos[0];
    width = doc.boxTextSize[0];
  }
  var sx = scale[0] / 100;
  var sy = scale[1] / 100;
  var dx = (left + width / 2 - anchor[0]) * sx;
  var dy = (rect.top + rect.height / 2 - anchor[1]) * sy;
  var angle = (degrees * Math.PI) / 180;
  var x = position[0] + dx * Math.cos(angle) - dy * Math.sin(angle);
  var y = position[1] + dx * Math.sin(angle) + dy * Math.cos(angle);
  width *= Math.abs(sx);
  var height = rect.height * Math.abs(sy);
  lines.push("frameX\t" + (x - width / 2));
  lines.push("frameY\t" + (y - height / 2));
  lines.push("frameW\t" + width);
  lines.push("frameH\t" + height);
  lines.push("rotation\t" + degrees);
  lines.push("wrap\t" + (doc.boxText ? 1 : 0));
  lines.push("artboardW\t" + comp.width);
  lines.push("artboardH\t" + comp.height);
  return true;
}

/*
 * Starts writing the current frame without the selected texts, and returns the path of the
 * picture, or null. After Effects writes the file after the script returns, but takes the
 * frame as it is at the call: the layers are put back at once, in the same undo step. Doing
 * it later would add a step, and the user's next Undo would hide the texts again.
 */
function typeshelfExport(comp, layers) {
  var file = new File(Folder.temp.fsName + "/typeshelf-backdrop.png");
  var hidden = [];
  var path = null;
  app.beginUndoGroup("Typeshelf");
  try {
    if (file.exists) file.remove();
    for (var i = 0; i < layers.length; i++) {
      if (!layers[i].enabled) continue;
      layers[i].enabled = false;
      hidden.push(layers[i]);
    }
    comp.saveFrameToPng(comp.time, file);
    path = file.fsName;
  } catch (e) {
    /* no picture */
  }
  for (var k = 0; k < hidden.length; k++) hidden[k].enabled = true;
  app.endUndoGroup();
  return path;
}

/* "key<TAB>value" lines, values percent-encoded: the text may hold tabs and line breaks. */
function typeshelfSelection() {
  var found = typeshelfSelectedText();
  if (found.error) return "error\t" + found.error;
  // The preview is of a text one sees: of a hidden one only when all are.
  var layer = found.layers[0];
  for (var s = 0; s < found.layers.length; s++) {
    if (found.layers[s].enabled) {
      layer = found.layers[s];
      break;
    }
  }
  var doc = typeshelfSourceText(layer).value;
  var lines = ["text\t" + encodeURIComponent(doc.text), "count\t" + found.layers.length];
  function add(key, read) {
    // Some values cannot be read (the fill colour of a stroked-only text): they are left out.
    try {
      lines.push(key + "\t" + encodeURIComponent(read()));
    } catch (e) {
      /* unknown */
    }
  }
  add("font", function () {
    return doc.font;
  });
  // The layer's scale resizes the text: the size sent is the one seen in the composition.
  var scale = [1, 1];
  try {
    var value = layer.property("ADBE Transform Group").property("ADBE Scale").value;
    if (value[0] && value[1]) scale = [Math.abs(value[0]) / 100, Math.abs(value[1]) / 100];
  } catch (e) {
    /* unknown */
  }
  add("size", function () {
    return doc.fontSize * scale[1];
  });
  add("tracking", function () {
    return doc.tracking;
  });
  if (doc.applyFill) {
    add("color", function () {
      return typeshelfHex(doc.fillColor);
    });
  }
  // Properties missing from an older version raise an error or are undefined: left out.
  add("leading", function () {
    return (doc.autoLeading === false ? doc.leading : doc.fontSize * 1.2) * scale[1];
  });
  add("scaleX", function () {
    return ((doc.horizontalScale || 1) * scale[0]) / scale[1];
  });
  add("scaleY", function () {
    return doc.verticalScale || 1;
  });
  add("case", function () {
    return doc.allCaps ? "upper" : doc.smallCaps ? "smallCaps" : "";
  });
  add("features", function () {
    return doc.ligature === false ? "liga 0" : "";
  });
  add("align", function () {
    var justification = String(doc.justification);
    var names = ["left", "right", "center"];
    var values = [ParagraphJustification.LEFT_JUSTIFY, ParagraphJustification.RIGHT_JUSTIFY, ParagraphJustification.CENTER_JUSTIFY];
    for (var i = 0; i < values.length; i++) if (justification === String(values[i])) return names[i];
    return "justify";
  });
  if (doc.applyStroke) {
    add("strokeColor", function () {
      return typeshelfHex(doc.strokeColor);
    });
    // Strokes are centred on the outline: half of one shows beyond the letters.
    add("strokeWidth", function () {
      return (doc.strokeWidth / 2) * scale[1];
    });
  }
  add("approximate", function () {
    var approximate = [];
    if (typeshelfHasEffects(layer)) approximate.push("effects");
    return approximate.join(",");
  });
  try {
    var comp = app.project.activeItem;
    if (typeshelfPlace(comp, layer, doc, lines)) {
      var path = typeshelfExport(comp, found.layers);
      if (path) lines.push("backdrop\t" + encodeURIComponent(path));
    }
  } catch (e) {
    /* without a place, the text is previewed alone */
  }
  return lines.join("\n");
}

/* Whether the layer has an effect or a layer style turned on. */
function typeshelfHasEffects(layer) {
  var effects = layer.property("ADBE Effect Parade");
  for (var i = 1; effects && i <= effects.numProperties; i++) if (effects.property(i).enabled) return true;
  var styles = layer.property("ADBE Layer Styles");
  for (var k = 1; styles && k <= styles.numProperties; k++) {
    var style = styles.property(k);
    // The blending options are always there; a style not added to the layer cannot be set.
    if (style.matchName !== "ADBE Blend Options Group" && style.canSetEnabled && style.enabled) return true;
  }
  return false;
}

/* The installed font of that PostScript name, or null when After Effects does not list it yet. */
function typeshelfFont(name) {
  var matches = app.fonts.getFontsByPostScriptName(name);
  // The first one is the font that setting TextDocument.font picks.
  return matches.length && !matches[0].isSubstitute ? matches[0] : null;
}

/* Each text a layer holds: one, or one per Source Text keyframe. */
function typeshelfTexts(prop) {
  if (!prop.numKeys) return [{ key: 0, doc: prop.value }];
  var texts = [];
  for (var k = 1; k <= prop.numKeys; k++) texts.push({ key: k, doc: prop.keyValue(k) });
  return texts;
}

/* False when the font lacks one of the characters (After Effects 25.1 and later can tell). */
function typeshelfCovers(font, layers) {
  if (!font.hasGlyphsFor) return true;
  for (var i = 0; i < layers.length; i++) {
    var prop = typeshelfSourceText(layers[i]);
    // With an expression, what it returns is what shows.
    var texts = prop.expressionEnabled ? [{ doc: prop.value }] : typeshelfTexts(prop);
    for (var k = 0; k < texts.length; k++) {
      // Spaces, line breaks and emoji (never in a text font) do not count.
      var chars = texts[k].doc.text.replace(/[\s\u0000-\u001f\ud800-\udfff\ufe0f\u200d]/g, "");
      if (chars && !font.hasGlyphsFor(chars)) return false;
    }
  }
  return true;
}

/*
 * Sets the font; false when After Effects did not take it. Counts the changes in progress.writes.
 * While an expression is enabled, `value` is what it returns: writing that back would replace the
 * layer's own text, so the expression is off for the time of the change.
 */
function typeshelfSetFont(prop, name, progress) {
  if (!prop.expressionEnabled) return typeshelfSetTexts(prop, name, progress);
  var taken;
  prop.expressionEnabled = false;
  progress.writes++;
  try {
    taken = typeshelfSetTexts(prop, name, progress);
  } finally {
    prop.expressionEnabled = true;
  }
  // An expression may set the font itself: the layer then still shows the old one.
  return taken && prop.value.font === name;
}

function typeshelfSetTexts(prop, name, progress) {
  var taken = true;
  var texts = typeshelfTexts(prop);
  for (var i = 0; i < texts.length; i++) {
    var doc = texts[i].doc;
    doc.font = name;
    if (texts[i].key) prop.setValueAtKey(texts[i].key, doc);
    else prop.setValue(doc);
    progress.writes++;
    if ((texts[i].key ? prop.keyValue(texts[i].key) : prop.value).font !== name) taken = false;
  }
  return taken;
}

/* Applies a font, by PostScript name, to the selected text layers, as one undo step. */
function typeshelfApplyFont(name) {
  var found = typeshelfSelectedText();
  if (found.error) return "error\t" + found.error;
  var font = typeshelfFont(name);
  if (!font) return "retry\t1";
  // Checked before touching anything: After Effects would draw the missing letters in another font.
  if (!typeshelfCovers(font, found.layers)) return "error\tfont_refused";
  var taken = true;
  var failure = "";
  var progress = { writes: 0 };
  app.beginUndoGroup("Typeshelf");
  try {
    for (var i = 0; i < found.layers.length; i++) {
      if (!typeshelfSetFont(typeshelfSourceText(found.layers[i]), name, progress)) taken = false;
    }
  } catch (e) {
    failure = String(e.message || e);
  }
  app.endUndoGroup();
  if (taken && !failure) return "count\t" + found.layers.length;
  // Nothing written means nothing to undo: Undo would then revert the user's own last step.
  if (progress.writes) app.executeCommand(16); // Edit > Undo
  return "error\t" + (failure ? encodeURIComponent(failure) : "font_refused");
}
