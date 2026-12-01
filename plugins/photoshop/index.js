/*
 * Typeshelf for Photoshop (UXP). Lists the fonts used by the text layers of the active
 * document and asks Typeshelf, running on this computer, to activate the missing ones. It also
 * applies a font chosen in Typeshelf to the selected text layers, and sends their text there.
 */
const { app, action, constants, core, imaging } = require("photoshop");
const createPanel = require("./panel-core.js");

// Photoshop only allows host names declared in the manifest ("http://localhost"), not IPs.
const BASE = "http://localhost:47391";

function withTimeout(promise, ms) {
  let timer;
  const expired = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error(createPanel.t("Typeshelf is not responding"))), ms);
  });
  // Cleared: the panel polls every second, and long timers would pile up.
  return Promise.race([promise, expired]).finally(() => clearTimeout(timer));
}

async function call(method, path, body) {
  let res;
  try {
    res = await withTimeout(
      fetch(BASE + path, {
        method,
        headers: { "Content-Type": "application/json", "X-Typeshelf-Client": "Photoshop" },
        body: body ? JSON.stringify(body) : undefined,
      }),
      // Downloads from Google Fonts can take a while.
      method === "GET" ? 3000 : 120000,
    );
  } catch (e) {
    throw new Error(`${createPanel.t("Typeshelf is not open or does not accept plugins.")} (${e && e.message ? e.message : e})`);
  }
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(data.error || createPanel.t("Error {status}", { status: res.status }));
  return data;
}

function textLayers(layers, out = []) {
  for (const layer of layers) {
    if (layer.layers && layer.layers.length) textLayers(layer.layers, out);
    if (layer.kind === constants.LayerKind.TEXT) out.push(layer);
  }
  return out;
}

/** PostScript names of every font run in the document's text layers. */
async function usedFonts(doc) {
  const layers = textLayers(doc.layers);
  if (!layers.length) return [];
  const descriptors = await action.batchPlay(
    layers.map((layer) => ({
      _obj: "get",
      _target: [{ _property: "textKey" }, { _ref: "layer", _id: layer.id }, { _ref: "document", _id: doc.id }],
    })),
    {},
  );
  const names = new Set();
  for (const d of descriptors) {
    const ranges = (d && d.textKey && d.textKey.textStyleRange) || [];
    for (const r of ranges) {
      const name = r.textStyle && r.textStyle.fontPostScriptName;
      if (name) names.add(name);
    }
  }
  return [...names];
}

/**
 * PostScript names of the fonts Photoshop lists. Read in one call: going through `app.fonts` takes
 * several seconds with a thousand fonts, during which the panel cannot answer Typeshelf.
 */
async function installedFonts() {
  const [result] = await action.batchPlay(
    [{ _obj: "get", _target: [{ _property: "fontList" }, { _ref: "application", _enum: "ordinal", _value: "targetEnum" }] }],
    {},
  );
  return new Set(result.fontList.fontPostScriptName);
}

/** The text layers selected in the Layers panel; or why there are none. */
function selectedText() {
  if (!app.documents.length) return { error: "no_document" };
  const doc = app.activeDocument;
  const layers = Array.from(doc.activeLayers).filter((layer) => layer.kind === constants.LayerKind.TEXT);
  return layers.length ? { doc, layers } : { error: "no_selection" };
}

/** Neither the layer nor a group around it is hidden. */
function isShown(layer) {
  for (let item = layer; item; item = item.parent) if (!item.visible) return false;
  return true;
}

/** `#rrggbb`, or null for a colour Photoshop cannot express that way. */
function hexColor(color) {
  try {
    return `#${color.rgb.hexValue}`;
  } catch (e) {
    return null;
  }
}

/** The whole description of a layer, as Photoshop's actions give it. */
async function describeLayer(doc, layer) {
  const [descriptor] = await action.batchPlay(
    [{ _obj: "get", _target: [{ _ref: "layer", _id: layer.id }, { _ref: "document", _id: doc.id }] }],
    {},
  );
  return descriptor;
}

