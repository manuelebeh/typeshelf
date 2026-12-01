/*
 * Plumbing shared by the CEP plugins (Illustrator, After Effects).
 * Source of truth: plugins/shared/cep.js; `npm run plugins:sync` copies it into each CEP folder.
 *
 * CEP pages are served from file:// without web security, so a plain XMLHttpRequest reaches
 * Typeshelf; Node.js sockets, by contrast, never connect inside CEP 12.
 */
(function (root) {
  "use strict";
  var cep = root.__adobe_cep__;

  /** Texts come from panel-core.js (English, or French on a French system); loaded after this file. */
  function t(text, vars) {
    var translate = root.TypeshelfPanel && root.TypeshelfPanel.t;
    if (translate) return translate(text, vars);
    var out = text;
    for (var k in vars || {}) out = out.split("{" + k + "}").join(String(vars[k]));
    return out;
  }

  /** Follows the panel colour chosen in the application's preferences. */
  function applySkin() {
    try {
      var skin = JSON.parse(cep.getHostEnvironment()).appSkinInfo.panelBackgroundColor.color;
      document.body.style.background = "rgb(" + [skin.red, skin.green, skin.blue].map(Math.round).join(",") + ")";
      if (skin.red > 128) document.body.classList.add("light");
    } catch (e) {
      /* default colours */
    }
  }

  /** Returns the `call(method, path, body)` of the host adapter, tagged with the client name. */
  function client(name) {
    return function call(method, path, body) {
      return new Promise(function (resolve, reject) {
        var xhr = new XMLHttpRequest();
        xhr.open(method, "http://127.0.0.1:47391" + path);
        xhr.timeout = method === "GET" ? 3000 : 120000; // Google Fonts downloads can take a while
        xhr.setRequestHeader("X-Typeshelf-Client", name);
        if (body) xhr.setRequestHeader("Content-Type", "application/json");
        xhr.onload = function () {
          var value = {};
          try {
            value = JSON.parse(xhr.responseText);
          } catch (e) {
            /* empty body */
          }
          if (xhr.status >= 200 && xhr.status < 300) resolve(value);
          else reject(new Error(value.error || t("Error {status}", { status: xhr.status })));
        };
        xhr.ontimeout = function () {
          reject(new Error(t("Typeshelf is not responding")));
        };
        xhr.onerror = function () {
          reject(new Error(t("Typeshelf is not open or does not accept plugins.")));
        };
        xhr.send(body ? JSON.stringify(body) : null);
      });
    };
  }

  /** Runs ExtendScript in the application; resolves with its result as a string. */
  function evalScript(code) {
    return new Promise(function (resolve, reject) {
      cep.evalScript(code, function (result) {
        if (result === "EvalScript error.") reject(new Error(t("the application script failed")));
        else resolve(result);
      });
    });
  }

  /**
   * Reads the answer of the host scripts: the document name on the first line, then one line
   * per font, "1" (installed), "0" (missing) or "?" (unknown), a tab, the PostScript name and,
   * where the application tells it, another tab and the version.
   */
  function parseFonts(result) {
    if (!result) return null;
    var lines = result.split("\n");
    var name = lines.shift();
    return {
      name: name,
      fonts: lines.filter(Boolean).map(function (line) {
        var flag = line.charAt(0);
        var parts = line.slice(2).split("\t");
        var font = { installed: flag === "1" ? true : flag === "0" ? false : null, name: parts[0] };
        if (parts[1]) font.version = parts[1];
        return font;
      }),
    };
  }

  /** Reads "key<TAB>value" lines whose values are percent-encoded (ExtendScript has no JSON). */
  function parsePairs(result) {
    var out = {};
    String(result || "")
      .split("\n")
      .forEach(function (line) {
        var tab = line.indexOf("\t");
        if (tab > 0) out[line.slice(0, tab)] = decodeURIComponent(line.slice(tab + 1));
      });
    return out;
  }

  /** The pairs of typeshelfSelection(), as the selection Typeshelf expects. */
  function parseSelection(v) {
    function number(key) {
      return v[key] ? Number(v[key]) : null;
    }
    function list(key) {
      return v[key] ? v[key].split(",") : [];
    }
    return {
      text: v.text,
      font: v.font || null,
      size: number("size"),
      color: v.color || null,
      tracking: number("tracking"),
      leading: number("leading"),
      align: v.align || null,
      case: v["case"] || null,
      features: list("features"),
      scaleX: number("scaleX"),
      scaleY: number("scaleY"),
      stroke: v.strokeColor ? { color: v.strokeColor, width: Number(v.strokeWidth) } : null,
      approximate: list("approximate"),
      frame: v.frameW
        ? {
            x: Number(v.frameX),
            y: Number(v.frameY),
            width: Number(v.frameW),
            height: Number(v.frameH),
            rotation: number("rotation") || 0,
            wrap: v.wrap === "1",
          }
        : null,
      artboard: v.artboardW ? { width: Number(v.artboardW), height: Number(v.artboardH) } : null,
      count: Number(v.count),
    };
  }

  var BACKDROP_SIDE = 1600;

  /** The PNG at `path` once the application has finished writing it, in base64; null after 3 s. */
  function waitForFile(path) {
    return new Promise(function (resolve) {
      var previous = 0;
      var tries = 15;
      (function read() {
        var file = root.cep.fs.readFile(path, root.cep.encoding.Base64);
        var length = file.err ? 0 : file.data.length;
        if (length && length === previous) return resolve(file.data);
        previous = length;
        if (--tries) setTimeout(read, 200);
        else resolve(null);
      })();
    });
  }

  /** A JPEG no larger than Typeshelf needs, in base64; null when the picture cannot be read. */
  function shrink(png) {
    return new Promise(function (resolve) {
      var image = new Image();
      image.onload = function () {
        var scale = Math.min(1, BACKDROP_SIDE / Math.max(image.width, image.height));
        var canvas = document.createElement("canvas");
        canvas.width = Math.max(1, Math.round(image.width * scale));
        canvas.height = Math.max(1, Math.round(image.height * scale));
        var context = canvas.getContext("2d");
        // JPEG has no transparency: what is transparent shows white, as on a canvas.
        context.fillStyle = "#ffffff";
        context.fillRect(0, 0, canvas.width, canvas.height);
        context.drawImage(image, 0, 0, canvas.width, canvas.height);
        resolve(canvas.toDataURL("image/jpeg", 0.85).split(",")[1]);
      };
      image.onerror = function () {
        resolve(null);
      };
      image.src = "data:image/png;base64," + png;
    });
  }

  /** Adds the picture the host script wrote at `path`, then deletes the file. */
  function withBackdrop(selection, path) {
    if (!path) return Promise.resolve(selection);
    return waitForFile(path)
      .then(function (png) {
        return png && shrink(png);
      })
      .then(function (image) {
        root.cep.fs.deleteFile(path);
        if (image) selection.backdrop = { image: image };
        return selection;
      });
  }

  root.TypeshelfCep = {
    applySkin: applySkin,
    client: client,
    evalScript: evalScript,
    parseFonts: parseFonts,
    parsePairs: parsePairs,
    parseSelection: parseSelection,
    withBackdrop: withBackdrop,
  };
})(window);
