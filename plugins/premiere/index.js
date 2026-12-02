/*
 * Typeshelf for Premiere Pro (UXP, 25.6 and later). Lists the fonts used by the text graphics of
 * the open project and asks Typeshelf, running on this computer, to activate the missing ones.
 *
 * What Premiere lets a plugin read is limited: the font of a text graphic is only given by the
 * `MogrtText` value of a clip's parameter (`getFontName()`, documented since 27.0). On earlier
 * versions the list is empty, and the panel says nothing is to be checked. Premiere offers no
 * way to apply a font to a graphic from here, nor an event for a project that changes: the panel
 * looks at the active sequence itself.
 */
const ppro = require("premierepro");
const createPanel = require("./panel-core.js");

// UXP only allows host names declared in the manifest ("http://localhost"), not IPs.
const BASE = "http://localhost:47391";

function withTimeout(promise, ms) {
  let timer;
  const expired = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error(createPanel.t("Typeshelf is not responding"))), ms);
  });
  return Promise.race([promise, expired]).finally(() => clearTimeout(timer));
}

async function call(method, path, body) {
  let res;
  try {
    res = await withTimeout(
      fetch(BASE + path, {
        method,
        headers: { "Content-Type": "application/json", "X-Typeshelf-Client": "Premiere Pro" },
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

/** Most clips and parameters looked at in one pass: a long timeline must not freeze the panel. */
const MAX_CLIPS = 3000;
const MAX_PARAMS = 60;

/** The kind of track item that is a clip (the constant's spelling differs between the docs and the builds). */
function clipKind() {
  const kinds = (ppro.Constants && ppro.Constants.TrackItemType) || {};
  return kinds.CLIP ?? kinds.Clip ?? 1;
}

async function activeProject() {
  try {
    return await ppro.Project.getActiveProject();
  } catch (e) {
    return null;
  }
}

/** Every clip of the video tracks of a sequence. */
async function clipsOf(sequence) {
  const clips = [];
  const tracks = await sequence.getVideoTrackCount();
  for (let t = 0; t < tracks && clips.length < MAX_CLIPS; t++) {
    const track = await sequence.getVideoTrack(t);
    clips.push(...(await track.getTrackItems(clipKind(), false)));
  }
  return clips.slice(0, MAX_CLIPS);
}

/** The font names a clip's text parameters carry, where this version of Premiere says them. */
async function fontsOfClip(clip, found) {
  const chain = await clip.getComponentChain();
  for (let c = 0; c < chain.getComponentCount(); c++) {
    const component = chain.getComponentAtIndex(c);
    for (let p = 0; p < Math.min(component.getParamCount(), MAX_PARAMS); p++) {
      try {
        const value = await component.getParam(p).getStartValue();
        // Only a text value has these methods; a font of several styles has no single name.
        if (value && typeof value.getFontName === "function" && (typeof value.isUniformStyling !== "function" || value.isUniformStyling())) {
          const name = value.getFontName();
          if (name) found.add(name);
        }
      } catch (e) {
        /* a parameter that holds no text, or whose font is not readable */
      }
    }
  }
}

/** A key that changes when another project or sequence is brought forward, or a clip is added or removed. */
async function stateKey() {
  const project = await activeProject();
  if (!project) return "";
  try {
    const sequence = await project.getActiveSequence();
    return `${project.guid}|${sequence.guid}|${(await clipsOf(sequence)).length}`;
  } catch (e) {
    return project.guid;
  }
}

const host = {
  name: "Premiere Pro",
  call,
  async documentFonts() {
    const project = await activeProject();
    if (!project) return null;
    const found = new Set();
    let title = project.name;
    try {
      const sequence = await project.getActiveSequence();
      title = `${project.name} · ${sequence.name}`;
      for (const clip of await clipsOf(sequence)) await fontsOfClip(clip, found).catch(() => {});
    } catch (e) {
      console.log(`Typeshelf: ${e}`);
    }
    // The application cannot say which fonts it has: Typeshelf asks the operating system.
    return { name: title, fonts: [...found].map((name) => ({ name, installed: null })) };
  },
  onDocumentChange(cb) {
    let last = null;
    setInterval(async () => {
      try {
        const key = await stateKey();
        if (last !== null && key !== last) cb();
        last = key;
      } catch (e) {
        /* Premiere busy: next tick */
      }
    }, 3000);
  },
};

createPanel(host, document.getElementById("app"));