/** A length of a text descriptor in pixels: points depend on the resolution of the document. */
function pixels(length, resolution) {
  if (typeof length === "number") return (length * resolution) / 72;
  if (!length) return null;
  return length._unit === "pixelsUnit" ? length._value : (length._value * resolution) / 72;
}

function colorHex(color) {
  if (!color) return null;
  const parts = [color.red, color.grain !== undefined ? color.grain : color.green, color.blue];
  if (parts.some((v) => typeof v !== "number")) return null;
  return "#" + parts.map((v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, "0")).join("");
}

const EFFECTS = ["dropShadow", "frameFX", "solidFill", "innerShadow", "outerGlow", "innerGlow", "bevelEmboss", "chromeFX", "gradientFill", "patternFill"];

/** The stroke, drop shadow and colour overlay of a layer; the other effects cannot be shown. */
function layerStyle(descriptor, globalAngle) {
  const style = {};
  const effects = descriptor.layerEffects;
  if (!effects || descriptor.layerFXVisible === false) return style;
  let other = false;
  for (const name of EFFECTS) {
    const all = [].concat(effects[`${name}Multi`] || effects[name] || []).filter((e) => e.enabled);
    if (!all.length) continue;
    const effect = all[0];
    const color = colorHex(effect.color);
    if (all.length > 1) other = true;
    if (name === "frameFX" && color) {
      const position = (effect.style && effect.style._value) || "outsetFrame";
      const width = effect.size && effect.size._value;
      if (position === "insetFrame") other = true;
      else style.stroke = { color, width: position === "centeredFrame" ? width / 2 : width };
    } else if (name === "dropShadow" && color) {
      const degrees = effect.useGlobalAngle ? globalAngle : effect.localLightingAngle._value;
      const angle = (degrees * Math.PI) / 180;
      const distance = effect.distance._value;
      // The angle points at the light: the shadow falls the other way, and y grows downwards.
      style.shadow = { color, x: -Math.cos(angle) * distance, y: Math.sin(angle) * distance, blur: effect.blur._value };
    } else if (name === "solidFill" && color) {
      style.color = color;
    } else {
      other = true;
    }
  }
  if (other) style.other = true;
  return style;
}

/** `{ left, top, right, bottom }` in pixels from a rectangle of a descriptor. */
function rectangle(bounds) {
  const side = (name) => (typeof bounds[name] === "number" ? bounds[name] : bounds[name]._value);
  return { left: side("left"), top: side("top"), right: side("right"), bottom: side("bottom") };
}

/** The artboard holding the layer, or the whole canvas. */
async function artboardOf(doc, layer) {
  for (let parent = layer.parent; parent; parent = parent.parent) {
    const descriptor = await describeLayer(doc, parent);
    if (descriptor.artboardEnabled) return rectangle(descriptor.artboard.artboardRect);
  }
  return { left: 0, top: 0, right: doc.width, bottom: doc.height };
}

/** The box of the text, before rotation, from the top left of its artboard. */
function frameOf({ bounds, rotation, wrapWidth, height }, artboard, align) {
  let width = bounds.right - bounds.left;
  let tall = bounds.bottom - bounds.top;
  const centre = { x: (bounds.left + bounds.right) / 2, y: (bounds.top + bounds.bottom) / 2 };
  if (Math.abs(rotation) > 0.1) {
    // The bounds of a rotated text are those of its slanted box: find the box again.
    const angle = (rotation * Math.PI) / 180;
    const [c, s] = [Math.abs(Math.cos(angle)), Math.abs(Math.sin(angle))];
    width = Math.max(c > s ? (width - height * s) / c : (tall - height * c) / s, height);
    tall = height;
  }
  let x = centre.x - width / 2;
  if (wrapWidth) {
    // The bounds are those of the letters: the box they wrap in extends around them.
    const spare = wrapWidth - width;
    x -= align === "right" ? spare : align === "center" ? spare / 2 : 0;
    width = wrapWidth;
  }
  return { x: x - artboard.left, y: centre.y - tall / 2 - artboard.top, width, height: tall, rotation, wrap: !!wrapWidth };
}

