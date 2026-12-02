/*
 * Typeshelf for InDesign and InCopy (CEP). The ExtendScript side (host.jsx) lists the fonts of the
 * active document; this page asks Typeshelf, running on this computer, to activate them.
 * It also applies a font chosen in Typeshelf to the selected text, and sends that text there.
 */
(function () {
  "use strict";
  var cep = window.TypeshelfCep;
  cep.applySkin();

  // The same panel is loaded by InDesign (IDSN) and by InCopy (AICY).
  var appId = "";
  try {
    appId = JSON.parse(window.__adobe_cep__.getHostEnvironment()).appId;
  } catch (e) {
    /* InDesign */
  }
  var name = appId === "AICY" ? "InCopy" : "InDesign";

  var host = {
    name: name,
    call: cep.client(name),
    documentFonts: function () {
      return cep.evalScript("typeshelfDocumentFonts()").then(cep.parseFonts);
    },
    selection: function () {
      return cep.evalScript("typeshelfSelection()").then(function (result) {
        var v = cep.parsePairs(result);
        return v.error ? { error: v.error } : cep.parseSelection(v);
      });
    },
    applyFont: function (fontName) {
      return cep.evalScript("typeshelfApplyFont(" + JSON.stringify(fontName) + ")").then(function (result) {
        var v = cep.parsePairs(result);
        if (v.error) return { error: v.error };
        return v.retry ? { retry: true } : { count: Number(v.count) };
      });
    },
    // InDesign's CEP events are not reliable across versions: the panel watches the active document.
    onDocumentChange: function (cb) {
      var last = null;
      setInterval(function () {
        cep.evalScript("typeshelfDocumentKey()").then(
          function (key) {
            if (last !== null && key !== last) cb();
            last = key;
          },
          function () {
            /* InDesign busy: next tick */
          },
        );
      }, 2000);
    },
  };

  window.TypeshelfPanel(host, document.getElementById("app"));
})();