/**
 * A JPEG of the artboard without the selected texts. They are hidden in a history state that is
 * then thrown away, which leaves the document and its history untouched.
 */
async function pictureWithout(doc, layers, artboard) {
  const [width, height] = [artboard.right - artboard.left, artboard.bottom - artboard.top];
  const scale = Math.min(1, 1600 / Math.max(width, height));
  let image = null;
  await core.executeAsModal(
    async (context) => {
      const history = await context.hostControl.suspendHistory({ documentID: doc.id, name: "Typeshelf" });
      // Layers the user had hidden stay as they are.
      const shown = layers.filter((layer) => layer.visible);
      try {
        for (const layer of shown) layer.visible = false;
        const { imageData } = await imaging.getPixels({
          documentID: doc.id,
          sourceBounds: artboard,
          targetSize: { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) },
          colorSpace: "RGB",
          applyAlpha: true,
        });
        image = await imaging.encodeImageData({ imageData, base64: true });
        imageData.dispose();
      } finally {
        // Throwing the history state away is not enough: Undo would later bring back the layers
        // hidden. They are shown again first.
        for (const layer of shown) layer.visible = true;
        await context.hostControl.resumeHistory(history, false);
      }
    },
    { commandName: "Typeshelf" },
  );
  return image;
}

/** What the DOM does not tell about the first style of a text layer. */
async function textDetails(doc, layer) {
  const descriptor = await describeLayer(doc, layer);
  const text = descriptor.textKey;
  const ranges = text.textStyleRange || [];
  const style = ranges[0].textStyle;
  const paragraph = (text.paragraphStyleRange || [])[0];
  const matrix = text.transform || { xx: 1, xy: 0, yx: 0, yy: 1 };
  const [sx, sy] = [Math.hypot(matrix.xx, matrix.xy) || 1, Math.hypot(matrix.yx, matrix.yy) || 1];
  const resolution = doc.resolution;
  // "implied" values already follow the transformation of the layer.
  // A style left at its default has no size of its own: the DOM then tells it.
  const size = style.impliedFontSize
    ? pixels(style.impliedFontSize, resolution)
    : pixels(style.size || layer.textItem.characterStyle.size, resolution) * sy;
  let leading = size * 1.2;
  if (style.autoLeading === false) {
    leading = style.impliedLeading ? pixels(style.impliedLeading, resolution) : pixels(style.leading, resolution) * sy;
  }
  const align = paragraph && paragraph.paragraphStyle.align && paragraph.paragraphStyle.align._value;
  const caps = style.fontCaps && style.fontCaps._value;
  const features = [];
  if (style.ligature === false) features.push("liga 0");
  if (style.altligature) features.push("dlig");
  if (style.oldStyle) features.push("onum");
  if (style.fractions) features.push("frac");
  if (style.stylisticAlternates) features.push("salt");

  const approximate = [];
  const warp = text.warp && text.warp.warpStyle && text.warp.warpStyle._value;
  if (warp && warp !== "warpNone") approximate.push("warp");
  if ((text.textShape || []).some((shape) => shape.char && shape.char._value === "onACurve")) approximate.push("path");
  const look = (r) => JSON.stringify([r.textStyle.fontPostScriptName, r.textStyle.size, r.textStyle.color]);
  if (ranges.some((r) => look(r) !== look(ranges[0]))) approximate.push("mixed");
  const effects = layerStyle(descriptor, doc.globalAngle === undefined ? 120 : doc.globalAngle);
  if (effects.other) approximate.push("effects");

  const rotation = (Math.atan2(matrix.xy, matrix.xx) * 180) / Math.PI;
  const box = (text.textShape || []).find((shape) => shape.char && shape.char._value === "box");
  const wrapWidth = box && box.bounds ? (pixels(box.bounds.right, resolution) - pixels(box.bounds.left, resolution)) * sx : null;
  const lines = layer.textItem.contents.split(/\r\n|\r|\n/).length;

  return {
    // The height of the letters, as the bounds measure it: used to find a rotated box again.
    placement: { bounds: rectangle(descriptor.boundsNoEffects || descriptor.bounds), rotation, wrapWidth, height: leading * (lines - 1) + size * 0.75 },
    size,
    leading,
    align: align ? (align.startsWith("justify") ? "justify" : align) : null,
    case: caps === "allCaps" ? "upper" : caps === "smallCaps" ? "smallCaps" : null,
    features,
    scaleX: (((style.horizontalScale || 100) / 100) * sx) / sy,
    scaleY: (style.verticalScale || 100) / 100,
    stroke: effects.stroke || null,
    shadow: effects.shadow || null,
    ...(effects.color ? { color: effects.color } : {}),
    approximate,
  };
}

const host = {
  name: "Photoshop",
  call,
  async documentFonts() {
    const doc = app.activeDocument;
    if (!doc) return null;
    const used = await usedFonts(doc);
    const installed = await installedFonts();
    // Photoshop keeps deactivated fonts in app.fonts: a listed font may still be missing.
    return {
      name: doc.title,
      fonts: used.map((name) => (installed.has(name) ? { name, installed: null, appLists: true } : { name, installed: false })),
    };
  },
  async selection() {
    const { error, doc, layers } = selectedText();
    if (error) return { error };
    // The preview is of a text one sees: of a hidden one only when all are.
    const layer = layers.find(isShown) || layers[0];
    const item = layer.textItem;
    const style = item.characterStyle;
    // A detail Photoshop does not give must not keep the text from being previewed.
    const { placement, ...details } = await textDetails(doc, layer).catch(() => ({}));
    const place = {};
    // Without its place or its picture, the text is still previewed.
    try {
      const artboard = await artboardOf(doc, layer);
      place.frame = frameOf(placement, artboard, details.align);
      place.artboard = { width: artboard.right - artboard.left, height: artboard.bottom - artboard.top };
      place.backdrop = { image: await pictureWithout(doc, layers, artboard) };
    } catch (e) {
      console.log(`Typeshelf: ${e}`);
    }
    return {
      text: item.contents,
      font: style.font,
      size: style.size,
      color: hexColor(style.color),
      tracking: style.tracking,
      count: layers.length,
      ...details,
      ...place,
    };
  },
  /** Sets the font of whole layers, as a single history step. */
  async applyFont(name) {
    const { error, doc, layers } = selectedText();
    if (error) return { error };
    if (!(await installedFonts()).has(name)) return { retry: true };
    let refused = false;
    await core.executeAsModal(
      async (context) => {
        const history = await context.hostControl.suspendHistory({ documentID: doc.id, name: "Typeshelf" });
        for (const layer of layers) {
          const style = layer.textItem.characterStyle;
          style.font = name;
          // Photoshop ignores some of the fonts it lists, without an error.
          if (style.font !== name) refused = true;
        }
        // false: puts the layers back as they were.
        await context.hostControl.resumeHistory(history, !refused);
      },
      { commandName: "Typeshelf" },
    );
    return refused ? { error: "font_refused" } : { count: layers.length };
  },
  onDocumentChange(cb) {
    action.addNotificationListener(["open", "select"], (event, descriptor) => {
      // "select" also fires for layers and tools: only react to documents.
      const target = descriptor && descriptor._target && descriptor._target[0];
      if (event === "open" || (target && target._ref === "document")) cb();
    });
  },
};

createPanel(host, document.getElementById("app"));
