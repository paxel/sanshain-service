/**
 * Custom dagre-based SVG dependency graph renderer.
 * Replaces Mermaid as the default graph view with full interactivity:
 * - Topological layout (clients on top, services below)
 * - Color-coded nodes (client-only, service-only, both)
 * - Red cycle edges
 * - Hover tooltips on edges showing HTTP method + path
 * - Click-to-highlight connected subgraph
 * - Zoom and pan
 */

// The view switches of the custom renderer (direction, Compact, Rainbow) are
// taste, not meaning, so they are remembered per browser and never in the URL.
// Periphery is remembered too, but stays in the URL as well: a shared link
// that hides it still does.
// Storage can be unavailable (private window, blocked site data): then every
// visit starts from the defaults.
// What the page script of the graph uses by name.
/* exported readGraphViewPref, getCustomGraphSVG, setGraphFocusPicker */

const GRAPH_VIEW_KEYS = {
  direction: "sanshain_graph_direction",
  compact: "sanshain_graph_compact",
  density: "sanshain_graph_density",
  rainbow: "sanshain_graph_rainbow",
  topics: "sanshain_graph_topics",
  periphery: "sanshain_graph_periphery",
  domains: "sanshain_graph_domains",
};
/**
 * @param {keyof typeof GRAPH_VIEW_KEYS} name
 * @returns {string | null}
 */
function readGraphViewPref(name) {
  try {
    return localStorage.getItem(GRAPH_VIEW_KEYS[name]);
  } catch {
    return null;
  }
}
/**
 * @param {keyof typeof GRAPH_VIEW_KEYS} name
 * @param {string} value
 */
function writeGraphViewPref(name, value) {
  try {
    localStorage.setItem(GRAPH_VIEW_KEYS[name], value);
  } catch {
    // Forgotten on the next visit; the switch still works now.
  }
}

// The Focus picker, created by the page script once the toolbar exists.
/** @type {{ input: HTMLInputElement, refresh: () => void } | null} */
let graphFocusPicker = null;
/** @param {{ input: HTMLInputElement, refresh: () => void }} picker */
function setGraphFocusPicker(picker) {
  graphFocusPicker = picker;
}

window.graphRedrawMode = "all"; // 'all' or 'circular'
window.graphFocusTags = []; // focus filter (multi-service tag cloud)
window.graphProtocolFilters = {
  openapi: true,
  asyncapi: true,
  proto: true,
  // Peripheral Resources (#46) — shown by default, hideable like a protocol.
  periphery: true,
  // The "(unrequired)" box: producers of the scope nobody requires and that
  // require nothing — shown by default, hideable like a protocol.
  unrequired: true,
};

// The view switches of the custom renderer, presentation only and never
// resolution inputs: Compact tightens the layout gaps, Rainbow colours the
// plain edges per source node. The page script remembers them per browser.
window.graphViewSwitches = { rainbow: false, topics: false };
// How tight the custom layout is: "normal", "compact" or "dense".
window.graphDensity = "normal";
window.GRAPH_DENSITIES = ["normal", "compact", "dense"];
// How domains are drawn: "group" puts a domain's services in one frame;
// "node" writes the domain onto each node and lets the layout arrange freely.
window.graphDomainsMode = "group";
// Experimental (z): "domains" draws one node per domain instead of services.
window.graphLevel = "services";

// How long the mouse rests on a node or edge before its panel opens.
const GRAPH_HOVER_DELAY_MS = 2000;
window.GRAPH_HOVER_DELAY_MS = GRAPH_HOVER_DELAY_MS;

// The gaps of the custom layout: dagre's own, the compaction pass's and the
// padding of a domain frame. Compact trims them for installs whose graph
// outgrows the screen; Dense keeps the nodes as they are and leaves only room
// for the edges and badges between them, for small monitors; the airy default
// stays for the small installs.
/**
 * @param {boolean} isLR
 * @param {string} density
 */
function graphLayoutGaps(isLR, density) {
  if (density === "dense") {
    return isLR
      ? { nodesep: 18, ranksep: 50, edgesep: 16, gap: 6, groupGap: 16, framePadding: 22 }
      : { nodesep: 24, ranksep: 60, edgesep: 16, gap: 8, groupGap: 20, framePadding: 22 };
  }
  if (density === "compact") {
    return isLR
      ? { nodesep: 40, ranksep: 80, edgesep: 40, gap: 14, groupGap: 40, framePadding: 40 }
      : { nodesep: 50, ranksep: 110, edgesep: 40, gap: 16, groupGap: 50, framePadding: 40 };
  }
  return isLR
    ? { nodesep: 100, ranksep: 150, edgesep: 80, gap: 25, groupGap: 100, framePadding: 40 }
    : { nodesep: 120, ranksep: 250, edgesep: 80, gap: 30, groupGap: 120, framePadding: 40 };
}
window.graphLayoutGaps = graphLayoutGaps;

// Rainbow: one colour per source node for the plain edges, so one
// Consumer's fan-out can be followed through the crossings. The colours go by
// position: the drawn graph's sources sorted by name take the hues below in
// turn. Purple, red, orange and amber are left out (they mark circular,
// conflicting, missing, stale and dangling edges), which leaves mostly greens
// and blues; spreading evenly over those made neighbours look alike, so the
// hues are a fixed order of ones that read as different colours, the most
// distinct first. Past the end the order repeats darker, then lighter. A
// source keeps its colour as long as the graph keeps its sources.
/** @type {[number, number, number][]} */
const GRAPH_RAINBOW_HUES = [
  [220, 80, 46], // blue
  [325, 75, 50], // pink
  [130, 70, 32], // green
  [178, 85, 30], // teal
  [250, 65, 56], // indigo
  [85, 75, 34], // lime
  [305, 60, 40], // magenta
  [198, 90, 40], // sky
];
const GRAPH_RAINBOW_SHADES = [0, -12, 12];

/**
 * @param {number} h
 * @param {number} s
 * @param {number} l
 */
function graphHslHex(h, s, l) {
  const a = (s / 100) * Math.min(l / 100, 1 - l / 100);
  /** @param {number} n */
  const channel = (n) => {
    const k = (n + h / 30) % 12;
    const c = l / 100 - a * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(c * 255)
      .toString(16)
      .padStart(2, "0");
  };
  return `#${channel(0)}${channel(8)}${channel(4)}`;
}

// `count` colours for the rainbow, the first ones the most distinct.
/**
 * @param {number} count
 * @returns {string[]}
 */
function graphRainbowPalette(count) {
  const colours = [];
  for (let i = 0; i < count; i++) {
    const [h, s, l] = /** @type {[number, number, number]} */ (
      GRAPH_RAINBOW_HUES[i % GRAPH_RAINBOW_HUES.length]
    );
    const shade = /** @type {number} */ (
      GRAPH_RAINBOW_SHADES[Math.floor(i / GRAPH_RAINBOW_HUES.length) % GRAPH_RAINBOW_SHADES.length]
    );
    // Past every shade, nudge the hue so no two sources share a colour.
    const turn = Math.floor(i / (GRAPH_RAINBOW_HUES.length * GRAPH_RAINBOW_SHADES.length));
    colours.push(graphHslHex(h + turn * 7, s, l + shade));
  }
  return colours;
}
window.graphRainbowPalette = graphRainbowPalette;

// Source name -> its index into the palette, by sorted position.
/**
 * @param {string[]} sources
 * @returns {Map<string, number>}
 */
function graphRainbowIndexes(sources) {
  return new Map(
    [...new Set(sources)]
      .sort(byCodeUnit)
      .map((name, i) => /** @type {[string, number]} */ ([name, i])),
  );
}
window.graphRainbowIndexes = graphRainbowIndexes;
// Independent display-state highlights (never resolution inputs):
// outdated = Pin below the line's latest GA within the same major (a Pin to a
//   superseded Snapshot included);
// breakingOutdated = Pin a whole major behind it — the same binary "outdated"
//   before, which made one patch behind and three majors behind look identical;
// snapshot = Pin currently served from a Snapshot.
window.graphHighlightFilters = {
  outdated: false,
  breakingOutdated: false,
  snapshot: false,
};
// Which stream the graph shows (ADR-0004/0005): 'dev' is the classic
// latest-activity view; 'main' draws the trunk pin set; 'branch' draws one
// sanshain-branch's graph (window.graphBranchName / window.graphBranchPins).
window.graphStreamView = "dev";
window.graphBranchName = null;
window.graphBranchPins = [];
// Timeline (ADR-0005): null = now; otherwise the selected instant, with the
// fetched at-date pins overriding the live sets.
window.graphTimelineAt = null;
window.graphTimelinePins = null;
window.graphTimelineDates = [];
window.graphTimelineMarks = {};
window.graphUserPermissions = [];
// Periphery (#46) of the main/branch view at the timeline position, fetched
// per scope; the dev view reads the report's own set instead.
window.graphScopePeriphery = null;
// The scope's producers with their version lines and its harvested
// subscriptions at the timeline position (GET /admin/graph/scope), fetched per
// view and instant like the periphery.
window.graphScopeData = null;
// san-1076: the retired systems the current view marks with a skull.
window.graphRetiredNodes = new Set();

// A Peripheral Resource node (or a missing component, ADR-0010) is keyed by
// its full Backstage ref; it is shown as `name`, or `namespace/name` outside
// the default namespace.
/** @param {string} ref */
function graphPeripheralLabel(ref) {
  const rest = ref.replace(/^(resource|component):/, "");
  return rest.startsWith("default/") ? rest.slice("default/".length) : rest;
}
window.graphPeripheralLabel = graphPeripheralLabel;

// Fetch the periphery of the current main/branch view at the current
// timeline position. A past instant gets the periphery as it was then —
// today's set must never be drawn onto a reconstructed graph.
/**
 * @param {string} view
 * @param {string | null} branchName Named in the branch view.
 * @param {string | null} at
 * @returns {Promise<GraphPeripheralDependency[] | null>}
 */
async function graphFetchScopePeriphery(view, branchName, at) {
  if (view === "dev") return null;
  let scope = view === "main" ? "main" : /** @type {string} */ (branchName);
  if (at) scope += `@${at}`;
  try {
    const res = await apiCall(`/admin/periphery?scope=${encodeURIComponent(scope)}`);
    return res.ok ? /** @type {GraphPeripheralDependency[]} */ (await res.json()) : [];
  } catch (e) {
    console.warn("Could not load the periphery:", e);
    return [];
  }
}

// Fetch the scope data of the current view at the current timeline position:
// its producers with their version lines, its harvested subscriptions
// (dev = all, live main = trunk-flagged, anything else = none) and the
// context of every system that pushed a catalog-info (#48).
/**
 * @param {string} view
 * @param {string | null} branchName Named in the branch view.
 * @param {string | null} at
 * @returns {Promise<GraphScopeData>}
 */
async function graphFetchScopeData(view, branchName, at) {
  let scope =
    view === "dev" ? "dev" : view === "main" ? "main" : /** @type {string} */ (branchName);
  if (at && view !== "dev") scope += `@${at}`;
  /** @type {GraphScopeData} */
  const empty = { producers: [], harvested_subscriptions: [], systems: {} };
  try {
    const res = await apiCall(`/admin/graph/scope?scope=${encodeURIComponent(scope)}`);
    return res.ok ? /** @type {GraphScopeData} */ (await res.json()) : empty;
  } catch (e) {
    console.warn("Could not load the graph scope:", e);
    return empty;
  }
}
window.graphFetchScopeData = graphFetchScopeData;

// Per (service, api_type): the newest trunk-marked version of the line —
// what the main view labels producers with and checks conflicts against.
/**
 * @param {GraphReportLike} report
 * @returns {Map<string, string>}
 */
function graphTrunkVersionMap(report) {
  /** @type {Map<string, string>} */
  const map = new Map();
  (report.services_detailed ?? []).forEach((svc) => {
    (svc.versions ?? []).forEach((v) => {
      if (!v.trunk_provided_at) return;
      const key = `${svc.name}|${(v.api_type || "openapi").toLowerCase()}`;
      const existing = map.get(key);
      if (!existing || _graphCompareSemver(v.version, existing) > 0) {
        map.set(key, v.version);
      }
    });
  });
  return map;
}
window.graphTrunkVersionMap = graphTrunkVersionMap;

const GRAPH_OUTDATED_COLOR = "#f43f5e";
const GRAPH_SNAPSHOT_COLOR = "#f59e0b";
// A major behind is a different kind of problem, so it gets its own colour.
const GRAPH_BREAKING_OUTDATED_COLOR = "#be123c";

/**
 * @param {string | number | null} a A version; anything else is read as its text.
 * @param {string | number | null} b
 * @returns {number}
 */
function _graphCompareSemver(a, b) {
  const pa = String(a)
    .split(".")
    .map((n) => Number.parseInt(n, 10) || 0);
  const pb = String(b)
    .split(".")
    .map((n) => Number.parseInt(n, 10) || 0);
  for (let i = 0; i < 3; i++) {
    if ((pa[i] ?? 0) !== (pb[i] ?? 0)) return (pa[i] ?? 0) - (pb[i] ?? 0);
  }
  return 0;
}

// Latest GA per version line, from the Producer listing that rides along in
// report.services_detailed: Map "producer|api_type" -> "x.y.z" (absent when
// the line has no GA yet).
/**
 * @param {GraphReportLike} report
 * @returns {Map<string, string>}
 */
function graphLatestGaMap(report) {
  /** @type {Map<string, string>} */
  const map = new Map();
  (report.services_detailed ?? []).forEach((svc) => {
    (svc.versions ?? []).forEach((v) => {
      if (v.stability !== "ga") return;
      const key = `${svc.name}|${(v.api_type || "openapi").toLowerCase()}`;
      const cur = map.get(key);
      if (!cur || _graphCompareSemver(v.version, cur) > 0) map.set(key, v.version);
    });
  });
  return map;
}

// A Pin to a Snapshot whose version is below the latest GA of its line is
// "superseded": the GA it should move to, or null. Such a Pin is Outdated (or
// Major behind) like any Pin below the latest GA, and says so in the tooltip.
/**
 * @param {Pick<GraphEdge, "stability" | "service" | "api_type" | "version">} d
 * @param {Map<string, string>} latestGaMap
 * @returns {string | null}
 */
function graphSupersededBy(d, latestGaMap) {
  if (d.stability !== "snapshot") return null;
  const latestGa = latestGaMap.get(`${d.service}|${(d.api_type || "openapi").toLowerCase()}`);
  return latestGa && _graphCompareSemver(d.version, latestGa) < 0 ? latestGa : null;
}
window.graphSupersededBy = graphSupersededBy;

// Per aggregated edge ("client-->service"): does any dependency on it carry an
// Outdated or Snapshot-pinned Pin? Map key -> { outdated, snapshot }.
/**
 * @param {GraphReportLike} report
 * @param {Map<string, string>} latestGaMap
 * @param {Map<string, string> | null} [trunkVersionMap] Given in the main view only.
 * @returns {Map<string, GraphEdgeFlags>}
 */
function graphEdgeFlags(report, latestGaMap, trunkVersionMap) {
  /** @type {Map<string, GraphEdgeFlags>} */
  const flags = new Map();
  // Staleness and major-lag are statements about *now*: both are measured
  // against today's boundary and today's trunk versions. A reconstructed past
  // graph must not be judged by them, or every historical edge reads as
  // forgotten and conflicts appear against versions that did not yet exist.
  const historical = !!window.graphTimelineAt;
  const staleBefore = trunkVersionMap && !historical ? report.trunk_stale_before : null;
  const conflictMap = historical ? null : trunkVersionMap;
  (report.dependency_graph ?? []).forEach((d) => {
    const key = `${d.client}-->${d.service}`;
    if (!flags.has(key))
      flags.set(key, {
        outdated: false,
        breakingOutdated: false,
        snapshot: false,
        conflict: false,
        stale: false,
      });
    const f = /** @type {GraphEdgeFlags} */ (flags.get(key));
    if (d.retired_target) f.retired = true;
    // Harvested subscriptions (#6) are version-less consumer edges: no version
    // to be outdated/behind, and no last_required_at to be stale. Skip the
    // version-based classification for them.
    if (d.harvested) return;
    // Peripheral edges (#46) carry no version either.
    if (d.peripheral) return;
    // Main view: a pin not refreshed since half the trunk TTL is a
    // forgotten thing — shown as such before the cleanup culls it.
    if (staleBefore && d.last_required_at && d.last_required_at < staleBefore) f.stale = true;
    // Branch view: the pinned version no longer exists (deleted) — dangling
    // until the number is re-provided.
    if (d.dangling) f.dangling = true;
    if (d.stability === "snapshot") f.snapshot = true;
    const typeKey = `${d.service}|${(d.api_type || "openapi").toLowerCase()}`;
    const latestGa = latestGaMap.get(typeKey);
    if (latestGa && _graphCompareSemver(d.version, latestGa) < 0) {
      // Two tiers: behind within the same major is an upgrade waiting to
      // happen; a whole major behind means the contract moved underneath.
      // An edge that came this far has a version: the two kinds without one returned above.
      if (Number.parseInt(/** @type {string} */ (d.version), 10) < Number.parseInt(latestGa, 10))
        f.breakingOutdated = true;
      else f.outdated = true;
    }
    // Main view: a pin a whole major behind the producer's trunk version is a
    // conflict, drawn loud (ADR-0004).
    if (conflictMap) {
      const trunkV = conflictMap.get(typeKey);
      if (
        trunkV &&
        Number.parseInt(/** @type {string} */ (d.version), 10) < Number.parseInt(trunkV, 10)
      )
        f.conflict = true;
    }
  });
  return flags;
}
window.graphLatestGaMap = graphLatestGaMap;
window.graphEdgeFlags = graphEdgeFlags;

function updateHighlightButtons() {
  /** @type {[string, keyof GraphHighlightFilters, string][]} */
  const styles = [
    ["highlight-outdated", "outdated", "bg-rose-500 text-white"],
    ["highlight-breaking-outdated", "breakingOutdated", "bg-rose-800 text-white"],
    ["highlight-snapshot", "snapshot", "bg-amber-500 text-white"],
  ];
  for (const [id, filter, activeClasses] of styles) {
    const btn = document.getElementById(id);
    if (!btn) continue;
    // nowrap: three toggles with multi-word labels otherwise wrap mid-label.
    btn.className = window.graphHighlightFilters[filter]
      ? `px-2.5 py-1.5 whitespace-nowrap ${activeClasses} font-medium`
      : "px-2.5 py-1.5 whitespace-nowrap bg-white text-slate-600 hover:bg-slate-50 font-medium";
  }
}
window.updateHighlightButtons = updateHighlightButtons;

/** @param {keyof GraphHighlightFilters} filter */
function toggleHighlightFilter(filter) {
  window.graphHighlightFilters[filter] = !window.graphHighlightFilters[filter];
  updateHighlightButtons();
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition -- The page script always defines this function; the guard is kept so that the served script does not change.
  if (window.updateGraphUrl) window.updateGraphUrl(true);
  // Mermaid encodes the highlight in its generated code, so it needs a full
  // redraw; the custom renderer just restyles in place.
  const mode = typeof currentGraphMode !== "undefined" ? currentGraphMode : "custom";
  if (mode === "custom") {
    applyGraphHighlights();
  } else {
    redrawGraph();
  }
}
window.toggleHighlightFilter = toggleHighlightFilter;

// Restyle the rendered custom graph for the active highlight toggles: matching
// edges get their highlight color, everything else is dimmed. With both
// toggles off every element returns to its base styling.
function applyGraphHighlights() {
  const nodes = window._graphNodeElements;
  const edges = window._graphEdgeElements;
  if (!nodes || !edges) return;

  const { outdated, breakingOutdated, snapshot } = window.graphHighlightFilters;
  if (!outdated && !breakingOutdated && !snapshot) {
    edges.forEach((els) => {
      els.path.style.opacity = "1";
      els.path.setAttribute("stroke", /** @type {string} */ (els.path.dataset.baseStroke));
      els.path.setAttribute("stroke-width", /** @type {string} */ (els.path.dataset.baseWidth));
    });
    nodes.forEach((el) => {
      el.style.opacity = "1";
    });
    return;
  }

  /** @type {Set<string | undefined>} */
  const litNodes = new Set();
  edges.forEach((els, key) => {
    const isOutdated = outdated && els.path.dataset.outdated === "1";
    const isBreaking = breakingOutdated && els.path.dataset.breakingOutdated === "1";
    const isSnapshot = snapshot && els.path.dataset.snapshot === "1";
    if (isOutdated || isBreaking || isSnapshot) {
      els.path.style.opacity = "1";
      const lit = isBreaking
        ? GRAPH_BREAKING_OUTDATED_COLOR
        : isOutdated
          ? GRAPH_OUTDATED_COLOR
          : GRAPH_SNAPSHOT_COLOR;
      els.path.setAttribute("stroke", lit);
      els.path.setAttribute("stroke-width", "3");
      const [from, to] = key.split("-->");
      litNodes.add(from);
      litNodes.add(to);
    } else {
      els.path.style.opacity = "0.12";
      els.path.setAttribute("stroke", /** @type {string} */ (els.path.dataset.baseStroke));
      els.path.setAttribute("stroke-width", /** @type {string} */ (els.path.dataset.baseWidth));
    }
  });
  nodes.forEach((el, name) => {
    el.style.opacity = litNodes.has(name) ? "1" : "0.2";
  });
}
window.applyGraphHighlights = applyGraphHighlights;

// ── Redraw Coordinator ───────────────────────────────────────────────

// The main and branch views draw only their scope's periphery, which trunk
// catalog pushes fill. When that scope holds none, the Periphery button has
// nothing to hide: it is greyed out and says why. `null` is the dev view or a
// scope still loading, never greyed.
const GRAPH_NO_PERIPHERY_TITLE =
  "No periphery in this view: catalog pushes reach main only from trunk builds";
function graphSyncPeripheryButton() {
  const btn = /** @type {HTMLButtonElement | null} */ (document.getElementById("filter-periphery"));
  if (!btn) return;
  btn.dataset.title ??= btn.title;
  const empty =
    window.graphStreamView !== "dev" &&
    Array.isArray(window.graphScopePeriphery) &&
    window.graphScopePeriphery.length === 0;
  btn.disabled = empty;
  btn.classList.toggle("opacity-50", empty);
  btn.classList.toggle("cursor-not-allowed", empty);
  btn.title = empty ? GRAPH_NO_PERIPHERY_TITLE : btn.dataset.title;
}
window.graphSyncPeripheryButton = graphSyncPeripheryButton;

function redrawGraph() {
  graphSyncPeripheryButton();
  if (typeof lastGraphReport === "undefined" || !lastGraphReport) return;

  const mode = typeof currentGraphMode !== "undefined" ? currentGraphMode : "custom";
  const direction = typeof currentGraphDirection !== "undefined" ? currentGraphDirection : "TB";

  // The report was just checked, so the filtered one is not null either.
  const filteredReport = /** @type {GraphFilteredReport} */ (getFilteredReport(lastGraphReport));

  const customSvg = /** @type {SVGSVGElement | null} */ (
    /** @type {unknown} */ (document.getElementById("custom-graph"))
  );
  const mermaidDiv = document.getElementById("mermaid-graph");

  if (
    mode === "custom" &&
    customSvg &&
    window.graphLevel === "domains" &&
    // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition -- graph-domains.js always defines this function; the guard is kept so that the served script does not change.
    window.renderDomainGraph
  ) {
    window.renderDomainGraph(filteredReport, customSvg, direction);
  } else if (mode === "custom" && customSvg) {
    // The domain view's own zoom and pan handlers go with it.
    for (const handler of /** @type {const} */ (["onmousemove", "onmouseup", "onmouseleave"])) {
      customSvg[handler] = null;
    }
    customSvg.dataset.level = "services";
    renderCustomGraph(filteredReport, customSvg, direction);
  } else if (mermaidDiv) {
    // renderGraph is defined in service.html and it uses lastGraphReport globally.
    // We should change it to accept a report parameter if possible,
    // but for now we can temporarily swap lastGraphReport or just accept it's only for custom graph.
    // User asked to "redraw the graph", implying it should work for all modes.

    // Actually, Mermaid renderGraph takes a second parameter for detailed mode.
    // Let's modify service.html's renderGraph to accept report as first arg.
    if (typeof renderGraph === "function") {
      void renderGraph(filteredReport, mode === "detailed");
    }
  }
}
window.redrawGraph = redrawGraph;

// ── Provides/requires badges ──────────────────────────────────────
// One fixed reading order in both renderers: REST, gRPC, messaging.
const GRAPH_BADGE_ORDER = ["rest", "grpc", "msg"];
/** @type {Record<string, string>} */
const GRAPH_BADGE_LABELS = { rest: "REST", grpc: "gRPC", msg: "MSG" };

/**
 * @param {string} apiType
 * @returns {string | null}
 */
function graphBadgeKind(apiType) {
  const t = (apiType || "openapi").toLowerCase();
  if (t === "openapi") return "rest";
  if (t === "proto") return "grpc";
  if (t === "asyncapi") return "msg";
  return null;
}

// Per node: what it provides and how it requires others, derived live for
// the current view and instant — the sticky service_tags table plays no part.
// Provides come from the producer's version lines in the view's scope at the
// viewed instant (GET /admin/graph/scope): dev = every line, main = trunk's
// member versions, a branch = its member and pinned versions. Requires come
// from the node's own outgoing edges (harvested subscriptions are messaging);
// Peripheral Resources provide the hexagon.
// Returns Map node -> { provides: [...], requires: [...] }.
/**
 * @param {GraphReportLike} report Not read: the scope data and the edges say it all.
 * @param {GraphEdge[]} deps
 * @returns {Map<string, GraphNodeBadges>}
 */
function graphNodeBadges(report, deps) {
  /** @type {Map<string, Set<string>>} */
  const provides = new Map();
  /** @type {Map<string, Set<string>>} */
  const requires = new Map();
  /**
   * @param {Map<string, Set<string>>} map
   * @param {string} node
   * @param {string | null} kind
   */
  const add = (map, node, kind) => {
    if (!kind) return;
    if (!map.has(node)) map.set(node, new Set());
    /** @type {Set<string>} */ (map.get(node)).add(kind);
  };
  (window.graphScopeData?.producers ?? []).forEach((p) => {
    (p.versions ?? []).forEach((v) => {
      add(provides, p.name, graphBadgeKind(v.api_type));
    });
  });
  deps.forEach((d) => {
    if (d.peripheral) {
      if (!d.missing_component) add(provides, d.service, "resource");
      return;
    }
    if (d.topic_edge) {
      if (d.badge_requires) add(requires, d.badge_requires, graphBadgeKind("asyncapi"));
      return;
    }
    add(requires, d.client, graphBadgeKind(d.api_type));
  });
  /** @param {Set<string> | undefined} set */
  const ordered = (set) =>
    set ? [...GRAPH_BADGE_ORDER, "resource"].filter((k) => set.has(k)) : [];
  const nodes = new Set([...provides.keys(), ...requires.keys()]);
  /** @type {Map<string, GraphNodeBadges>} */
  const result = new Map();
  nodes.forEach((n) =>
    result.set(n, { provides: ordered(provides.get(n)), requires: ordered(requires.get(n)) }),
  );
  return result;
}
window.graphNodeBadges = graphNodeBadges;

// The mermaid renderer's second label line: "▲ REST · MSG   ▼ gRPC"
// (▲ provides, ▼ requires); a side without badges is left out.
/** @param {GraphNodeBadges | undefined} badges */
function graphBadgeLine(badges) {
  if (!badges) return "";
  /**
   * @param {string} arrow
   * @param {string[]} kinds
   */
  const side = (arrow, kinds) => {
    const labels = kinds.filter((k) => GRAPH_BADGE_LABELS[k]).map((k) => GRAPH_BADGE_LABELS[k]);
    return labels.length ? `${arrow} ${labels.join(" · ")}` : "";
  };
  return [side("▲", badges.provides), side("▼", badges.requires)].filter(Boolean).join("   ");
}
window.graphBadgeLine = graphBadgeLine;

// 24x24 line icons (stroke only) for the badges.
/** @type {Record<string, [string, Record<string, string>][]>} */
const GRAPH_BADGE_ICONS = {
  rest: [
    ["path", { d: "M9 4c-2 0-3 1-3 3v2c0 1.5-1 2.5-2.5 3C5 12.5 6 13.5 6 15v2c0 2 1 3 3 3" }],
    ["path", { d: "M15 4c2 0 3 1 3 3v2c0 1.5 1 2.5 2.5 3-1.5.5-2.5 1.5-2.5 3v2c0 2-1 3-3 3" }],
  ],
  msg: [
    ["rect", { x: "3", y: "6", width: "18", height: "13", rx: "2" }],
    ["path", { d: "M3.5 7l8.5 6.5L20.5 7" }],
  ],
  grpc: [
    ["path", { d: "M4 9h14M14 5l4 4-4 4" }],
    ["path", { d: "M20 15H6M10 11l-4 4 4 4" }],
  ],
  resource: [["path", { d: "M12 3l7.8 4.5v9L12 21l-7.8-4.5v-9z" }]],
};

// One badge: a provides badge is solid (dark circle, white ring and icon), a
// requires badge outlined (white circle, dark ring and icon).
/**
 * @param {SVGElement} parent
 * @param {string} side
 * @param {string} kind
 * @param {number} cx
 * @param {number} cy
 */
function graphDrawBadge(parent, side, kind, cx, cy) {
  const ns = "http://www.w3.org/2000/svg";
  const solid = side === "provides";
  const dark = "#1e293b";
  const g = document.createElementNS(ns, "g");
  g.dataset.badge = `${side}-${kind}`;
  const circle = document.createElementNS(ns, "circle");
  circle.setAttribute("cx", String(cx));
  circle.setAttribute("cy", String(cy));
  circle.setAttribute("r", solid ? "11" : "10");
  circle.setAttribute("fill", solid ? dark : "#fff");
  circle.setAttribute("stroke", solid ? "#fff" : dark);
  circle.setAttribute("stroke-width", "2");
  g.appendChild(circle);
  const size = solid ? 13 : 12;
  const icon = document.createElementNS(ns, "g");
  icon.setAttribute(
    "transform",
    `translate(${String(cx - size / 2)},${String(cy - size / 2)}) scale(${String(size / 24)})`,
  );
  icon.setAttribute("fill", "none");
  icon.setAttribute("stroke", solid ? "#fff" : dark);
  icon.setAttribute("stroke-width", "2.2");
  icon.setAttribute("stroke-linecap", "round");
  icon.setAttribute("stroke-linejoin", "round");
  (GRAPH_BADGE_ICONS[kind] ?? []).forEach(([tag, attrs]) => {
    const el = document.createElementNS(ns, tag);
    Object.entries(attrs).forEach(([k, v]) => {
      el.setAttribute(k, v);
    });
    icon.appendChild(el);
  });
  g.appendChild(icon);
  parent.appendChild(g);
}

// The node an unowned harvested subscription points at: the channel name with
// a question mark, drawn in the missing-node style by both renderers.
/** @param {string} channel */
function graphUnownedChannelNode(channel) {
  return `${channel} ?`;
}
window.graphUnownedChannelNode = graphUnownedChannelNode;

// Topic explode (the Topics switch): every AsyncAPI channel is one node,
// keyed `topic:<channel>`, and each messaging edge becomes a pair through it
// in the direction the data flows: publisher → topic → subscriber. `method`
// is the provider's operation, so PUB means the Producer publishes and the
// Consumer subscribes, SUB the other way round; a harvested subscription is
// the Consumer subscribing to the owner's channel, or to nobody's, in which
// case the topic node stands unowned. The Consumer's edge keeps the pin
// (`flag_key` names the original edge for the highlights) and its requires
// badge (`badge_requires`); the publishing edge carries neither. Edges of
// every other type pass through unchanged. `declared` are the channels the
// drawn producers publish that nobody requires (see
// graphDeclaredChannelEdges): already producer → topic, they join as they are.
/** @param {string} channel */
function graphTopicNode(channel) {
  return `topic:${channel}`;
}
window.graphTopicNode = graphTopicNode;

/**
 * @param {GraphEdge[]} deps
 * @param {GraphEdge[]} [declared]
 * @returns {GraphEdge[]}
 */
function graphExplodeTopics(deps, declared = []) {
  /** @type {GraphEdge[]} */
  const out = [];
  /** @type {Set<string>} */
  const seen = new Set();
  /** @param {GraphEdge} edge */
  const push = (edge) => {
    const key = `${edge.client}-->${edge.service}`;
    if (seen.has(key)) return;
    seen.add(key);
    out.push(edge);
  };
  deps.forEach((d) => {
    if ((d.api_type || "").toLowerCase() !== "asyncapi") {
      out.push(d);
      return;
    }
    const topic = graphTopicNode(d.path);
    const original = `${d.client}-->${d.service}`;
    const base = {
      ...d,
      unfulfilled: false,
      topic_edge: true,
      flag_key: null,
      badge_requires: null,
    };
    if (d.harvested) {
      if (!d.unfulfilled) push({ ...base, client: d.service, service: topic });
      push({
        ...base,
        client: topic,
        service: d.client,
        badge_requires: d.client,
        topic_unowned: !!d.unfulfilled,
      });
      return;
    }
    if ((d.method || "").toUpperCase() === "SUB") {
      // The Producer subscribes: the Consumer publishes into the topic.
      push({
        ...base,
        client: d.client,
        service: topic,
        flag_key: original,
        badge_requires: d.client,
      });
      push({ ...base, client: topic, service: d.service });
      return;
    }
    push({ ...base, client: d.service, service: topic });
    push({
      ...base,
      client: topic,
      service: d.client,
      flag_key: original,
      badge_requires: d.client,
    });
  });
  declared.forEach(push);
  return out;
}

// The Topics switch's channels nobody requires: every channel the version a
// view shows of a drawn producer publishes (the scope data's `channels`),
// as a producer → topic edge. Only producers already in the graph or its
// "(unrequired)" box, so focus and the other filters keep their say; none
// when messaging is filtered out or only cycles are shown.
/**
 * @param {GraphScopeData | null} scopeData
 * @param {GraphEdge[]} deps
 * @param {GraphScopeProducer[]} unrequired
 * @returns {GraphEdge[]}
 */
function graphDeclaredChannelEdges(scopeData, deps, unrequired) {
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition, @typescript-eslint/prefer-optional-chain, @typescript-eslint/no-unnecessary-boolean-literal-compare -- The filters are always set by now; the guard is kept so that the served script does not change.
  if (window.graphProtocolFilters && window.graphProtocolFilters.asyncapi === false) return [];
  if (window.graphRedrawMode === "circular") return [];
  const drawn = new Set(unrequired.map((p) => p.name));
  deps.forEach((d) => {
    drawn.add(d.client);
    drawn.add(d.service);
  });
  /** @type {GraphEdge[]} */
  const edges = [];
  (scopeData?.producers ?? []).forEach((producer) => {
    if (!drawn.has(producer.name)) return;
    (producer.versions ?? []).forEach((line) => {
      if ((line.api_type || "").toLowerCase() !== "asyncapi") return;
      (line.channels ?? []).forEach((c) => {
        if ((c.method || "").toUpperCase() !== "PUB") return;
        edges.push({
          api_type: "asyncapi",
          client: producer.name,
          service: graphTopicNode(c.channel),
          version: line.version,
          stability: line.stability,
          path: c.channel,
          method: "PUB",
          deprecated: false,
          topic_edge: true,
          declared_channel: true,
          flag_key: null,
          badge_requires: null,
        });
      });
    });
  });
  return edges;
}
window.graphDeclaredChannelEdges = graphDeclaredChannelEdges;
window.graphExplodeTopics = graphExplodeTopics;

// The "(unrequired)" box members: producers of the scope with no service edge
// (nobody requires them, they require nothing, no harvested subscription) and
// no resource edge. `deps` must be the scope's edges before any filter, or
// hiding a protocol would push its producers into the box.
/**
 * @param {GraphScopeProducer[] | null | undefined} producers
 * @param {GraphEdge[]} deps
 * @returns {GraphScopeProducer[]}
 */
function graphUnrequiredMembers(producers, deps) {
  /** @type {Set<string>} */
  const connected = new Set();
  deps.forEach((d) => {
    connected.add(d.client);
    if (!d.peripheral) connected.add(d.service);
  });
  return (producers ?? []).filter((p) => !connected.has(p.name));
}
window.graphUnrequiredMembers = graphUnrequiredMembers;

// A chip's version-line line: "openapi 1.4.0 ga · asyncapi 0.3.0 snapshot".
/** @param {GraphScopeVersionLine[] | undefined} versions */
function graphVersionLinesText(versions) {
  return (versions ?? [])
    .map((v) => `${v.api_type} ${v.version} ${(v.stability ?? "") || "deleted"}`)
    .join(" · ");
}
window.graphVersionLinesText = graphVersionLinesText;

// When a producer was last provided: the latest of its lines' provides.
/**
 * The order a bare sort() gives strings (by code unit), said out loud.
 * @param {string} a
 * @param {string} b
 * @returns {number}
 */
function graphByCodeUnit(a, b) {
  if (a < b) return -1;
  return a > b ? 1 : 0;
}

/** @param {GraphScopeVersionLine[] | undefined} versions */
function graphLastProvided(versions) {
  const stamps = (versions ?? []).flatMap((v) => (v.last_provided_at ? [v.last_provided_at] : []));
  return stamps.length ? stamps.sort(graphByCodeUnit).pop() : null;
}
window.graphLastProvided = graphLastProvided;

// The node panel's provides/requires rows, from the same badges the renderer
// draws (never from the sticky service_tags table).
/** @param {GraphNodeBadges | undefined} badges */
function graphBadgeSummaryHtml(badges) {
  /** @param {string} k One of the badge kinds, each of which has a label. */
  const label = (k) =>
    k === "resource" ? "Resource" : /** @type {string} */ (GRAPH_BADGE_LABELS[k]);
  /**
   * @param {string} title
   * @param {string[]} kinds
   * @param {boolean} solid
   */
  const row = (title, kinds, solid) =>
    kinds.length
      ? `<div class="flex flex-wrap items-center gap-1.5 mt-1" data-panel="${title.toLowerCase()}"><span class="text-[10px] text-slate-400 w-14">${title}</span>${kinds
          .map(
            (k) =>
              `<span class="px-1.5 py-0.5 rounded-sm text-[10px] ${solid ? "bg-slate-200 text-slate-900" : "bg-slate-800 text-slate-200 border border-slate-500"}">${_graphEscapeHtml(label(k))}</span>`,
          )
          .join("")}</div>`
      : "";
  const b = badges ?? { provides: [], requires: [] };
  return row("Provides", b.provides, true) + row("Requires", b.requires, false);
}
window.graphBadgeSummaryHtml = graphBadgeSummaryHtml;

/**
 * @param {GraphReportLike | null | undefined} report
 * @returns {GraphFilteredReport | null}
 */
function getFilteredReport(report) {
  if (!report) return null;
  let deps = [...(report.dependency_graph ?? [])];
  let missing = report.missing_endpoints;

  // Pin-set views show the version line's stored stability, looked up from
  // the report's detailed services (a dangling pin's line is gone → "ga").
  /** @param {GraphPin} t */
  const stabilityOf = (t) => {
    const svc = (report.services_detailed ?? []).find((s) => s.name === t.service);
    const v = svc
      ? (svc.versions ?? []).find(
          (x) =>
            x.version === t.version &&
            (x.api_type || "openapi").toLowerCase() === (t.api_type || "openapi").toLowerCase(),
        )
      : null;
    return v ? v.stability : "ga";
  };
  /**
   * @param {GraphPin} t
   * @returns {GraphEdge}
   */
  const pinAsDep = (t) => ({
    api_type: t.api_type,
    client: t.client,
    service: t.service,
    version: t.version,
    stability: stabilityOf(t),
    path: t.path,
    method: t.method,
    deprecated: false,
    last_required_at: t.last_required_at,
    dangling: !!t.dangling,
  });

  // Branch view (ADR-0005): the edges are the branch's pin set, dangling
  // references included; overlays are dev-view data. The circular/focus/
  // protocol filters below apply to pin sets like to any other view.
  if (window.graphStreamView === "branch") {
    deps = (window.graphTimelinePins ?? window.graphBranchPins ?? []).map(pinAsDep);
    missing = [];
  }

  // Main view (ADR-0004): the edges are the current trunk pin set, not the
  // accumulated dev activity; the missing-endpoints overlay is dev-view data.
  if (window.graphStreamView === "main") {
    deps = (window.graphTimelinePins ?? report.trunk_graph ?? []).map(pinAsDep);
    missing = [];
  }

  // Harvested AsyncAPI subscriptions (#6/ADR-0006): version-less consumer edges.
  // The scope data carries them scoped by the server to match the view (dev =
  // all, live main = trunk-only, anything else = none), so append them to
  // whichever deps we built. A subscription with no resolved owner (nobody provides the channel
  // yet) points at a missing node named after the channel, so the pending
  // consumption stays visible and every subscriber of that channel meets there.
  (window.graphScopeData?.harvested_subscriptions ?? []).forEach((h) => {
    deps.push({
      api_type: "asyncapi",
      client: h.client,
      service: (h.owner ?? "") || graphUnownedChannelNode(h.channel),
      version: null,
      stability: null,
      path: h.channel,
      method: "SUB",
      deprecated: false,
      harvested: true,
      unfulfilled: !h.owner,
    });
  });

  // Peripheral Resources (#46): edges from a system to what its Backstage
  // catalog-info lists under dependsOn — their own node kind, no version.
  const periphery =
    window.graphStreamView === "dev"
      ? (report.peripheral_dependencies ?? [])
      : (window.graphScopePeriphery ?? []);
  periphery.forEach((p) => {
    deps.push({
      api_type: "periphery",
      client: p.system,
      service: p.resource,
      version: null,
      stability: null,
      path: p.resource,
      method: "DEPENDS",
      deprecated: false,
      peripheral: true,
      // A `component:` ref no Sanshain system answers for (ADR-0010): drawn
      // as a missing component, not as a resource.
      missing_component: p.resource.startsWith("component:"),
    });
  });

  // san-1076: dev and main leave a retired system out, except as a Producer
  // a live Consumer still requires: that edge and node are drawn as a
  // warning. A sanshain-branch, and main at a past instant, show it as
  // recorded: retirement is today's state.
  /** @type {Set<string>} */
  const retired =
    window.graphStreamView === "branch" || window.graphTimelineAt
      ? new Set()
      : new Set(report.retired ?? []);
  window.graphRetiredNodes = new Set();
  if (retired.size > 0) {
    deps = deps
      .filter((d) => !retired.has(d.client))
      .map((d) => {
        if (!retired.has(d.service)) return d;
        window.graphRetiredNodes.add(d.service);
        return { ...d, retired_target: true };
      });
    missing = (missing ?? []).filter((m) => !retired.has(m.client));
  }

  // The "(unrequired)" box, decided on the scope's unfiltered edges; the
  // filters below then narrow its members on their own terms.
  let unrequired = graphUnrequiredMembers(window.graphScopeData?.producers, deps).filter(
    (p) => !retired.has(p.name),
  );

  // 1. Circular dependencies filter
  if (window.graphRedrawMode === "circular") {
    /** @type {Map<string, string[]>} */
    const adjMap = new Map();
    deps.forEach((d) => {
      if (!adjMap.has(d.client)) adjMap.set(d.client, []);
      if (!(/** @type {string[]} */ (adjMap.get(d.client)).includes(d.service)))
        /** @type {string[]} */ (adjMap.get(d.client)).push(d.service);
    });
    const cycleEdges = graphDetectCycles(adjMap);
    /** @type {Set<string | undefined>} */
    const cycleNodes = new Set();
    cycleEdges.forEach((e) => {
      const [from, to] = e.split("-->");
      cycleNodes.add(from);
      cycleNodes.add(to);
    });
    // Only keep edges where BOTH nodes are in a cycle
    deps = deps.filter((d) => cycleNodes.has(d.client) && cycleNodes.has(d.service));
    // Nothing in the box is part of a cycle.
    unrequired = [];
  }

  // 2. Focus filter (multi-service tag cloud)
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition -- The focus tags are always set by now; the guard is kept so that the served script does not change.
  if (window.graphFocusTags && window.graphFocusTags.length > 0) {
    /** @type {Set<string>} */
    const focusNodes = new Set();
    const tags = window.graphFocusTags.map((t) => t.toLowerCase());
    // The box keeps only the members a focus tag names; a named member also
    // narrows the edges like any other focused node.
    unrequired = unrequired.filter((p) => tags.includes(p.name.toLowerCase()));
    unrequired.forEach((p) => {
      focusNodes.add(p.name);
    });
    // `tag:<name>` (ADR-0010) focuses every system whose catalog context
    // carries the tag, plus their neighbours, like naming each of them.
    const systems = report.systems ?? {};
    for (const tag of window.graphFocusTags) {
      const target = tag.toLowerCase();
      if (target.startsWith("tag:")) {
        const wanted = target.slice(4).trim();
        const tagged = Object.keys(systems).filter((name) => {
          const context = /** @type {SystemContext} */ (systems[name]);
          return (context.tags ?? []).includes(wanted);
        });
        tagged.forEach((name) => {
          focusNodes.add(name);
          deps.forEach((d) => {
            if (d.client === name) focusNodes.add(d.service);
            if (d.service === name) focusNodes.add(d.client);
          });
        });
        continue;
      }
      // `product:<name>` (#76) focuses the Product's member systems, plus
      // their neighbours, like `tag:`. A member not in Sanshain has no node.
      if (target.startsWith("product:")) {
        const members = graphProductMembers(tag.slice(8).trim());
        members.forEach((name) => {
          if (!deps.some((d) => d.client === name || d.service === name)) return;
          focusNodes.add(name);
          deps.forEach((d) => {
            if (d.client === name) focusNodes.add(d.service);
            if (d.service === name) focusNodes.add(d.client);
          });
        });
        continue;
      }
      // `domain:<name>` focuses every service of the domain, plus their
      // neighbours: where a click in the domain view leads.
      if (target.startsWith("domain:")) {
        const wanted = target.slice(7).trim();
        const members = new Set(
          (report.services_detailed ?? [])
            .filter((s) => (s.domain ?? "").toLowerCase() === wanted)
            .map((s) => s.name),
        );
        deps.forEach((d) => {
          if (members.has(d.client) || members.has(d.service)) {
            focusNodes.add(d.client);
            focusNodes.add(d.service);
          }
        });
        continue;
      }
      const exactMatch = deps.find(
        (d) => d.client.toLowerCase() === target || d.service.toLowerCase() === target,
      );
      if (exactMatch) {
        const realName =
          exactMatch.client.toLowerCase() === target ? exactMatch.client : exactMatch.service;
        focusNodes.add(realName);
        deps.forEach((d) => {
          if (d.client === realName) focusNodes.add(d.service);
          if (d.service === realName) focusNodes.add(d.client);
        });
      }
    }
    if (focusNodes.size > 0) {
      deps = deps.filter((d) => focusNodes.has(d.client) && focusNodes.has(d.service));
    }
  }

  // 3. Protocol filter
  deps = deps.filter((d) => {
    const type = (d.api_type || "").toLowerCase();
    if (type === "openapi" && !window.graphProtocolFilters.openapi) return false;
    if (type === "asyncapi" && !window.graphProtocolFilters.asyncapi) return false;
    if (type === "proto" && !window.graphProtocolFilters.proto) return false;
    if (type === "periphery" && !window.graphProtocolFilters.periphery) return false;
    return true;
  });
  // A member stays while any of its API types is shown.
  unrequired = unrequired.filter((p) =>
    (p.versions ?? []).some((v) => window.graphProtocolFilters[v.api_type] !== false),
  );
  if (!window.graphProtocolFilters.unrequired) unrequired = [];

  return { ...report, dependency_graph: deps, missing_endpoints: missing, unrequired };
}
window.getFilteredReport = getFilteredReport;

/** @param {string} mode */
function setGraphRedrawMode(mode) {
  window.graphRedrawMode = mode;
  ["all", "circular"].forEach((m) => {
    const btn = document.getElementById(`graph-redraw-${m}`);
    if (btn) {
      btn.className =
        m === mode
          ? "px-3 py-1.5 bg-indigo-600 text-white font-medium"
          : "px-3 py-1.5 text-slate-600 hover:bg-slate-50 font-medium";
    }
  });
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition -- The page script always defines this function; the guard is kept so that the served script does not change.
  if (window.updateGraphUrl) window.updateGraphUrl(false);
  redrawGraph();
}
window.setGraphRedrawMode = setGraphRedrawMode;

// Switch between the dev, main and branch views (ADR-0004/0005). The legend is
// view-aware: entries carrying data-stream-only show only in their view.
// `at` opens the view at that instant (a shared link); `push` adds a history
// entry, which a switch by the user does and a restore from the address not.
/**
 * @param {string} view
 * @param {string | null} [at]
 * @param {boolean} [push]
 */
async function setStreamView(view, at = null, push = true) {
  window.graphStreamView = view;
  if (view !== "branch") {
    window.graphBranchName = null;
    const sel = /** @type {HTMLSelectElement | null} */ (
      document.getElementById("graph-branch-select")
    );
    if (sel) sel.value = "";
  }
  ["dev", "main"].forEach((v) => {
    const btn = document.getElementById(`stream-${v}`);
    if (btn) {
      btn.className =
        v === view
          ? "px-3 py-1.5 bg-indigo-600 text-white font-medium"
          : "px-3 py-1.5 text-slate-600 hover:bg-slate-50 font-medium";
    }
  });
  // Space-separated: a marker can belong to more than one view — a dangling
  // pin is drawn in both the main and the branch graph.
  /** @type {NodeListOf<HTMLElement>} */ (document.querySelectorAll("[data-stream-only]")).forEach(
    (el) => {
      const views = /** @type {string} */ (el.dataset.streamOnly).split(/\s+/);
      el.classList.toggle("hidden", !views.includes(view));
    },
  );
  window.graphTimelineAt = null;
  window.graphTimelineTarget = null;
  window.graphTimelinePins = null;
  window.graphScopePeriphery = null;
  window.graphScopeData = null;
  // A view switch outdates every timeline/periphery request still in flight.
  const token = (window._graphTimelineToken ?? 0) + 1;
  window._graphTimelineToken = token;
  if (push) {
    // A switch by the user wins over a view still being opened from the address.
    window._graphUserViewSwitches = (window._graphUserViewSwitches ?? 0) + 1;
    // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition -- The page script always defines this function; the guard is kept so that the served script does not change.
    if (window.updateGraphUrl) window.updateGraphUrl(true);
  }
  initTimelineSlider();
  await refreshTimeline(token);
  if (token !== window._graphTimelineToken) return;
  // A range ending before today opens at its right edge, the end of that day.
  const target = view === "dev" ? null : (at ?? "") || graphTimelineEdges().end;
  if (target) {
    await setTimelinePosition(target);
    return;
  }
  // One redraw once the scope's periphery and producers are both in: drawing
  // the pins first would show the box and badges of no scope at all.
  const [periphery, scopeData] = await Promise.all([
    graphFetchScopePeriphery(view, window.graphBranchName, null),
    graphFetchScopeData(view, window.graphBranchName, null),
  ]);
  if (token !== window._graphTimelineToken) return;
  window.graphScopePeriphery = periphery;
  window.graphScopeData = scopeData;
  redrawGraph();
}
window.setStreamView = setStreamView;

// ── Timeline (ADR-0005) ──────────────────────────────────────────────
// The slider spans the chosen range of UTC days evenly, one step per second;
// the change dates are ticks, and the handle snaps to the nearest one or to
// an edge. The left edge is 00:00 of the start day, the right edge "now" when
// the range ends today and the end of the end day otherwise.

const GRAPH_TIMELINE_DAY = /^\d{4}-\d{2}-\d{2}$/;

/** @param {Date} date */
function graphUtcDay(date) {
  return date.toISOString().slice(0, 10);
}
window.graphUtcDay = graphUtcDay;

// The default range: the last 3 months up to today, in UTC days.
function graphDefaultTimelineRange(now = new Date()) {
  const from = new Date(now.getTime());
  from.setUTCMonth(from.getUTCMonth() - 3);
  return { from: graphUtcDay(from), to: graphUtcDay(now) };
}
window.graphDefaultTimelineRange = graphDefaultTimelineRange;

// A real calendar day written YYYY-MM-DD (2026-02-30 is not).
/**
 * @param {unknown} day
 * @returns {boolean}
 */
function graphIsTimelineDay(day) {
  if (typeof day !== "string" || !GRAPH_TIMELINE_DAY.test(day)) return false;
  const parsed = new Date(`${day}T00:00:00Z`);
  return !Number.isNaN(parsed.getTime()) && graphUtcDay(parsed) === day;
}
window.graphIsTimelineDay = graphIsTimelineDay;

// The range on screen, and whether someone chose it: only a chosen range goes
// into the address, so a link without one opens on the viewer's last 3 months.
window.graphTimelineRange = graphDefaultTimelineRange();
window.graphTimelineRangeChosen = false;
// When the right edge was "now" at the last refresh.
window.graphTimelineNowMs = Date.now();

// The two edges as instants; `end` is null when the range reaches today.
function graphTimelineEdges(range = window.graphTimelineRange, now = new Date()) {
  return {
    start: `${range.from}T00:00:00Z`,
    end: range.to >= graphUtcDay(now) ? null : `${range.to}T23:59:59Z`,
  };
}
window.graphTimelineEdges = graphTimelineEdges;

// The snap stops along the slider, in seconds from the left edge: both edges
// and every change date strictly between them. The right edge's `at` is null
// when it stands for "now".
/**
 * One place the timeline handle snaps to.
 * @typedef {object} GraphTimelineStop
 * @property {number} secs Seconds from the left edge.
 * @property {string | null} at The instant; null stands for now.
 */

/**
 * @param {GraphTimelineRange} range
 * @param {string[]} dates
 * @param {number} nowMs
 * @returns {{ stops: GraphTimelineStop[], max: number }}
 */
function graphTimelineStops(range, dates, nowMs) {
  const { start, end } = graphTimelineEdges(range, new Date(nowMs));
  const startMs = Date.parse(start);
  const endMs = end ? Date.parse(end) : nowMs;
  const max = Math.max(0, Math.round((endMs - startMs) / 1000));
  /** @type {GraphTimelineStop[]} */
  const stops = [{ secs: 0, at: start }];
  for (const d of dates) {
    const secs = Math.round((Date.parse(d) - startMs) / 1000);
    if (secs > 0 && secs < max) stops.push({ secs, at: d });
  }
  stops.push({ secs: max, at: end });
  return { stops, max };
}
window.graphTimelineStops = graphTimelineStops;

/**
 * @param {GraphTimelineStop[]} stops
 * @param {number} secs
 * @returns {GraphTimelineStop}
 */
function graphNearestStop(stops, secs) {
  // The timeline always has its end stop, so there is a first one to start from.
  return stops.reduce(
    (best, s) => (Math.abs(s.secs - secs) < Math.abs(best.secs - secs) ? s : best),
    /** @type {GraphTimelineStop} */ (stops[0]),
  );
}
window.graphNearestStop = graphNearestStop;

function graphCurrentStops() {
  return graphTimelineStops(
    window.graphTimelineRange,
    window.graphTimelineDates,
    window.graphTimelineNowMs,
  );
}

// Where an instant sits on the slider; the right edge for "now".
/** @param {string | null} at */
function graphTimelineSecondsOf(at) {
  const { stops, max } = graphCurrentStops();
  if (!at) return max;
  // The first stop is the left edge, which always is an instant.
  const start = /** @type {string} */ (/** @type {GraphTimelineStop} */ (stops[0]).at);
  const secs = Math.round((Date.parse(at) - Date.parse(start)) / 1000);
  return Math.min(max, Math.max(0, secs));
}

/** @param {string | null} at */
function graphTimelineLabel(at) {
  return at ? at.slice(0, 16).replace("T", " ") : "now";
}

// The tooltip of a mark: its instant, then what changed then (san-1067).
/** @param {string} at */
function graphTimelineMarkTitle(at) {
  const mark = window.graphTimelineMarks[at];
  const lines = [`${graphTimelineLabel(at)} UTC`, ...(mark ? mark.changes : [])];
  if (mark && mark.more > 0) lines.push(`and ${String(mark.more)} more`);
  return lines.join("\n");
}
window.graphTimelineMarkTitle = graphTimelineMarkTitle;

// Move the handle and the label to `at` (null = the right edge).
/** @param {string | null} at */
function graphShowTimelinePosition(at) {
  const slider = /** @type {HTMLInputElement | null} */ (
    document.getElementById("graph-timeline-slider")
  );
  const label = document.getElementById("graph-timeline-label");
  if (slider) slider.value = String(graphTimelineSecondsOf(at));
  if (label) label.textContent = graphTimelineLabel(at);
}

const GRAPH_DAY_FIELD_OK = ["border-slate-300", "bg-white"];
const GRAPH_DAY_FIELD_BAD = ["border-red-500", "bg-red-50"];

/**
 * @param {HTMLElement} field
 * @param {boolean} valid
 */
function graphMarkDayField(field, valid) {
  field.classList.remove(...(valid ? GRAPH_DAY_FIELD_BAD : GRAPH_DAY_FIELD_OK));
  field.classList.add(...(valid ? GRAPH_DAY_FIELD_OK : GRAPH_DAY_FIELD_BAD));
  field.setAttribute("aria-invalid", valid ? "false" : "true");
}

// Bring the range fields, the slider's scale, its ticks, the handle and the
// Now button in line with the range and the change dates.
function syncTimelineControls() {
  const slider = /** @type {HTMLInputElement | null} */ (
    document.getElementById("graph-timeline-slider")
  );
  if (!slider) return;
  const { stops, max } = graphCurrentStops();
  slider.min = "0";
  slider.max = String(max);
  graphShowTimelinePosition(window.graphTimelineAt);
  const ticks = document.getElementById("graph-timeline-ticks");
  if (ticks) {
    ticks.replaceChildren();
    for (const stop of stops.slice(1, -1)) {
      const tick = document.createElement("span");
      tick.className = "absolute top-0 h-2 w-px bg-amber-500";
      tick.style.left = `${String(max ? (stop.secs / max) * 100 : 0)}%`;
      tick.title = graphTimelineMarkTitle(/** @type {string} */ (stop.at));
      ticks.appendChild(tick);
    }
  }
  const nowBtn = document.getElementById("graph-timeline-now");
  if (nowBtn) nowBtn.classList.toggle("hidden", graphTimelineEdges().end !== null);
  for (const [id, value] of /** @type {[string, string][]} */ ([
    ["graph-timeline-from", window.graphTimelineRange.from],
    ["graph-timeline-to", window.graphTimelineRange.to],
  ])) {
    const field = /** @type {HTMLInputElement | null} */ (document.getElementById(id));
    if (!field) continue;
    field.value = value;
    graphMarkDayField(field, true);
  }
}

// The rail's Timeline button (san-1080): dev has no timeline, so there the
// button is disabled and says why instead of toggling a bar that stays hidden.
/** @param {boolean} enabled */
function setGraphTimelineButton(enabled) {
  const button = /** @type {HTMLButtonElement | null} */ (
    document.getElementById("graph-timeline-button")
  );
  if (!button) return;
  const label = enabled
    ? "Timeline bar shown or hidden (b)"
    : "dev has no timeline: switch to main or a branch";
  button.disabled = !enabled;
  button.title = label;
  button.setAttribute("aria-label", label);
}

// Fetch the change dates of the view within the range and redraw the
// controls. A newer view switch, range change or position (a newer token)
// wins over this one.
async function refreshTimeline(token = window._graphTimelineToken) {
  const row = document.getElementById("graph-timeline-row");
  if (!row) return;
  const view = window.graphStreamView;
  setGraphTimelineButton(view !== "dev");
  if (view === "dev") {
    row.classList.add("hidden");
    window.graphTimelineAt = null;
    window.graphTimelineTarget = null;
    window.graphTimelinePins = null;
    return;
  }
  const range = window.graphTimelineRange;
  const base =
    view === "main"
      ? "/admin/trunk/timeline"
      : `/admin/branches/${encodeURIComponent(/** @type {string} */ (window.graphBranchName))}/timeline`;
  const from = encodeURIComponent(`${range.from}T00:00:00Z`);
  const to = encodeURIComponent(`${range.to}T23:59:59Z`);
  /** @type {GraphTimelineMark[]} */
  let marks = [];
  try {
    const res = await apiCall(`${base}?from=${from}&to=${to}`);
    marks = res.ok ? /** @type {GraphTimelineMark[]} */ (await res.json()) : [];
  } catch (e) {
    console.warn("Could not load the timeline:", e);
  }
  if (token !== window._graphTimelineToken) return;
  window.graphTimelineDates = marks.map((m) => m.at);
  window.graphTimelineMarks = Object.fromEntries(marks.map((m) => [m.at, m]));
  window.graphTimelineNowMs = Date.now();
  syncTimelineControls();
  // Greyed for those without release_ga (data-needs on the button), not hidden.
  row.classList.remove("hidden");
}

// Show the graph of the view at `at`, or the current graph for null ("now").
/** @param {string | null} at */
async function setTimelinePosition(at) {
  const token = (window._graphTimelineToken ?? 0) + 1;
  window._graphTimelineToken = token;
  // The instant asked for last, applied or still loading: a step or a drag
  // compares against it, not against the instant on screen.
  window.graphTimelineTarget = at;
  // The handle and label move at once; the graph follows when it loads.
  graphShowTimelinePosition(at);
  const view = window.graphStreamView;
  // Dragging the slider fires one request per stop it crosses, and they can
  // land out of order — on a slow link an earlier response arriving last would
  // leave the graph on an instant the user already scrubbed past. Only the
  // newest request may apply its result.
  try {
    /** @type {GraphPin[] | null} */
    let pins = null;
    if (at) {
      const url =
        view === "main"
          ? `/admin/trunk/graph?at=${encodeURIComponent(at)}`
          : `/admin/branches/${encodeURIComponent(/** @type {string} */ (window.graphBranchName))}/graph?at=${encodeURIComponent(at)}`;
      const res = await apiCall(url);
      if (!res.ok || token !== window._graphTimelineToken) return;
      pins = /** @type {GraphPin[]} */ (await res.json());
      if (token !== window._graphTimelineToken) return;
    }
    const [periphery, scopeData] = await Promise.all([
      graphFetchScopePeriphery(view, window.graphBranchName, at),
      graphFetchScopeData(view, window.graphBranchName, at),
    ]);
    if (token !== window._graphTimelineToken) return;
    window.graphTimelinePins = pins;
    window.graphTimelineAt = at;
    window.graphScopePeriphery = periphery;
    window.graphScopeData = scopeData;
    // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition -- The page script always defines this function; the guard is kept so that the served script does not change.
    if (window.updateGraphUrl) window.updateGraphUrl(false);
    redrawGraph();
  } catch (e) {
    console.warn("Could not load the graph at that instant:", e);
  }
}
window.setTimelinePosition = setTimelinePosition;

// The range fields: a day after the other is refused — both turn red and the
// range on screen stays — anything else becomes the range, a history entry.
async function setTimelineRangeFromFields() {
  const fromField = /** @type {HTMLInputElement | null} */ (
    document.getElementById("graph-timeline-from")
  );
  const toField = /** @type {HTMLInputElement | null} */ (
    document.getElementById("graph-timeline-to")
  );
  if (!fromField || !toField) return;
  const from = fromField.value;
  const to = toField.value;
  const valid = graphIsTimelineDay(from) && graphIsTimelineDay(to) && from <= to;
  graphMarkDayField(fromField, valid);
  graphMarkDayField(toField, valid);
  if (!valid) return;
  window.graphTimelineRange = { from, to };
  window.graphTimelineRangeChosen = true;
  window.graphTimelineAt = null;
  window.graphTimelineTarget = null;
  const token = (window._graphTimelineToken ?? 0) + 1;
  window._graphTimelineToken = token;
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition -- The page script always defines this function; the guard is kept so that the served script does not change.
  if (window.updateGraphUrl) window.updateGraphUrl(true);
  await refreshTimeline(token);
  if (token !== window._graphTimelineToken) return;
  await setTimelinePosition(graphTimelineEdges().end);
}
window.setTimelineRangeFromFields = setTimelineRangeFromFields;

// Step the timeline handle to the previous (-1) or next (+1) tick or edge —
// the [ and ] keys; nothing in the dev view, which has no timeline.
/** @param {number} delta */
function graphStepTimeline(delta) {
  const slider = /** @type {HTMLInputElement | null} */ (
    document.getElementById("graph-timeline-slider")
  );
  if (!slider || window.graphStreamView === "dev") return;
  const { stops } = graphCurrentStops();
  const secs = Number(slider.value);
  // There always are two stops at least, the edges.
  const stop = /** @type {GraphTimelineStop} */ (
    delta < 0
      ? (stops.filter((s) => s.secs < secs).pop() ?? stops[0])
      : (stops.find((s) => s.secs > secs) ?? stops[stops.length - 1])
  );
  slider.value = String(stop.secs);
  if (stop.at === window.graphTimelineTarget) return;
  void setTimelinePosition(stop.at);
}
window.graphStepTimeline = graphStepTimeline;

function initTimelineSlider() {
  const slider = /** @type {HTMLInputElement | null} */ (
    document.getElementById("graph-timeline-slider")
  );
  if (!slider || slider.dataset.wired) return;
  slider.dataset.wired = "1";
  /** @param {GraphTimelineStop} stop */
  const moveTo = (stop) => {
    slider.value = String(stop.secs);
    if (stop.at === window.graphTimelineTarget) return;
    void setTimelinePosition(stop.at);
  };
  slider.addEventListener("input", () => {
    const { stops } = graphCurrentStops();
    moveTo(graphNearestStop(stops, Number(slider.value)));
  });
  // The arrow keys step from tick to tick, Home and End to the edges.
  slider.addEventListener("keydown", (e) => {
    const { stops } = graphCurrentStops();
    const secs = Number(slider.value);
    /** @type {GraphTimelineStop | null | undefined} */
    let stop = null;
    if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
      stop = stops.filter((s) => s.secs < secs).pop() ?? stops[0];
    } else if (e.key === "ArrowRight" || e.key === "ArrowUp") {
      stop = stops.find((s) => s.secs > secs) ?? stops[stops.length - 1];
    } else if (e.key === "Home") {
      stop = stops[0];
    } else if (e.key === "End") {
      stop = stops[stops.length - 1];
    }
    if (!stop) return;
    e.preventDefault();
    moveTo(stop);
  });
}

// "Create branch here": the retroactive cut, from the selected instant.
async function createBranchHere() {
  const at = window.graphTimelineAt;
  const name = prompt(
    at
      ? `Create a sanshain-branch off the graph as of ${at}:`
      : "Create a sanshain-branch off the current graph:",
  );
  if (!name) return;
  /** @type {{ name: string, as_of?: string, source?: string | null }} */
  const body = { name };
  if (at) body.as_of = at;
  if (window.graphStreamView === "branch") body.source = window.graphBranchName;
  const res = await apiCall("/admin/branches", { method: "POST", body });
  if (!res.ok) {
    alert("Could not create the branch: " + (await errorMessage(res)));
    return;
  }
  alert(`Sanshain-branch '${name}' created.`);
}
window.createBranchHere = createBranchHere;

// Enter the branch view (ADR-0005): fetch the branch's pin set — dangling
// references included — and draw it with the shared pipeline.
/** @param {string} name */
async function selectBranchView(name) {
  // Counted at once: the branch's pins are still loading when the view the
  // address named might be applied.
  window._graphUserViewSwitches = (window._graphUserViewSwitches ?? 0) + 1;
  if (!name) {
    try {
      await setStreamView("dev");
    } catch (e) {
      console.error("Could not switch the graph to the dev view:", e);
    }
    return;
  }
  try {
    const res = await apiCall(`/admin/branches/${encodeURIComponent(name)}/graph`);
    if (!res.ok) {
      failBranchSelection(name, `HTTP ${String(res.status)}`);
      return;
    }
    window.graphBranchPins = /** @type {GraphPin[]} */ (await res.json());
    window.graphBranchName = name;
    await setStreamView("branch");
  } catch (e) {
    failBranchSelection(name, /** @type {Error} */ (e).message || String(e));
  }
}

/// The select must not keep showing a branch the view never switched to — put
/// it back where the graph actually is, and say why out loud rather than only
/// in the console.
/**
 * @param {string} name
 * @param {string} reason
 */
function failBranchSelection(name, reason) {
  const sel = /** @type {HTMLSelectElement | null} */ (
    document.getElementById("graph-branch-select")
  );
  if (sel) sel.value = window.graphBranchName ?? "";
  console.warn(`Could not load branch '${name}': ${reason}`);
  // Visible, like a failed branch creation in this file: the user chose this
  // branch, so a silent console line is not an answer.
  alert(`Could not load sanshain-branch '${name}': ${reason}`);
}
window.selectBranchView = selectBranchView;

// The member names of the Products a `product:<name>` focus names (#76),
// fetched once per Product from its read route. Unknown until loaded, and
// empty for a Product that does not exist.
/** @type {Map<string, string[]>} */
const graphProductMemberCache = new Map();

/**
 * @param {string} product
 * @returns {string[]}
 */
function graphProductMembers(product) {
  return graphProductMemberCache.get(product) ?? [];
}

async function graphLoadFocusProducts() {
  const wanted = window.graphFocusTags
    .filter((t) => t.toLowerCase().startsWith("product:"))
    .map((t) => t.slice(8).trim())
    .filter((p) => p && !graphProductMemberCache.has(p));
  if (wanted.length === 0) return;
  await Promise.all(
    wanted.map(async (product) => {
      /** @type {string[]} */
      let members = [];
      try {
        const res = await apiCall(`/admin/products/${encodeURIComponent(product)}`);
        if (res.ok) {
          // `ProductDetail` in `src/application/product_service.rs`, as far as it is read.
          const detail = /** @type {{ members?: { system: string }[] }} */ (await res.json());
          members = (detail.members ?? []).map((m) => m.system);
        } else console.warn(`No Product '${product}' to focus on`);
      } catch (e) {
        console.warn(`Could not load Product '${product}':`, e);
      }
      graphProductMemberCache.set(product, members);
    }),
  );
  redrawGraph();
}
window.graphLoadFocusProducts = graphLoadFocusProducts;

/** @param {string | null | undefined} name */
function addFocusTag(name) {
  if (!name?.trim()) return;
  const trimmed = name.trim();
  if (window.graphFocusTags.includes(trimmed)) return;
  window.graphFocusTags.push(trimmed);
  renderFocusTags();
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition -- The page script always defines this function; the guard is kept so that the served script does not change.
  if (window.updateGraphUrl) window.updateGraphUrl(true);
  redrawGraph();
  void graphLoadFocusProducts();
}
window.addFocusTag = addFocusTag;

/** @param {string} name */
function removeFocusTag(name) {
  window.graphFocusTags = window.graphFocusTags.filter((t) => t !== name);
  renderFocusTags();
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition -- The page script always defines this function; the guard is kept so that the served script does not change.
  if (window.updateGraphUrl) window.updateGraphUrl(true);
  redrawGraph();
}
window.removeFocusTag = removeFocusTag;

function renderFocusTags() {
  if (graphFocusPicker) graphFocusPicker.refresh();
  const container = document.getElementById("focus-tags-container");
  if (!container) return;
  container.innerHTML = "";
  window.graphFocusTags.forEach((tag) => {
    const pill = document.createElement("span");
    pill.className =
      "inline-flex items-center gap-1 px-2 py-0.5 bg-indigo-100 text-indigo-700 rounded-full text-xs font-medium";
    pill.innerHTML = `${_graphEscapeHtml(tag)}<button data-click="removeFocusTag" data-click-args="${attrJson([tag])}"
            class="hover:text-indigo-900 cursor-pointer text-indigo-400 font-bold leading-none">&times;</button>`;
    container.appendChild(pill);
  });
}
window.renderFocusTags = renderFocusTags;

// Fit-to-view is bound to a closure created only once the graph has rendered
// (it captures the current pan/scale). Expose a stable top-level entry point so
// the toolbar button's data-click resolves at page load; it forwards to the
// live implementation once render has set it, and is a no-op before then (there
// is nothing to fit yet).
/** @type {(() => void) | null} */
let _graphFitToView = null;
function graphFitToView() {
  if (_graphFitToView) _graphFitToView();
}
window.graphFitToView = graphFitToView;

/** @param {string} protocol */
function toggleProtocolFilter(protocol) {
  window.graphProtocolFilters[protocol] = !window.graphProtocolFilters[protocol];
  if (protocol === "periphery") {
    writeGraphViewPref("periphery", window.graphProtocolFilters.periphery ? "1" : "0");
  }

  const btn = document.getElementById(`filter-${protocol}`);
  if (btn) {
    if (window.graphProtocolFilters[protocol]) {
      btn.className = "px-2.5 py-1.5 bg-indigo-600 text-white font-medium";
    } else {
      btn.className = "px-2.5 py-1.5 bg-white text-slate-600 hover:bg-slate-50 font-medium";
    }
  }
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition -- The page script always defines this function; the guard is kept so that the served script does not change.
  if (window.updateGraphUrl) window.updateGraphUrl(true);
  redrawGraph();
}
window.toggleProtocolFilter = toggleProtocolFilter;

// ── Helpers ──────────────────────────────────────────────────────────

// Text for element content and for quoted attributes alike: the quotes are
// escaped too, so a value cannot end the attribute it is placed in.
/** @param {string} s */
function _graphEscapeHtml(s) {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

// The height the domain line adds to a node when domains sit on the nodes.
const GRAPH_DOMAIN_LINE_H = 16;

/**
 * The size of a node and the lines its name is written in.
 * @typedef {object} GraphNodeMetrics
 * @property {number} width
 * @property {number} height
 * @property {string[]} lines
 * @property {string} [domain] Set when the domain is written onto the node.
 */

/**
 * @param {string} name
 * @param {boolean} hasIcon
 * @returns {GraphNodeMetrics}
 */
function _measureNode(name, hasIcon) {
  const charW = 9; // estimated average char width for 16px bold sans
  const idealCharsPerLine = 16;
  const maxLines = 3;
  const iconPadding = hasIcon ? 30 : 0;

  if (name.length <= idealCharsPerLine) {
    return {
      width: Math.max(100, Math.ceil(name.length * charW) + 40 + iconPadding),
      height: 48,
      lines: [name],
    };
  }

  // Wrap long names
  /** @type {string[]} */
  const lines = [];
  let remaining = name;
  while (remaining.length > 0 && lines.length < maxLines) {
    if (remaining.length <= idealCharsPerLine) {
      lines.push(remaining);
      remaining = "";
    } else {
      // Try to find a good break point (e.g. at capitals or symbols)
      let breakIdx = idealCharsPerLine;
      // Scan backwards from ideal for a capital or underscore/dash
      for (let j = idealCharsPerLine; j > idealCharsPerLine / 2; j--) {
        const char = /** @type {string} */ (remaining[j]);
        if (/[A-Z0-9_\-.]/.test(char)) {
          breakIdx = j;
          break;
        }
      }
      lines.push(remaining.slice(0, breakIdx));
      remaining = remaining.slice(breakIdx);
    }
  }
  if (remaining.length > 0) {
    lines[lines.length - 1] = /** @type {string} */ (lines[lines.length - 1]).slice(0, -1) + "…";
  }

  const maxLineLen = Math.max(...lines.map((l) => l.length));
  return {
    width: Math.max(100, Math.ceil(maxLineLen * charW) + 40 + iconPadding),
    height: lines.length * 20 + 24,
    lines: lines,
  };
}

// ── Cycle detection (reusable from service.html) ─────────────────────

/**
 * @param {Map<string, string[]>} adjMap
 * @returns {Set<string>}
 */
function graphDetectCycles(adjMap) {
  const WHITE = 0,
    GRAY = 1,
    BLACK = 2;
  /** @type {Record<string, number>} */
  const color = {};
  /** @type {Record<string, string>} */
  const parent = {};
  /** @type {Set<string>} */
  const cycleEdges = new Set();

  for (const node of adjMap.keys()) color[node] = WHITE;

  /** @param {string} u */
  function dfs(u) {
    color[u] = GRAY;
    for (const v of adjMap.get(u) ?? []) {
      color[v] = color[v] ?? WHITE;
      if (color[v] === GRAY) {
        cycleEdges.add(`${u}-->${v}`);
        /** @type {string | undefined} */
        let cur = u;
        while (cur && cur !== v) {
          /** @type {string | undefined} */
          const p = parent[cur];
          if (p !== undefined) cycleEdges.add(`${p}-->${cur}`);
          cur = p;
        }
      } else if (color[v] === WHITE) {
        parent[v] = u;
        dfs(v);
      }
    }
    color[u] = BLACK;
  }

  for (const node of adjMap.keys()) {
    if (color[node] === WHITE) dfs(node);
  }
  return cycleEdges;
}

// ── Islands and the "(unrequired)" box ──────────────────────────────

// Where an edge meets its two nodes: on the side of each node that faces the
// other along the rank axis (top/bottom for TB, left/right for LR), shifted
// along the flow axis so the edges in and out of a node do not overlap
// (66% of the side at the start, 33% at the end). The service view and the
// domain view (san-1082) draw their edges from these points.
/**
 * @param {{ x: number, y: number, width: number, height: number }} nv the edge's source node
 * @param {{ x: number, y: number, width: number, height: number }} nw the edge's target node
 * @param {boolean} isLR
 * @returns {[dagre.Point, dagre.Point]}
 */
function graphAnchorEdgePoints(nv, nw, isLR) {
  const F = isLR ? "y" : "x";
  const R = isLR ? "x" : "y";
  const vIsBefore = nv[R] <= nw[R];
  const p0 = { x: nv.x, y: nv.y };
  const p1 = { x: nw.x, y: nw.y };
  const vRExtent = isLR ? nv.width : nv.height;
  const wRExtent = isLR ? nw.width : nw.height;
  const vFExtent = isLR ? nv.height : nv.width;
  const wFExtent = isLR ? nw.height : nw.width;
  p0[R] += vIsBefore ? vRExtent / 2 : -vRExtent / 2;
  p1[R] += vIsBefore ? -wRExtent / 2 : wRExtent / 2;
  p0[F] += (0.66 - 0.5) * vFExtent;
  p1[F] += (0.33 - 0.5) * wFExtent;
  return [p0, p1];
}

// Cubic Bezier control points of an edge from p0 to p1, rank-axis aware.
//  - Normal cross-rank edges: control points pulled along the rank axis (Y in
//    TB, X in LR) so curves leave/enter nodes perpendicular to their border —
//    a smooth "river" flow.
//  - Same-rank / reverse edges (tiny rank delta): S-curve that bows sideways
//    along the flow axis so arrows don't cut through nodes.
/**
 * @param {dagre.Point} p0
 * @param {dagre.Point} p1
 * @param {"x" | "y"} F The axis along a rank.
 * @param {"x" | "y"} R The axis across the ranks.
 */
function graphEdgeControls(p0, p1, F, R) {
  const dF = p1[F] - p0[F];
  const dR = p1[R] - p0[R];
  const absDR = Math.abs(dR);
  const c1 = { x: p0.x, y: p0.y };
  const c2 = { x: p1.x, y: p1.y };
  if (absDR < 30) {
    const bow = Math.max(40, Math.abs(dF) * 0.3);
    const sign = dF >= 0 ? 1 : -1;
    c1[F] = p0[F] + sign * bow;
    c2[F] = p1[F] - sign * bow;
    c1[R] = p0[R] + bow * 0.6;
    c2[R] = p1[R] + bow * 0.6;
  } else {
    const tension = Math.min(Math.max(absDR * 0.5, 40), 140);
    const dir = dR >= 0 ? 1 : -1;
    c1[R] = p0[R] + dir * tension;
    c2[R] = p1[R] - dir * tension;
  }
  return { c1, c2 };
}

// Disconnected islands: connected groups of nodes whose every edge is a
// resource edge — a system nobody requires and that requires nothing, with
// its Peripheral Resources. Returns one array of node names per island.
/**
 * @param {string[]} nodes
 * @param {GraphEdge[]} deps
 * @returns {string[][]}
 */
function graphIslands(nodes, deps) {
  // Every node is in the map before `find` runs, so each lookup below finds a name.
  /** @type {Map<string, string>} */
  const parent = new Map();
  /** @param {string} n */
  const find = (n) => {
    while (parent.get(n) !== n) {
      parent.set(n, /** @type {string} */ (parent.get(/** @type {string} */ (parent.get(n)))));
      n = /** @type {string} */ (parent.get(n));
    }
    return n;
  };
  nodes.forEach((n) => parent.set(n, n));
  deps.forEach((d) => {
    if (!parent.has(d.client) || !parent.has(d.service)) return;
    parent.set(find(d.client), find(d.service));
  });
  /** @typedef {{ nodes: string[], allPeripheral: boolean }} GraphIslandGroup */
  /** @type {Map<string, GraphIslandGroup>} */
  const groups = new Map();
  nodes.forEach((n) => {
    const root = find(n);
    if (!groups.has(root)) groups.set(root, { nodes: [], allPeripheral: true });
    /** @type {GraphIslandGroup} */ (groups.get(root)).nodes.push(n);
  });
  deps.forEach((d) => {
    if (!d.peripheral && parent.has(d.client))
      /** @type {GraphIslandGroup} */ (groups.get(find(d.client))).allPeripheral = false;
  });
  return [...groups.values()]
    .filter((grp) => grp.allPeripheral && grp.nodes.length > 1)
    .map((grp) => grp.nodes.sort(graphByCodeUnit));
}
window.graphIslands = graphIslands;

// Which side of the main graph (`box` = {minX, minY, maxX, maxY}) takes what
// does not fit inside it — overflowing islands and the "(unrequired)" box:
// "right" when the graph is taller than wide, "below" otherwise, so the
// drawing squares up instead of growing along its long side. Without a main
// graph the flow direction decides.
/**
 * A bounding box.
 * @typedef {object} GraphBox
 * @property {number} minX
 * @property {number} minY
 * @property {number} maxX
 * @property {number} maxY
 */

/**
 * @param {GraphBox | null} box
 * @param {boolean} isLR
 * @returns {string}
 */
function graphOverflowSide(box, isLR) {
  if (!box) return isLR ? "right" : "below";
  return box.maxY - box.minY > box.maxX - box.minX ? "right" : "below";
}
window.graphOverflowSide = graphOverflowSide;

// Pack islands ({w, h}) into the empty areas of the main graph's bounding box
// (`box` = {minX, minY, maxX, maxY}, or null when there is no main graph),
// avoiding the `obstacles` rects ({x0, y0, x1, y1}). Islands that do not fit
// go to `side` ("right" or "below", see graphOverflowSide) wrapped inside the
// box's height (right) / width (below), so they never lengthen the long side.
// Returns the top-left {x, y} of every island, in input order.
/**
 * @param {GraphBox | null} box
 * @param {{ x0: number, y0: number, x1: number, y1: number }[]} obstacles
 * @param {{ w: number, h: number }[]} islands
 * @param {string} side
 * @returns {{ x: number, y: number }[]}
 */
function graphPackIslands(box, obstacles, islands, side) {
  // Every index used below comes from `islands` itself, so each lookup finds an island.
  /** @typedef {{ w: number, h: number }} Size */
  const CELL = 10;
  const MARGIN = 30;
  const toRight = side === "right";
  const widest = Math.max(0, ...islands.map((i) => i.w));
  const tallest = Math.max(0, ...islands.map((i) => i.h));
  const frame = box ?? {
    minX: 0,
    minY: 0,
    maxX: toRight ? 0 : Math.max(widest, 900),
    maxY: toRight ? Math.max(tallest, 600) : 0,
  };
  const cols = Math.max(0, Math.floor((frame.maxX - frame.minX) / CELL));
  const rows = Math.max(0, Math.floor((frame.maxY - frame.minY) / CELL));
  const used = new Uint8Array(cols * rows);
  /**
   * @param {number} x0
   * @param {number} y0
   * @param {number} x1
   * @param {number} y1
   */
  const mark = (x0, y0, x1, y1) => {
    const c0 = Math.max(0, Math.floor((x0 - frame.minX) / CELL));
    const c1 = Math.min(cols - 1, Math.floor((x1 - frame.minX) / CELL));
    const r0 = Math.max(0, Math.floor((y0 - frame.minY) / CELL));
    const r1 = Math.min(rows - 1, Math.floor((y1 - frame.minY) / CELL));
    for (let r = r0; r <= r1; r++) for (let c = c0; c <= c1; c++) used[r * cols + c] = 1;
  };
  obstacles.forEach((o) => {
    mark(o.x0 - MARGIN, o.y0 - MARGIN, o.x1 + MARGIN, o.y1 + MARGIN);
  });
  /**
   * @param {number} r0
   * @param {number} c0
   * @param {number} rh
   * @param {number} cw
   */
  const fits = (r0, c0, rh, cw) => {
    for (let r = r0; r < r0 + rh; r++)
      for (let c = c0; c < c0 + cw; c++) if (used[r * cols + c]) return false;
    return true;
  };
  /** @type {({ x: number, y: number } | null)[]} */
  const positions = new Array(islands.length).fill(null);
  const order = islands
    .map((_, i) => i)
    .sort(
      (a, b) =>
        /** @type {Size} */ (islands[b]).w * /** @type {Size} */ (islands[b]).h -
        /** @type {Size} */ (islands[a]).w * /** @type {Size} */ (islands[a]).h,
    );
  /** @type {number[]} */
  const overflow = [];
  if (box) {
    for (const i of order) {
      const cw = Math.ceil(/** @type {Size} */ (islands[i]).w / CELL);
      const rh = Math.ceil(/** @type {Size} */ (islands[i]).h / CELL);
      /** @type {{ r: number, c: number } | null} */
      let spot = null;
      for (let r = 0; r + rh <= rows && !spot; r++)
        for (let c = 0; c + cw <= cols && !spot; c++) if (fits(r, c, rh, cw)) spot = { r, c };
      if (!spot) {
        overflow.push(i);
        continue;
      }
      const x = frame.minX + spot.c * CELL;
      const y = frame.minY + spot.r * CELL;
      positions[i] = { x, y };
      mark(
        x - MARGIN,
        y - MARGIN,
        x + /** @type {Size} */ (islands[i]).w + MARGIN,
        y + /** @type {Size} */ (islands[i]).h + MARGIN,
      );
    }
  } else {
    overflow.push(...islands.map((_, i) => i));
  }
  // The chosen side, wrapped inside the frame's extent along that side.
  overflow.sort((a, b) => a - b);
  const GAP = 60;
  let along = toRight ? (box ? frame.maxX + 80 : 0) : box ? frame.maxY + 80 : 0;
  let across = toRight ? frame.minY : frame.minX;
  let lane = 0;
  const limit = toRight ? frame.maxY : frame.maxX;
  overflow.forEach((i) => {
    const size = toRight ? /** @type {Size} */ (islands[i]).h : /** @type {Size} */ (islands[i]).w;
    const depth = toRight ? /** @type {Size} */ (islands[i]).w : /** @type {Size} */ (islands[i]).h;
    const start = toRight ? frame.minY : frame.minX;
    if (across > start && across + size > limit) {
      along += lane + GAP;
      across = start;
      lane = 0;
    }
    positions[i] = toRight ? { x: along, y: across } : { x: across, y: along };
    across += size + GAP;
    lane = Math.max(lane, depth);
  });
  // Every island has its place by now.
  return /** @type {{ x: number, y: number }[]} */ (positions);
}
window.graphPackIslands = graphPackIslands;

// The "(unrequired)" box on `side` of the graph ("right" or "below", see
// graphOverflowSide) with one compact chip per member in a dense grid: a
// column as tall as the graph on the right, a strip as wide as the graph below.
// `extent` = {minX, minY, maxX, maxY} of everything drawn before it.
/**
 * @param {string[]} names
 * @param {GraphBox | null} extent
 * @param {string} side
 */
function graphLayoutUnrequiredBox(names, extent, side) {
  const toRight = side === "right";
  const CHIP_H = 26;
  const GAP = 8;
  const PAD = 12;
  const HEADER = 26;
  const longest = Math.max(0, ...names.map((n) => n.length));
  const cellW = Math.min(220, Math.max(90, longest * 7 + 20));
  const e = extent ?? { minX: 0, minY: 0, maxX: 0, maxY: 0 };
  let cols;
  let x;
  let y;
  if (toRight) {
    const height = Math.max(e.maxY - e.minY, HEADER + CHIP_H + 2 * PAD);
    const rows = Math.max(
      1,
      Math.min(names.length, Math.floor((height - HEADER - 2 * PAD + GAP) / (CHIP_H + GAP))),
    );
    cols = Math.ceil(names.length / rows);
    x = e.maxX + 80;
    y = e.minY;
  } else {
    const width = Math.max(e.maxX - e.minX, cellW + 2 * PAD);
    cols = Math.max(1, Math.min(names.length, Math.floor((width - 2 * PAD + GAP) / (cellW + GAP))));
    x = e.minX;
    y = e.maxY + 80;
  }
  const rowsUsed = Math.ceil(names.length / cols);
  const chips = names.map((name, i) => ({
    name,
    x: x + PAD + (i % cols) * (cellW + GAP),
    y: y + HEADER + PAD + Math.floor(i / cols) * (CHIP_H + GAP),
    w: cellW,
    h: CHIP_H,
  }));
  const innerW = cols * (cellW + GAP) - GAP + 2 * PAD;
  return {
    x,
    y,
    w: toRight ? innerW : Math.max(innerW, e.maxX - e.minX),
    h: HEADER + 2 * PAD + rowsUsed * (CHIP_H + GAP) - GAP,
    chips,
  };
}
window.graphLayoutUnrequiredBox = graphLayoutUnrequiredBox;

// ── Main renderer ────────────────────────────────────────────────────

/**
 * @param {GraphReportLike} report The filtered report.
 * @param {SVGSVGElement} svgElement
 * @param {string} direction "LR" or anything else for top to bottom.
 */
function renderCustomGraph(report, svgElement, direction) {
  graphDetachPan();
  // Clear previous content
  while (svgElement.firstChild) svgElement.removeChild(svgElement.firstChild);

  /** @type {Partial<GraphViewSwitches>} */
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition -- The switches are always set by now; the guard is kept so that the served script does not change.
  const switches = window.graphViewSwitches || {};
  // The roles (Consumer, Producer, both) come from the edges as recorded;
  // the topic explode rewires them through topic nodes for drawing only.
  const roleDeps = report.dependency_graph ?? [];
  const declared = switches.topics
    ? graphDeclaredChannelEdges(window.graphScopeData, roleDeps, report.unrequired ?? [])
    : [];
  const deps = switches.topics ? graphExplodeTopics(roleDeps, declared) : roleDeps;
  svgElement.dataset.topics = switches.topics ? "1" : "0";
  // A producer whose published channels are drawn is connected now.
  const publishing = new Set(declared.map((d) => d.client));
  const unrequired = (report.unrequired ?? []).filter((p) => !publishing.has(p.name));
  if (deps.length === 0 && unrequired.length === 0) {
    const warningDiv = document.getElementById("graph-cycle-warning");
    if (warningDiv) warningDiv.classList.add("hidden");
    svgElement.setAttribute("viewBox", "0 0 400 120");
    svgElement.style.height = "120px";
    const text = document.createElementNS("http://www.w3.org/2000/svg", "text");
    text.setAttribute("x", "200");
    text.setAttribute("y", "60");
    text.setAttribute("text-anchor", "middle");
    text.setAttribute("dominant-baseline", "central");
    text.setAttribute("fill", "#94a3b8");
    text.setAttribute("font-size", "16");
    text.setAttribute("font-style", "italic");
    text.textContent = "No dependencies match the current filters";
    svgElement.appendChild(text);
    return;
  }

  // Layout direction: 'TB' (default, top→bottom) or 'LR' (left→right).
  // In LR mode the rank axis becomes X, so we swap the roles of x/y
  // across the entire post-layout pipeline (brick stagger, rank packing,
  // cluster bounds, edge tangents).
  const dir = direction === "LR" ? "LR" : "TB";
  const isLR = dir === "LR";
  const density = window.GRAPH_DENSITIES.includes(window.graphDensity)
    ? window.graphDensity
    : "normal";
  const gaps = graphLayoutGaps(isLR, density);
  const normalGaps = graphLayoutGaps(isLR, "normal");
  svgElement.dataset.density = density;
  const rainbow = !!switches.rainbow;
  svgElement.dataset.rainbow = rainbow ? "1" : "0";

  // Build missing edge keys from report.missing_endpoints
  /** @type {Set<string>} */
  const missingEdgeKeys = new Set();
  if (report.missing_endpoints) {
    report.missing_endpoints.forEach((me) => {
      missingEdgeKeys.add(`${me.client}-->${me.service}`);
    });
  }

  // Build graph data
  /** @type {Set<string>} */
  const allNodes = new Set();
  /** @type {Map<string, string[]>} */
  const adjMap = new Map();
  /** @type {Map<string, GraphEdge[]>} */
  const edgeLabels = new Map(); // "from-->to" -> [dependency, ...]

  deps.forEach((d) => {
    const from = d.client,
      to = d.service;
    allNodes.add(from);
    allNodes.add(to);
    if (!adjMap.has(from)) adjMap.set(from, []);
    if (!(/** @type {string[]} */ (adjMap.get(from)).includes(to)))
      /** @type {string[]} */ (adjMap.get(from)).push(to);
    const key = `${from}-->${to}`;
    if (!edgeLabels.has(key)) edgeLabels.set(key, []);
    /** @type {GraphEdge[]} */ (edgeLabels.get(key)).push(d);
  });

  const clientNodes = new Set(roleDeps.map((d) => d.client));
  const serviceNodes = new Set(roleDeps.map((d) => d.service));
  // Topic nodes (the Topics switch) and the ones nobody publishes.
  /** @type {Set<string>} */
  const topicNodes = new Set();
  /** @type {Set<string>} */
  const unownedTopicNodes = new Set();
  deps.forEach((d) => {
    if (!d.topic_edge) return;
    if (d.service.startsWith("topic:")) topicNodes.add(d.service);
    if (d.client.startsWith("topic:")) {
      topicNodes.add(d.client);
      if (d.topic_unowned) unownedTopicNodes.add(d.client);
    }
  });
  const cycleEdges = graphDetectCycles(adjMap);
  // Peripheral Resources (#46) and the edges leading to them.
  const peripheralNodes = new Set(deps.filter((d) => d.peripheral).map((d) => d.service));
  const peripheralEdges = new Set(
    deps.filter((d) => d.peripheral).map((d) => `${d.client}-->${d.service}`),
  );

  // Outdated / Snapshot-pinned flags per aggregated edge — and in the main
  // view, major-lag conflicts against the producer's trunk version.
  const isMainView = window.graphStreamView === "main";
  // Today's trunk versions describe today. On a reconstructed past graph they
  // would inject producers that were not yet trunk-marked and label the rest
  // with versions they did not carry then — so the whole map stays out, which
  // also disables the staleness and major-lag judgments downstream.
  const trunkVersionMap =
    isMainView && !window.graphTimelineAt ? graphTrunkVersionMap(report) : null;
  const latestGaMap = graphLatestGaMap(report);
  const edgeHighlightFlags = graphEdgeFlags(report, latestGaMap, trunkVersionMap);

  // Main view: a trunk-provided producer nobody pins sits in the
  // "(unrequired)" box with the rest of the scope's unrequired producers.

  // Detect bidirectional PUB/SUB edges (both directions between same pair)
  /** @type {Set<string>} */
  const pubsubBidirectional = new Set();
  /** @type {Map<string, Set<string>>} */
  const edgeMethods = new Map(); // "A-->B" -> Set of methods
  deps.forEach((d) => {
    const key = `${d.client}-->${d.service}`;
    if (!edgeMethods.has(key)) edgeMethods.set(key, new Set());
    /** @type {Set<string>} */ (edgeMethods.get(key)).add((d.method || "").toUpperCase());
  });
  for (const [key, methods] of edgeMethods) {
    const [from, to] = /** @type {[string, string]} */ (key.split("-->"));
    const reverseKey = `${to}-->${from}`;
    const reverseMethods = edgeMethods.get(reverseKey);
    if (reverseMethods) {
      const hasPub = methods.has("PUB") || reverseMethods.has("PUB");
      const hasSub = methods.has("SUB") || reverseMethods.has("SUB");
      if (hasPub && hasSub) {
        pubsubBidirectional.add(key);
        pubsubBidirectional.add(reverseKey);
      }
    }
  }

  // Provides/requires badges per node, derived live for this view.
  const nodeBadges = graphNodeBadges(report, deps);

  // An unowned harvested subscription points at a missing `<channel> ?` node:
  // its edge is drawn as a missing dependency in every view, not only in dev.
  /** @type {Set<string>} */
  const unownedChannelNodes = new Set();
  deps.forEach((d) => {
    if (!d.unfulfilled) return;
    unownedChannelNodes.add(d.service);
    missingEdgeKeys.add(`${d.client}-->${d.service}`);
  });

  // Identify missing services: services where ALL inbound edges are missing
  /** @type {Set<string>} */
  const missingServices = new Set();
  for (const svc of serviceNodes) {
    const inboundKeys = deps
      .filter((d) => d.service === svc)
      .map((d) => `${d.client}-->${d.service}`);
    if (inboundKeys.length > 0 && inboundKeys.every((k) => missingEdgeKeys.has(k))) {
      missingServices.add(svc);
    }
  }

  // Islands (a system with only its resource edges) are laid out on their own
  // and packed into the main graph's empty areas afterwards.
  const islands = graphIslands([...allNodes], deps);
  const islandNodes = new Set(islands.flat());
  const layoutNodes = [...allNodes].filter((n) => !islandNodes.has(n));

  // Show/hide cycle warning
  const warningDiv = document.getElementById("graph-cycle-warning");
  if (warningDiv) {
    warningDiv.classList.toggle("hidden", cycleEdges.size === 0);
  }

  // ── Dagre layout ─────────────────────────────────────────────────
  const g = new dagre.graphlib.Graph({ compound: true });
  g.setGraph({
    rankdir: dir,
    nodesep: gaps.nodesep,
    ranksep: gaps.ranksep,
    edgesep: gaps.edgesep,
    marginx: 40,
    marginy: 60,
  });
  g.setDefaultEdgeLabel(() => ({}));

  /** @type {Map<string, GraphNodeMetrics>} */
  const nodeMetrics = new Map();
  /** @type {Map<string, ProducerSummary>} */
  const serviceMetaMap = new Map();
  if (report.services_detailed) {
    report.services_detailed.forEach((s) => serviceMetaMap.set(s.name, s));
  }

  // Grouped, a domain is a dagre cluster and a block of its own; on the
  // nodes, it is only a line and a colour on each node.
  const groupDomains = window.graphDomainsMode !== "node";
  /** @param {string} node */
  const nodeDomain = (node) => {
    const meta = serviceMetaMap.get(node);
    return meta?.domain ?? "";
  };
  /** @type {Set<string>} */
  const domains = new Set();
  if (groupDomains) {
    for (const node of layoutNodes) {
      if (nodeDomain(node)) domains.add(nodeDomain(node));
    }
  }

  // Set domain clusters
  domains.forEach((domain) => {
    g.setNode(`domain:${domain}`, { label: domain, clusterLabelPos: "top" });
  });

  for (const node of allNodes) {
    const meta = serviceMetaMap.get(node);
    const label = peripheralNodes.has(node)
      ? graphPeripheralLabel(node)
      : node.startsWith("topic:") && topicNodes.has(node)
        ? node.slice("topic:".length)
        : node;
    const m = _measureNode(label, !!meta?.icon);
    if (!groupDomains && nodeDomain(node)) {
      // One more line for the domain, below the name.
      m.domain = nodeDomain(node);
      m.height += GRAPH_DOMAIN_LINE_H;
      m.width = Math.max(m.width, Math.ceil(m.domain.length * 6.5) + 40);
    }
    // Main view: the version label sits bottom-right, beside the requires
    // badges on the bottom-left; keep both on the node.
    const requiresCount = (nodeBadges.get(node) ?? { requires: [] }).requires.length;
    if (isMainView && requiresCount > 0) m.width = Math.max(m.width, requiresCount * 24 + 70);
    nodeMetrics.set(node, m);
    if (islandNodes.has(node)) continue;
    g.setNode(node, { label: node, width: m.width, height: m.height });
    if (groupDomains && meta?.domain) {
      g.setParent(node, `domain:${meta.domain}`);
    }
  }

  /** @type {Map<string, number>} */
  const nodeRole = new Map();
  for (const node of allNodes) {
    const isC = clientNodes.has(node);
    const isS = serviceNodes.has(node);
    if (isC && isS)
      nodeRole.set(node, 1); // BOTH
    else if (isC)
      nodeRole.set(node, 0); // CLIENT ONLY
    else nodeRole.set(node, 2); // SERVICE ONLY
  }

  for (const [from, tos] of adjMap) {
    if (islandNodes.has(from)) continue;
    for (const to of tos) g.setEdge(from, to);
  }
  dagre.layout(g);

  // ── Structured layout (math-based compaction) ────────────────────
  // After Dagre has assigned coordinates, we post-process each rank to
  // re-pack all nodes with a uniform gap so empty space is reclaimed
  // and nodes follow a logical "client-to-server" flow (Autobahn layout).
  // All offsets relative to Dagre output are recorded in nodeFOffsets
  // maps so edges can be interpolated precisely.

  // Axis abstraction: F = along-flow (within a rank), R = rank axis.
  // TB: F=x, R=y, along-flow node extent = node width.
  // LR: F=y, R=x, along-flow node extent = node height.
  const F = isLR ? "y" : "x";
  const R = isLR ? "x" : "y";

  /** @type {Map<string, number>} */
  const nodeFOffsets = new Map(); // delta along flow axis
  for (const node of layoutNodes) {
    nodeFOffsets.set(node, 0);
  }

  const GAP = gaps.gap; // gap between units on a rank (flow axis)
  const GROUP_GAP = gaps.groupGap; // larger gap between different roles (flow axis)

  // Step 1 — pack one block of nodes: per rank, the role lanes (Consumers,
  // both, Producers) side by side, each lane starting at the same offset on
  // every rank so the leftmost nodes line up (in Normal; the density scales
  // that offset, see below). Positions are relative to the
  // block's own start; `mid` is where dagre had the block's centre.
  /**
   * One node on its rank; the role is 0, 1 or 2 and indexes the three lanes.
   * @typedef {{ id: string, cf: number, width: number, role: number }} GraphRankUnit
   */
  /** @param {string[]} nodes */
  const packBlock = (nodes) => {
    /** @type {Map<number, GraphRankUnit[]>} */
    const unitsByRank = new Map(); // rankR -> [{id, cf, width, role}]
    for (const node of nodes) {
      const nd = g.node(node);
      const key = Math.round(nd[R]);
      if (!unitsByRank.has(key)) unitsByRank.set(key, []);
      const w = isLR ? nd.height : nd.width;
      /** @type {GraphRankUnit[]} */ (unitsByRank.get(key)).push({
        id: node,
        cf: nd[F],
        width: w,
        role: /** @type {number} */ (nodeRole.get(node)),
      });
    }

    const maxGroupWidth = [0, 0, 0];
    let sumOldMid = 0;
    unitsByRank.forEach((units) => {
      units.sort((a, b) => {
        if (a.role !== b.role) return a.role - b.role;
        return a.cf - b.cf;
      });
      /** @type {GraphRankUnit[][]} */
      const roleGroups = [[], [], []];
      units.forEach((u) => /** @type {GraphRankUnit[]} */ (roleGroups[u.role]).push(u));
      for (let i = 0; i < 3; i++) {
        const group = /** @type {GraphRankUnit[]} */ (roleGroups[i]);
        if (group.length > 0) {
          const w = group.reduce((acc, u) => acc + u.width, 0) + (group.length - 1) * GAP;
          maxGroupWidth[i] = Math.max(/** @type {number} */ (maxGroupWidth[i]), w);
        }
      }
      // A rank in the map has a unit at least.
      const first = /** @type {GraphRankUnit} */ (units[0]);
      const last = /** @type {GraphRankUnit} */ (units[units.length - 1]);
      sumOldMid += (first.cf + last.cf) / 2;
    });

    // Lane starts from the widest lane of each role.
    let currentX = 0;
    const laneStart = [0, 0, 0];
    for (let i = 0; i < 3; i++) {
      laneStart[i] = currentX;
      const laneWidth = /** @type {number} */ (maxGroupWidth[i]);
      if (laneWidth > 0) {
        currentX += laneWidth;
        let hasRight = false;
        for (let j = i + 1; j < 3; j++)
          if (/** @type {number} */ (maxGroupWidth[j]) > 0) hasRight = true;
        if (hasRight) currentX += GROUP_GAP;
      }
    }

    // The lanes make each rank start further along than the one before it,
    // by the width of the lanes to its left. Compact shrinks that shift by the
    // share of Normal's rank gap it keeps, so the edges keep Normal's slope;
    // Dense reserves no lane across ranks and centres each rank in the block.
    // On one rank a lane still starts only after the one before it ends.
    const laneShift = density === "dense" ? 0 : gaps.ranksep / normalGaps.ranksep;
    /** @type {{ row: [string, number][], end: number }[]} */
    const rows = [];
    let width = 0;
    unitsByRank.forEach((units) => {
      /** @type {GraphRankUnit[][]} */
      const roleGroups = [[], [], []];
      units.forEach((u) => /** @type {GraphRankUnit[]} */ (roleGroups[u.role]).push(u));
      /** @type {[string, number][]} */
      const row = [];
      /** @type {number | null} */
      let end = null;
      for (let i = 0; i < 3; i++) {
        const group = /** @type {GraphRankUnit[]} */ (roleGroups[i]);
        if (group.length === 0) continue;
        const start = /** @type {number} */ (laneStart[i]) * laneShift;
        /** @type {number} */
        let cursor = end === null ? start : Math.max(start, end + GROUP_GAP);
        group.forEach((u) => {
          row.push([u.id, cursor + u.width / 2]);
          cursor += u.width + GAP;
        });
        end = cursor - GAP;
      }
      // A rank always holds at least one unit, so a lane has set `end`.
      const rowEnd = end ?? 0;
      rows.push({ row, end: rowEnd });
      width = Math.max(width, rowEnd);
    });
    /** @type {Map<string, number>} */
    const local = new Map();
    rows.forEach(({ row, end }) => {
      const centre = density === "dense" ? (width - end) / 2 : 0;
      row.forEach(([id, cf]) => local.set(id, cf + centre));
    });
    return {
      local,
      width,
      mid: unitsByRank.size > 0 ? sumOldMid / unitsByRank.size : 0,
    };
  };

  // Step 2 — one block per domain, and one for the nodes without a domain.
  // Packing all nodes of a rank together ignored the domains, so a domain's
  // nodes spread across the whole rank and the frames drawn around them
  // overlapped. Blocks sit side by side in the order dagre placed them, with
  // a gap wide enough for two frames' padding; without domains there is one
  // block and the layout is the plain lane packing.
  const DOMAIN_FRAME_PADDING = gaps.framePadding;
  /** @param {string} node */
  const blockOf = (node) => (groupDomains && nodeDomain(node) ? `domain:${nodeDomain(node)}` : "");
  /** @type {Map<string, string[]>} */
  const blockNodes = new Map();
  for (const node of layoutNodes) {
    const key = blockOf(node);
    if (!blockNodes.has(key)) blockNodes.set(key, []);
    /** @type {string[]} */ (blockNodes.get(key)).push(node);
  }
  const blocks = [...blockNodes.entries()].map(([key, nodes]) => ({ key, ...packBlock(nodes) }));
  blocks.sort((a, b) => a.mid - b.mid || a.key.localeCompare(b.key));
  const BLOCK_GAP = blocks.length > 1 ? 2 * DOMAIN_FRAME_PADDING + GROUP_GAP : 0;
  const totalWidth =
    blocks.reduce((acc, block) => acc + block.width, 0) + (blocks.length - 1) * BLOCK_GAP;
  const globalMid =
    blocks.length > 0 ? blocks.reduce((acc, b) => acc + b.mid, 0) / blocks.length : 0;
  let blockStart = globalMid - totalWidth / 2;
  for (const block of blocks) {
    block.local.forEach((cf, id) => nodeFOffsets.set(id, blockStart + cf - g.node(id)[F]));
    blockStart += block.width + BLOCK_GAP;
  }

  for (const node of layoutNodes) {
    const nd = g.node(node);
    nd[F] += (nodeFOffsets.get(node) ?? 0) || 0;
  }

  // Re-calculate cluster bounds after compaction
  g.nodes().forEach((v) => {
    if (v.startsWith("domain:")) {
      const clusterNode = g.node(v);
      const children = g.children(v);
      if (children && children.length > 0) {
        let cMinX = Infinity,
          cMinY = Infinity,
          cMaxX = -Infinity,
          cMaxY = -Infinity;
        children.forEach((childId) => {
          const child = /** @type {dagre.Node | undefined} */ (g.node(childId));
          if (!child) return;
          const chw = child.width / 2;
          const chh = child.height / 2;
          cMinX = Math.min(cMinX, child.x - chw);
          cMaxX = Math.max(cMaxX, child.x + chw);
          cMinY = Math.min(cMinY, child.y - chh);
          cMaxY = Math.max(cMaxY, child.y + chh);
        });
        if (cMinX !== Infinity) {
          const clusterPadding = DOMAIN_FRAME_PADDING;
          clusterNode.width = cMaxX - cMinX + clusterPadding * 2;
          clusterNode.height = cMaxY - cMinY + clusterPadding * 2;
          clusterNode.x = (cMinX + cMaxX) / 2;
          clusterNode.y = (cMinY + cMaxY) / 2;
        }
      }
    }
  });

  // Recompute edge endpoints from final node positions. Anchor on the
  // rank-axis border of each node (top/bottom for TB, left/right for LR).
  /** @param {dagre.Edge} e */
  const anchorEdge = (e) => {
    g.edge(e).points = graphAnchorEdgePoints(g.node(e.v), g.node(e.w), isLR);
  };
  g.edges().forEach(anchorEdge);

  // ── Islands: packed into the main graph's empty areas ─────────────
  // The main graph's extent and what occupies it — nodes, domain clusters and
  // the drawn edge curves — so an island never lands on any of them.
  /**
   * What `node` gives for a name the graph does not have, or for a cluster the layout gave no
   * size.
   * @typedef {(Omit<dagre.Node, "width"> & { width?: number }) | undefined} GraphMaybeNode
   */
  /**
   * @param {string[]} ids
   * @returns {GraphBox | null}
   */
  const extentOf = (ids) => {
    /** @type {GraphBox | null} */
    let box = null;
    ids.forEach((v) => {
      const n = /** @type {GraphMaybeNode} */ (g.node(v));
      if (n?.width === undefined) return;
      const b = {
        minX: n.x - n.width / 2,
        minY: n.y - n.height / 2,
        maxX: n.x + n.width / 2,
        maxY: n.y + n.height / 2,
      };
      box = box
        ? {
            minX: Math.min(box.minX, b.minX),
            minY: Math.min(box.minY, b.minY),
            maxX: Math.max(box.maxX, b.maxX),
            maxY: Math.max(box.maxY, b.maxY),
          }
        : b;
    });
    return box;
  };
  // Everything outside the main graph goes to the side with more room.
  const overflowSide = graphOverflowSide(extentOf(g.nodes()), isLR);
  if (islands.length > 0) {
    const mainBox = extentOf(g.nodes());
    /** @type {{ x0: number, y0: number, x1: number, y1: number }[]} */
    const obstacles = [];
    g.nodes().forEach((v) => {
      const n = /** @type {GraphMaybeNode} */ (g.node(v));
      if (n?.width === undefined) return;
      obstacles.push({
        x0: n.x - n.width / 2,
        y0: n.y - n.height / 2,
        x1: n.x + n.width / 2,
        y1: n.y + n.height / 2,
      });
    });
    g.edges().forEach((e) => {
      const [p0, p1] = /** @type {[dagre.Point, dagre.Point]} */ (g.edge(e).points);
      const { c1, c2 } = graphEdgeControls(p0, p1, F, R);
      for (let t = 0; t <= 1; t += 0.05) {
        const u = 1 - t;
        const x = u * u * u * p0.x + 3 * u * u * t * c1.x + 3 * u * t * t * c2.x + t * t * t * p1.x;
        const y = u * u * u * p0.y + 3 * u * u * t * c1.y + 3 * u * t * t * c2.y + t * t * t * p1.y;
        obstacles.push({ x0: x - 4, y0: y - 4, x1: x + 4, y1: y + 4 });
      }
    });
    // Each island's own layout: its systems on one rank, their resources on
    // the next, centred on each other.
    const ISLAND_GAP = 30;
    const ISLAND_RANK = isLR ? 90 : 70;
    /**
     * One of the two ranks of an island: its systems, or their resources.
     * @typedef {object} GraphIslandRank
     * @property {{ n: string, f: number, r: number }[]} sizes
     * @property {number} span
     * @property {number} depth
     */
    const shapes = islands.map((nodes) => {
      const ranks = /** @type {[GraphIslandRank, GraphIslandRank]} */ (
        [
          nodes.filter((n) => !peripheralNodes.has(n)),
          nodes.filter((n) => peripheralNodes.has(n)),
        ].map((members) => {
          const sizes = members.map((n) => {
            const m = /** @type {GraphNodeMetrics} */ (nodeMetrics.get(n));
            return { n, f: isLR ? m.height : m.width, r: isLR ? m.width : m.height };
          });
          const span =
            sizes.reduce((a, b) => a + b.f, 0) + Math.max(0, sizes.length - 1) * ISLAND_GAP;
          const depth = Math.max(0, ...sizes.map((x) => x.r));
          return { sizes, span, depth };
        })
      );
      const span = Math.max(ranks[0].span, ranks[1].span);
      const depth = ranks[0].depth + ISLAND_RANK + ranks[1].depth;
      return { ranks, span, depth, w: isLR ? depth : span, h: isLR ? span : depth };
    });
    const spots = graphPackIslands(mainBox, obstacles, shapes, overflowSide);
    shapes.forEach((shape, i) => {
      const spot = /** @type {{ x: number, y: number }} */ (spots[i]);
      let rankStart = 0;
      shape.ranks.forEach((rank) => {
        let cursor = (shape.span - rank.span) / 2;
        rank.sizes.forEach(({ n, f }) => {
          const m = /** @type {GraphNodeMetrics} */ (nodeMetrics.get(n));
          const along = rankStart + rank.depth / 2; // rank axis, centred on the rank
          const across = cursor + f / 2;
          g.setNode(n, {
            label: n,
            width: m.width,
            height: m.height,
            x: spot.x + (isLR ? along : across),
            y: spot.y + (isLR ? across : along),
          });
          cursor += f + ISLAND_GAP;
        });
        rankStart += rank.depth + ISLAND_RANK;
      });
    });
    islands.forEach((nodes) => {
      nodes.forEach((from) => {
        (adjMap.get(from) ?? []).forEach((to) => {
          g.setEdge(from, to);
          anchorEdge({ v: from, w: to });
        });
      });
    });
  }

  // ── The "(unrequired)" box, beside or below the graph ────────────
  const unrequiredBox =
    unrequired.length > 0
      ? graphLayoutUnrequiredBox(
          unrequired.map((p) => p.name).sort(graphByCodeUnit),
          extentOf(g.nodes()),
          overflowSide,
        )
      : null;

  // Calculate the actual bounding box of all nodes and clusters after compaction
  let minX = Infinity,
    minY = Infinity,
    maxX = -Infinity,
    maxY = -Infinity;
  g.nodes().forEach((v) => {
    const node = /** @type {GraphMaybeNode} */ (g.node(v));
    if (node?.width === undefined) return;
    const hw = node.width / 2;
    const hh = node.height / 2;
    minX = Math.min(minX, node.x - hw);
    maxX = Math.max(maxX, node.x + hw);
    minY = Math.min(minY, node.y - hh);
    maxY = Math.max(maxY, node.y + hh);
  });

  if (unrequiredBox) {
    minX = Math.min(minX, unrequiredBox.x);
    minY = Math.min(minY, unrequiredBox.y);
    maxX = Math.max(maxX, unrequiredBox.x + unrequiredBox.w);
    maxY = Math.max(maxY, unrequiredBox.y + unrequiredBox.h);
  }

  // Fallback if empty
  if (minX === Infinity) {
    minX = 0;
    minY = 0;
    maxX = 800;
    maxY = 600;
  }

  const contentW = maxX - minX;
  const contentH = maxY - minY;
  const centerX = (minX + maxX) / 2;
  const centerY = (minY + maxY) / 2;

  // Viewport-sized canvas: fill available window height
  // In fullscreen the canvas fills its container instead.
  const holder = svgElement.parentElement;
  const availableH =
    document.body.dataset.graphFs && holder
      ? holder.clientHeight -
        Number.parseFloat(getComputedStyle(holder).paddingTop) -
        Number.parseFloat(getComputedStyle(holder).paddingBottom)
      : window.innerHeight - svgElement.getBoundingClientRect().top - 40;
  svgElement.style.height = String(Math.max(availableH, 300)) + "px";
  const vw = svgElement.clientWidth;
  const vh = svgElement.clientHeight;
  svgElement.setAttribute("viewBox", `0 0 ${String(vw)} ${String(vh)}`);

  // The rainbow's colours, one per source of the drawn edges.
  const rainbowIndex = graphRainbowIndexes(g.edges().map((e) => e.v));
  const rainbowPalette = rainbow ? graphRainbowPalette(rainbowIndex.size) : [];
  // Asked for the source of a drawn edge only, which has its index and its colour.
  /** @param {string} name */
  const rainbowColor = (name) =>
    /** @type {string} */ (rainbowPalette[/** @type {number} */ (rainbowIndex.get(name))]);
  /** @param {string} name */
  const rainbowMarker = (name) => `url(#arrow-rainbow-${String(rainbowIndex.get(name))})`;

  // Defs for arrowheads
  const defs = document.createElementNS("http://www.w3.org/2000/svg", "defs");
  /** @type {[string, string][]} */ ([
    ["arrow", "#94a3b8"],
    ["arrow-red", "#a855f7"],
    ["arrow-orange", "#f97316"],
    ["arrow-green", "#22c55e"],
    ...rainbowPalette.map((color, i) => [`arrow-rainbow-${String(i)}`, color]),
  ]).forEach(([id, color]) => {
    const marker = document.createElementNS("http://www.w3.org/2000/svg", "marker");
    marker.setAttribute("id", id);
    marker.setAttribute("viewBox", "0 0 10 10");
    marker.setAttribute("refX", "10");
    marker.setAttribute("refY", "5");
    marker.setAttribute("markerWidth", "8");
    marker.setAttribute("markerHeight", "8");
    marker.setAttribute("orient", "auto-start-reverse");
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", "M 0 0 L 10 5 L 0 10 z");
    path.setAttribute("fill", color);
    marker.appendChild(path);
    defs.appendChild(marker);
  });
  svgElement.appendChild(defs);

  // Main group for zoom/pan
  const mainG = document.createElementNS("http://www.w3.org/2000/svg", "g");
  mainG.setAttribute("class", "graph-main");
  svgElement.appendChild(mainG);

  // ── Render clusters ──────────────────────────────────────────────
  g.nodes().forEach((v) => {
    // A cluster was given its domain as the label.
    const node = /** @type {dagre.Node & { label: string }} */ (g.node(v));
    if (v.startsWith("domain:")) {
      const cluster = document.createElementNS("http://www.w3.org/2000/svg", "rect");
      cluster.setAttribute("x", String(node.x - node.width / 2));
      cluster.setAttribute("y", String(node.y - node.height / 2));
      cluster.setAttribute("width", String(node.width));
      cluster.setAttribute("height", String(node.height));
      cluster.setAttribute("rx", "12");
      cluster.setAttribute("ry", "12");
      cluster.dataset.domain = node.label;
      const color = graphDomainColor(node.label);
      cluster.setAttribute("fill", color.fill);
      cluster.setAttribute("stroke", color.border);
      cluster.setAttribute("stroke-width", "1.5");
      mainG.appendChild(cluster);

      const label = document.createElementNS("http://www.w3.org/2000/svg", "text");
      label.setAttribute("x", String(node.x - node.width / 2 + 10));
      label.setAttribute("y", String(node.y - node.height / 2 + 17));
      label.dataset.domainLabel = node.label;
      label.setAttribute("fill", color.text);
      label.setAttribute("font-size", "12");
      label.setAttribute("font-weight", "bold");
      label.setAttribute("text-transform", "uppercase");
      label.textContent = node.label;
      mainG.appendChild(label);
    }
  });

  // ── Render the "(unrequired)" box ────────────────────────────────
  const unrequiredByName = new Map(unrequired.map((p) => [p.name, p]));
  if (unrequiredBox) {
    const ns = "http://www.w3.org/2000/svg";
    const boxG = document.createElementNS(ns, "g");
    boxG.setAttribute("id", "graph-unrequired-box");
    boxG.dataset.unrequiredBox = "1";
    const frame = document.createElementNS(ns, "rect");
    frame.setAttribute("x", String(unrequiredBox.x));
    frame.setAttribute("y", String(unrequiredBox.y));
    frame.setAttribute("width", String(unrequiredBox.w));
    frame.setAttribute("height", String(unrequiredBox.h));
    frame.setAttribute("rx", "12");
    frame.setAttribute("fill", "#f8fafc");
    frame.setAttribute("stroke", "#94a3b8");
    frame.setAttribute("stroke-width", "1.5");
    frame.setAttribute("stroke-dasharray", "6 4");
    boxG.appendChild(frame);
    const title = document.createElementNS(ns, "text");
    title.setAttribute("x", String(unrequiredBox.x + 12));
    title.setAttribute("y", String(unrequiredBox.y + 20));
    title.setAttribute("fill", "#64748b");
    title.setAttribute("font-size", "12");
    title.setAttribute("font-weight", "bold");
    title.textContent = "(unrequired)";
    boxG.appendChild(title);
    unrequiredBox.chips.forEach((chip) => {
      const chipG = document.createElementNS(ns, "g");
      chipG.setAttribute("class", "graph-unrequired-chip");
      chipG.dataset.chip = chip.name;
      chipG.style.cursor = "pointer";
      const chipExternal = !!serviceMetaMap.get(chip.name)?.external;
      if (chipExternal) chipG.dataset.external = "1";
      const r = document.createElementNS(ns, "rect");
      r.setAttribute("x", String(chip.x));
      r.setAttribute("y", String(chip.y));
      r.setAttribute("width", String(chip.w));
      r.setAttribute("height", String(chip.h));
      r.setAttribute("rx", "6");
      r.setAttribute("fill", chipExternal ? "#e5e7eb" : "#e0e7ff");
      r.setAttribute("stroke", "#6366f1");
      r.setAttribute("stroke-width", "1");
      chipG.appendChild(r);
      const maxChars = Math.floor((chip.w - 16) / 7);
      const t = document.createElementNS(ns, "text");
      t.setAttribute("x", String(chip.x + chip.w / 2));
      t.setAttribute("y", String(chip.y + chip.h / 2));
      t.setAttribute("text-anchor", "middle");
      t.setAttribute("dominant-baseline", "central");
      t.setAttribute("fill", "#3730a3");
      t.setAttribute("font-size", "12");
      t.setAttribute("font-weight", "600");
      t.textContent =
        chip.name.length > maxChars ? `${chip.name.slice(0, maxChars - 1)}…` : chip.name;
      chipG.appendChild(t);
      const tip = document.createElementNS(ns, "title");
      tip.textContent = chip.name;
      chipG.appendChild(tip);
      boxG.appendChild(chipG);
    });
    mainG.appendChild(boxG);
  }

  // ── Render edges ─────────────────────────────────────────────────
  /** @type {Map<string, GraphEdgeElements>} */
  const edgeElements = new Map(); // "from-->to" -> { path, hitArea }

  g.edges().forEach((e) => {
    const edgeData = g.edge(e);
    const key = `${e.v}-->${e.w}`;
    const isCycle = cycleEdges.has(key);
    // Every edge was given its two points by `anchorEdge`.
    const points = /** @type {dagre.Point[]} */ (edgeData.points);
    const p0 = /** @type {dagre.Point} */ (points[0]);
    const p1 = /** @type {dagre.Point} */ (points[points.length - 1]);

    // Elegant cubic Bezier routing, rank-axis aware (see graphEdgeControls).
    const { c1, c2 } = graphEdgeControls(p0, p1, F, R);
    const d = `M ${String(p0.x)} ${String(p0.y)} C ${String(c1.x)} ${String(c1.y)}, ${String(c2.x)} ${String(c2.y)}, ${String(p1.x)} ${String(p1.y)}`;

    // Invisible wide hit area for hover
    const hitArea = document.createElementNS("http://www.w3.org/2000/svg", "path");
    hitArea.setAttribute("d", d);
    hitArea.setAttribute("stroke", "transparent");
    hitArea.setAttribute("stroke-width", "16");
    hitArea.setAttribute("fill", "none");
    hitArea.setAttribute("class", "edge-hit");
    hitArea.dataset.from = e.v;
    hitArea.dataset.to = e.w;
    mainG.appendChild(hitArea);

    // Visible edge
    const isMissing = missingEdgeKeys.has(key);
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", d);
    const isBidirectionalPubSub = pubsubBidirectional.has(key);
    const firstDep = (edgeLabels.get(key) ?? [])[0];
    const hFlags = edgeHighlightFlags.get((firstDep?.flag_key ?? "") || key);
    // One decision for colour, width and dash together: they were previously
    // set in separate passes, and the later pass overwrote the dash the
    // stale/dangling branches had just chosen.
    let edgeColor, edgeWidth, markerEnd;
    let dashArray = null;
    const isPeripheral = peripheralEdges.has(key);
    if (isPeripheral) {
      // Outside Sanshain: a thin dashed line, slate or its source's rainbow
      // colour, never a pin's warning colour.
      edgeColor = rainbow ? rainbowColor(e.v) : "#64748b";
      edgeWidth = "1.5";
      dashArray = "4 3";
      markerEnd = rainbow ? rainbowMarker(e.v) : "url(#arrow)";
    } else if (isCycle) {
      edgeColor = "#a855f7";
      edgeWidth = "3";
      markerEnd = "url(#arrow-red)";
    } else if (isMissing) {
      edgeColor = "#f97316";
      edgeWidth = "2";
      dashArray = "6 3";
      markerEnd = "url(#arrow-orange)";
    } else if (hFlags?.retired) {
      // san-1076: the Producer is retired; this Consumer must move off it.
      edgeColor = "#b45309";
      edgeWidth = "3";
      markerEnd = "url(#arrow-orange)";
    } else if (hFlags?.dangling) {
      // The pinned version no longer exists (deleted); heals on re-provide.
      // Ranked above the messaging shapes below: those describe how an edge is
      // wired, this says the edge points at nothing. ADR-0005's "never
      // silently healthy" fails if a dangling AsyncAPI pin can be drawn as an
      // ordinary pub/sub link.
      edgeColor = "#ea580c";
      edgeWidth = "2";
      dashArray = "2 5";
      markerEnd = "url(#arrow-orange)";
    } else if (hFlags?.stale) {
      // Main view: the pin was not refreshed since the staleness boundary.
      edgeColor = "#f59e0b";
      edgeWidth = "2";
      dashArray = "3 4";
      markerEnd = "url(#arrow)";
    } else if (isBidirectionalPubSub) {
      edgeColor = rainbow ? rainbowColor(e.v) : "#94a3b8";
      edgeWidth = "2";
      dashArray = "6 3";
      markerEnd = "";
    } else if (hFlags?.conflict) {
      // Main view: the pin lags the producer's trunk version by a major.
      edgeColor = "#dc2626";
      edgeWidth = "3";
      markerEnd = "url(#arrow-red)";
    } else {
      edgeColor = rainbow ? rainbowColor(e.v) : "#94a3b8";
      edgeWidth = "2";
      markerEnd = rainbow ? rainbowMarker(e.v) : "url(#arrow)";
    }
    path.setAttribute("stroke", edgeColor);
    path.setAttribute("stroke-width", edgeWidth);
    path.setAttribute("fill", "none");
    if (markerEnd) path.setAttribute("marker-end", markerEnd);
    path.setAttribute("class", "graph-edge");
    path.dataset.from = e.v;
    path.dataset.to = e.w;
    if (isPeripheral) path.dataset.edgeType = "peripheral";
    else if (isCycle) path.dataset.edgeType = "circular";
    else if (isMissing) path.dataset.edgeType = "missing";
    else if (isBidirectionalPubSub) path.dataset.edgeType = "pubsub-bidir";
    else path.dataset.edgeType = "normal";
    // Independent highlight flags + base styling, so the Outdated /
    // Snapshot-pinned toggles can restyle and restore without a redraw. The
    // stale/dangling colors live in edgeColor above, so baseStroke keeps them.
    path.dataset.outdated = hFlags?.outdated ? "1" : "0";
    path.dataset.breakingOutdated = hFlags?.breakingOutdated ? "1" : "0";
    path.dataset.snapshot = hFlags?.snapshot ? "1" : "0";
    path.dataset.conflict = hFlags?.conflict ? "1" : "0";
    path.dataset.stale = hFlags?.stale ? "1" : "0";
    path.dataset.dangling = hFlags?.dangling ? "1" : "0";
    path.dataset.retired = hFlags?.retired ? "1" : "0";
    path.dataset.baseStroke = edgeColor;
    path.dataset.baseWidth = edgeWidth;
    if (dashArray) path.setAttribute("stroke-dasharray", dashArray);
    mainG.appendChild(path);

    edgeElements.set(key, { path, hitArea });
  });

  // ── Render nodes ─────────────────────────────────────────────────
  /** @type {Map<string, SVGGElement>} */
  const nodeElements = new Map(); // nodeName -> group element

  for (const node of allNodes) {
    const nd = g.node(node);
    const isClient = clientNodes.has(node);
    const isService = serviceNodes.has(node);

    const isMissingService = missingServices.has(node);
    const badges = nodeBadges.get(node) ?? { provides: [], requires: [] };

    // Determine node colors
    let fill, stroke, textColor;

    const isPeripheralNode = peripheralNodes.has(node);
    const isMissingComponent = isPeripheralNode && node.startsWith("component:");
    const isTopicNode = topicNodes.has(node);
    const isUnownedTopic = unownedTopicNodes.has(node);
    if (isUnownedTopic) {
      fill = "#fff7ed";
      stroke = "#f97316";
      textColor = "#9a3412";
    } else if (isTopicNode) {
      fill = "#e0f2fe";
      stroke = "#0284c7";
      textColor = "#075985";
    } else if (isMissingComponent) {
      fill = "#fff7ed";
      stroke = "#f97316";
      textColor = "#9a3412";
    } else if (isPeripheralNode) {
      fill = "#f1f5f9";
      stroke = "#64748b";
      textColor = "#334155";
    } else if (isMissingService) {
      fill = "#fff7ed";
      stroke = "#f97316";
      textColor = "#9a3412";
    } else if (isClient && isService) {
      fill = "#fef3c7";
      stroke = "#f59e0b";
      textColor = "#92400e";
    } else if (isService) {
      fill = "#e0e7ff";
      stroke = "#6366f1";
      textColor = "#3730a3";
    } else {
      fill = "#ccfbf1";
      stroke = "#14b8a6";
      textColor = "#115e59";
    }
    // An external Producer (not the company's own) keeps the border of its
    // role but gets a light grey fill: "none of us".
    const isExternal = !!serviceMetaMap.get(node)?.external;
    if (isExternal) fill = "#e5e7eb";

    const group = document.createElementNS("http://www.w3.org/2000/svg", "g");
    group.setAttribute("class", "graph-node");
    if (isExternal) group.dataset.external = "1";
    group.dataset.node = node;
    group.dataset.provides = badges.provides.join(",");
    group.dataset.requires = badges.requires.join(",");
    // Set role for legend highlighting
    if (isTopicNode) group.dataset.role = "topic";
    else if (isMissingComponent) group.dataset.role = "missing-component";
    else if (isPeripheralNode) group.dataset.role = "peripheral";
    else if (isMissingService) group.dataset.role = "missing";
    else if (isClient && isService) group.dataset.role = "both";
    else if (isService) group.dataset.role = "service";
    else group.dataset.role = "client";
    group.style.cursor = "pointer";

    const cx = nd.x,
      cy = nd.y,
      hw = nd.width / 2,
      hh = nd.height / 2;

    // Draw standard rectangle
    const rect = document.createElementNS("http://www.w3.org/2000/svg", "rect");
    rect.setAttribute("x", String(cx - hw));
    rect.setAttribute("y", String(cy - hh));
    rect.setAttribute("width", String(nd.width));
    rect.setAttribute("height", String(nd.height));
    rect.setAttribute("rx", "8");
    rect.setAttribute("ry", "8");
    rect.setAttribute("fill", fill);
    rect.setAttribute("stroke", stroke);
    rect.setAttribute("stroke-width", "2");
    if (isMissingService || isMissingComponent || isUnownedTopic)
      rect.setAttribute("stroke-dasharray", "6 3");
    else if (isPeripheralNode) rect.setAttribute("stroke-dasharray", "4 3");
    group.appendChild(rect);

    // san-1076: a retired Producer a live Consumer still requires.
    if (window.graphRetiredNodes.has(node)) {
      group.dataset.retired = "1";
      const skull = document.createElementNS("http://www.w3.org/2000/svg", "text");
      skull.setAttribute("x", String(cx + hw - 10));
      skull.setAttribute("y", String(cy - hh + 14));
      skull.setAttribute("font-size", "13");
      skull.setAttribute("text-anchor", "middle");
      skull.textContent = "☠";
      const tip = document.createElementNS("http://www.w3.org/2000/svg", "title");
      tip.textContent = "Retired: its Consumers must move off it";
      skull.appendChild(tip);
      group.appendChild(skull);
    }

    // Top-left "!" for a missing service.
    if (isMissingService) {
      const sym = document.createElementNS("http://www.w3.org/2000/svg", "text");
      sym.setAttribute("x", String(cx - hw + 8));
      sym.setAttribute("y", String(cy - hh + 13));
      sym.setAttribute("font-size", "12");
      sym.setAttribute("font-weight", "bold");
      sym.setAttribute("fill", textColor);
      sym.setAttribute("text-anchor", "middle");
      sym.textContent = "!";
      group.appendChild(sym);
    }

    // Double border for "both" nodes
    if (isClient && isService && !isPeripheralNode) {
      const inner = document.createElementNS("http://www.w3.org/2000/svg", "rect");
      inner.setAttribute("x", String(nd.x - nd.width / 2 + 4));
      inner.setAttribute("y", String(nd.y - nd.height / 2 + 4));
      inner.setAttribute("width", String(nd.width - 8));
      inner.setAttribute("height", String(nd.height - 8));
      inner.setAttribute("rx", "5");
      inner.setAttribute("ry", "5");
      inner.setAttribute("fill", "none");
      inner.setAttribute("stroke", stroke);
      inner.setAttribute("stroke-width", "1");
      inner.setAttribute("stroke-opacity", "0.5");
      group.appendChild(inner);
    }

    const m = /** @type {GraphNodeMetrics} */ (nodeMetrics.get(node));
    const meta = serviceMetaMap.get(node);
    const lineH = 20;
    const totalTextH = m.lines.length * lineH;
    // The domain on the node: a coloured edge on the left and its name in a
    // line below the service name, which moves up to make room.
    const domainShift = m.domain ? GRAPH_DOMAIN_LINE_H / 2 : 0;
    if (m.domain) {
      const color = graphDomainColor(m.domain);
      group.dataset.nodeDomain = m.domain;
      const edge = document.createElementNS("http://www.w3.org/2000/svg", "rect");
      edge.setAttribute("x", String(cx - hw + 2));
      edge.setAttribute("y", String(cy - hh + 6));
      edge.setAttribute("width", "4");
      edge.setAttribute("height", String(Math.max(0, nd.height - 12)));
      edge.setAttribute("rx", "2");
      edge.setAttribute("fill", color.border);
      edge.dataset.domainEdge = "1";
      group.appendChild(edge);
      const line = document.createElementNS("http://www.w3.org/2000/svg", "text");
      line.setAttribute("x", String(nd.x));
      line.setAttribute(
        "y",
        String(nd.y + totalTextH / 2 + domainShift - GRAPH_DOMAIN_LINE_H / 2 + 2),
      );
      line.setAttribute("text-anchor", "middle");
      line.setAttribute("dominant-baseline", "central");
      line.setAttribute("fill", color.text);
      line.setAttribute("font-size", "11");
      line.setAttribute("font-weight", "600");
      line.setAttribute("font-family", "ui-sans-serif, system-ui, sans-serif");
      line.dataset.domainLine = "1";
      line.textContent = m.domain;
      group.appendChild(line);
    }
    const hasIcon = !!meta?.icon;
    const textXOffset = hasIcon ? 15 : 0;

    if (hasIcon) {
      const iconText = document.createElementNS("http://www.w3.org/2000/svg", "text");
      iconText.setAttribute("x", String(nd.x - m.width / 2 + 20));
      iconText.setAttribute("y", String(nd.y));
      iconText.setAttribute("text-anchor", "middle");
      iconText.setAttribute("dominant-baseline", "central");
      iconText.setAttribute("font-size", "20");
      iconText.textContent = /** @type {string} */ (meta.icon);
      group.appendChild(iconText);
    }

    m.lines.forEach((line, i) => {
      const text = document.createElementNS("http://www.w3.org/2000/svg", "text");
      text.setAttribute("x", String(nd.x + textXOffset));
      text.setAttribute("y", String(nd.y - totalTextH / 2 - domainShift + i * lineH + lineH / 2));
      text.setAttribute("text-anchor", "middle");
      text.setAttribute("dominant-baseline", "central");
      text.setAttribute("fill", textColor);
      text.setAttribute("font-size", "16");
      text.setAttribute("font-family", "ui-sans-serif, system-ui, sans-serif");
      text.setAttribute("font-weight", "600");
      text.textContent = line;
      group.appendChild(text);
    });

    if (isPeripheralNode || node.length > 25) {
      // Show full name on hover if it was wrapped/truncated
      const title = document.createElementNS("http://www.w3.org/2000/svg", "title");
      title.textContent = node;
      group.appendChild(title);
    }

    // Main view: label the producer with its trunk version.
    if (isMainView && trunkVersionMap) {
      const trunkV =
        (trunkVersionMap.get(`${node}|openapi`) ?? "") ||
        (trunkVersionMap.get(`${node}|asyncapi`) ?? "") ||
        trunkVersionMap.get(`${node}|proto`);
      if (trunkV) {
        const svcMeta = serviceMetaMap.get(node);
        const staleBefore = report.trunk_stale_before;
        const newestTrunkStamp = (svcMeta?.versions ?? [])
          .flatMap((v) => (v.trunk_provided_at ? [v.trunk_provided_at] : []))
          .sort(graphByCodeUnit)
          .pop();
        const isStale = staleBefore && newestTrunkStamp && newestTrunkStamp < staleBefore;
        const vText = document.createElementNS("http://www.w3.org/2000/svg", "text");
        // Bottom-right when requires badges take the bottom-left.
        const besideBadges = badges.requires.length > 0;
        vText.setAttribute("x", String(besideBadges ? nd.x + nd.width / 2 - 8 : nd.x));
        vText.setAttribute("y", String(nd.y + nd.height / 2 - 7));
        vText.setAttribute("text-anchor", besideBadges ? "end" : "middle");
        vText.setAttribute("fill", isStale ? "#f59e0b" : textColor);
        vText.setAttribute("font-size", "10");
        vText.setAttribute("font-family", "ui-monospace, monospace");
        vText.setAttribute("opacity", "0.9");
        vText.textContent = isStale ? `⚠ v${trunkV}` : `v${trunkV}`;
        group.appendChild(vText);
      }
    }

    // Badges straddle the node's edges, drawn last so they sit on top:
    // provides solid on the top edge right-aligned, requires outlined on the
    // bottom edge left-aligned, both in the fixed REST, gRPC, MSG order.
    const nTop = nd.y - nd.height / 2;
    const nRight = nd.x + nd.width / 2;
    const nLeft = nd.x - nd.width / 2;
    badges.provides.forEach((kind, i) => {
      const fromRight = badges.provides.length - 1 - i;
      graphDrawBadge(group, "provides", kind, nRight - 4 - fromRight * 24, nTop + 2);
    });
    badges.requires.forEach((kind, i) => {
      graphDrawBadge(group, "requires", kind, nLeft + 4 + i * 24, nTop + nd.height - 2);
    });

    mainG.appendChild(group);
    nodeElements.set(node, group);
  }

  // ── Tooltip ──────────────────────────────────────────────────────
  /** @type {ReturnType<typeof setTimeout> | null} */
  let tooltipHideTimer = null;
  // Hovering opens the panel only after the mouse has rested on a node or
  // edge for a while: a cursor crossing the graph must not pop panels along
  // its way. Once a panel is open, moving onto a neighbour switches at once.
  /** @type {ReturnType<typeof setTimeout> | null} */
  let tooltipShowTimer = null;
  // Typed as present for the functions below, which run once it is: on the first draw the
  // lookup finds nothing and the panel is made here.
  let tooltip = /** @type {HTMLElement} */ (document.getElementById("graph-tooltip"));
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition -- On the first draw the panel does not exist yet, whatever the type above says.
  if (!tooltip) {
    tooltip = document.createElement("div");
    tooltip.id = "graph-tooltip";
    tooltip.className =
      "fixed pointer-events-auto bg-slate-900/95 text-slate-100 p-3 rounded-xl text-xs font-sans leading-relaxed z-[1000] hidden max-w-sm shadow-2xl border border-slate-700/50 backdrop-blur-md transition-opacity duration-200";
    document.body.appendChild(tooltip);
  }

  // Re-bind tooltip mouse handlers every render so they reference the current closure
  tooltip.onmouseenter = () => {
    if (tooltipHideTimer) {
      clearTimeout(tooltipHideTimer);
      tooltipHideTimer = null;
    }
  };
  tooltip.onmouseleave = () => {
    hideTooltip();
  };

  /**
   * @param {MouseEvent} e
   * @param {string} from
   * @param {string} to
   */
  function showTooltip(e, from, to) {
    if (tooltipHideTimer) {
      clearTimeout(tooltipHideTimer);
      tooltipHideTimer = null;
    }
    const key = `${from}-->${to}`;
    const endpoints = edgeLabels.get(key);
    if (!endpoints || endpoints.length === 0) return;

    tooltip.innerHTML = `
      <div class="mb-2 pb-1 border-b border-slate-700/50">
        <div class="text-[10px] text-slate-400 font-bold uppercase tracking-wider mb-0.5">Dependency</div>
        <div class="font-bold text-indigo-300 truncate">${_graphEscapeHtml(from)} <span class="text-slate-500 mx-0.5">→</span> ${_graphEscapeHtml(to)}</div>
      </div>
      <div class="space-y-1.5 max-h-64 overflow-y-auto pr-1 custom-scrollbar">
        ${endpoints
          .sort((a, b) => (a.path + a.method).localeCompare(b.path + b.method))
          .map((d) => {
            const method = d.method || "GET";
            const path = d.path || "/";
            const type = d.api_type || "OpenAPI";

            if (d.peripheral) {
              return `<div class="text-slate-300 text-[11px] py-1">depends on <span class="font-mono">${_graphEscapeHtml(path)}</span> <span class="text-slate-500">(Backstage)</span></div>`;
            }

            if (d.unfulfilled) {
              return `<div class="text-slate-300 text-[11px] py-1"><span class="font-mono text-indigo-400 font-bold">${_graphEscapeHtml(method)}</span> <span class="font-mono">${_graphEscapeHtml(path)}</span> <span class="text-slate-500">(nobody provides this channel yet)</span></div>`;
            }

            const url = `/yaml.html?service=${encodeURIComponent(to)}&api_type=${encodeURIComponent(type)}&version=${encodeURIComponent((d.version ?? "") || "")}&path=${encodeURIComponent(path)}&method=${encodeURIComponent(method)}`;

            let methodClass = "text-indigo-400";
            if (method === "POST" || method === "PUB") methodClass = "text-emerald-400";
            if (method === "DELETE") methodClass = "text-rose-400";
            if (method === "PUT") methodClass = "text-amber-400";

            const supersededBy = graphSupersededBy(d, latestGaMap);
            const deprecatedBadge = d.deprecated
              ? '<span class="px-1 py-0.5 rounded-sm bg-amber-500/20 text-amber-400 border border-amber-500/30 text-[9px] font-bold ml-1">DEPRECATED</span>'
              : "";

            return `
            <a href="${url}" class="group block p-1.5 rounded-sm bg-white/5 hover:bg-indigo-500/20 border border-transparent hover:border-indigo-500/30 transition-all">
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-1">
                  <span class="font-mono text-[11px] ${methodClass} font-bold">${_graphEscapeHtml(method)}</span>
                  ${deprecatedBadge}
                </div>
                <span class="text-[10px] text-slate-500 group-hover:text-indigo-300 transition-colors">${_graphEscapeHtml(type)} ${_graphEscapeHtml(String((d.version ?? "") || ""))}${d.stability === "snapshot" ? ' <span class="text-amber-400 font-bold">SNAP</span>' : ""}</span>
              </div>
              <div class="font-mono text-[11px] text-slate-300 truncate group-hover:text-white transition-colors" title="${_graphEscapeHtml(path)}">${_graphEscapeHtml(path)}</div>
              ${supersededBy ? `<div data-superseded class="text-[10px] text-rose-400 font-semibold">superseded by ${_graphEscapeHtml(supersededBy)} ga</div>` : ""}
            </a>
          `;
          })
          .join("")}
      </div>
    `;
    tooltip.style.display = "block";
    tooltip.style.opacity = "0";

    // Position — overlap cursor by 2px so mouse can reach tooltip without gap
    let x = e.clientX + 8;
    let y = e.clientY + 8;

    tooltip.style.left = String(x) + "px";
    tooltip.style.top = String(y) + "px";

    // Check for viewport overflow
    const rect = tooltip.getBoundingClientRect();
    if (x + rect.width > window.innerWidth - 20) {
      x = e.clientX - rect.width - 4;
    }
    if (y + rect.height > window.innerHeight - 20) {
      y = e.clientY - rect.height - 4;
    }

    tooltip.style.left = String(Math.max(10, x)) + "px";
    tooltip.style.top = String(Math.max(10, y)) + "px";
    tooltip.style.opacity = "1";
  }

  // `member`: the scope producer behind an "(unrequired)" chip, whose panel
  // adds its version lines and when it was last provided.
  /**
   * @param {MouseEvent} e
   * @param {string} name
   * @param {GraphScopeProducer} [member]
   */
  function showNodeTooltip(e, name, member) {
    if (tooltipHideTimer) {
      clearTimeout(tooltipHideTimer);
      tooltipHideTimer = null;
    }

    if (unownedChannelNodes.has(name)) {
      tooltip.innerHTML = `
        <div class="text-[10px] text-slate-400 font-bold uppercase tracking-wider mb-0.5">Unprovided Channel</div>
        <div class="font-bold text-white break-all">${_graphEscapeHtml(name)}</div>
        <div class="text-[11px] text-slate-400 mt-1">Subscribed to in an AsyncAPI document, but no Producer publishes this channel yet.</div>
      `;
      tooltip.style.display = "block";
      tooltip.style.left = String(Math.max(10, e.clientX + 8)) + "px";
      tooltip.style.top = String(Math.max(10, e.clientY + 8)) + "px";
      tooltip.style.opacity = "1";
      return;
    }

    if (topicNodes.has(name)) {
      const publishers = deps
        .filter((d) => d.topic_edge && d.service === name)
        .map((d) => d.client)
        .sort(graphByCodeUnit);
      const subscribers = deps
        .filter((d) => d.topic_edge && d.client === name)
        .map((d) => d.service)
        .sort(graphByCodeUnit);
      /** @param {string[]} items */
      const list = (items) =>
        items.length
          ? items.map((n) => `<span class="font-mono">${_graphEscapeHtml(n)}</span>`).join(", ")
          : '<span class="text-slate-500">nobody</span>';
      tooltip.innerHTML = `
        <div class="text-[10px] ${unownedTopicNodes.has(name) ? "text-orange-400" : "text-sky-400"} font-bold uppercase tracking-wider mb-0.5">${unownedTopicNodes.has(name) ? "Unprovided topic" : "Topic"}</div>
        <div class="font-bold text-white break-all">${_graphEscapeHtml(name.slice("topic:".length))}</div>
        <div class="text-[11px] text-slate-300 mt-1" data-panel="publishers">Published by ${list(publishers)}</div>
        <div class="text-[11px] text-slate-300" data-panel="subscribers">Subscribed by ${list(subscribers)}</div>
      `;
      tooltip.style.display = "block";
      tooltip.style.left = String(Math.max(10, e.clientX + 8)) + "px";
      tooltip.style.top = String(Math.max(10, e.clientY + 8)) + "px";
      tooltip.style.opacity = "1";
      return;
    }

    if (name.startsWith("component:")) {
      const dependents = deps
        .filter((d) => d.peripheral && d.service === name)
        .map((d) => d.client)
        .sort(graphByCodeUnit);
      tooltip.innerHTML = `
        <div class="text-[10px] text-orange-400 font-bold uppercase tracking-wider mb-0.5">Missing component</div>
        <div class="font-bold text-white break-all">${_graphEscapeHtml(graphPeripheralLabel(name))}</div>
        <div class="text-[11px] text-slate-400 mt-1">Declared under dependsOn in the Backstage catalog-info of ${_graphEscapeHtml(dependents.join(", "))}, but no Sanshain system of that name provides or requires anything yet.</div>
      `;
      tooltip.style.display = "block";
      tooltip.style.left = String(Math.max(10, e.clientX + 8)) + "px";
      tooltip.style.top = String(Math.max(10, e.clientY + 8)) + "px";
      tooltip.style.opacity = "1";
      return;
    }

    if (name.startsWith("resource:")) {
      tooltip.innerHTML = `
        <div class="text-[10px] text-slate-400 font-bold uppercase tracking-wider mb-0.5">Peripheral Resource</div>
        <div class="font-bold text-white break-all">${_graphEscapeHtml(name)}</div>
        <div class="text-[11px] text-slate-400 mt-1">Outside Sanshain — declared in a system's Backstage catalog-info.yaml (dependsOn).</div>
      `;
      tooltip.style.display = "block";
      tooltip.style.left = String(Math.max(10, e.clientX + 8)) + "px";
      tooltip.style.top = String(Math.max(10, e.clientY + 8)) + "px";
      tooltip.style.opacity = "1";
      return;
    }

    // What the node provides and requires, as the badges show it — a chip's
    // producer has no edges, so it only provides its scoped lines.
    const badges = member
      ? (graphNodeBadges({}, []).get(name) ?? { provides: [], requires: [] })
      : nodeBadges.get(name);
    const lastProvided = member ? graphLastProvided(member.versions) : null;
    const memberLines = member
      ? `<div class="mt-2 text-[11px] text-slate-300 font-mono break-words" data-panel="versions">${_graphEscapeHtml(graphVersionLinesText(member.versions))}</div>
         <div class="text-[10px] text-slate-400" data-panel="last-provided">${lastProvided ? `last provided ${_graphEscapeHtml(lastProvided.slice(0, 16).replace("T", " "))}` : "last provided: unknown at this instant"}</div>`
      : "";
    // Owner, description and link chips from the system's catalog-info
    // (#48), below the version lines; rides the scope payload.
    const systems = window.graphScopeData?.systems ?? {};
    const annotations = window.graphScopeData?.system_annotations ?? {};
    const contextBlock =
      systemContextHtml(systems[name], true) + annotationsHtml(annotations[name], true);
    const contextLines = contextBlock ? `<div class="mt-2">${contextBlock}</div>` : "";

    // The graph draws Producers and Consumers as the same kind of node, but the
    // two have different pages. `services_detailed` lists Producers only, so a
    // node missing from it consumes without providing — sending it to
    // producers.html asks for a version line that does not exist and lands on
    // "Fetch error: 404".
    const isProducer = (report.services_detailed ?? []).some((s) => s.name === name);
    const href = isProducer
      ? `/producers.html?service=${encodeURIComponent(name)}`
      : `/consumers.html?name=${encodeURIComponent(name)}`;

    tooltip.innerHTML = `
      <div class="mb-3 pb-2 border-b border-slate-700/50">
        <div class="text-[10px] text-slate-400 font-bold uppercase tracking-wider mb-0.5">${isProducer ? "Producer" : "Consumer"} Node</div>
        <div class="font-bold text-lg text-white truncate mb-1">${_graphEscapeHtml(name)}</div>
        ${graphBadgeSummaryHtml(badges)}
        ${memberLines}
        ${contextLines}
      </div>
      <div class="space-y-3">
        <a href="${href}" class="flex items-center justify-center gap-2 w-full py-2 px-3 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white font-medium transition-all shadow-lg shadow-indigo-500/20">
          <span>View ${isProducer ? "Service" : "Consumer"} Details</span>
          <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M14 5l7 7m0 0l-7 7m7-7H3"/></svg>
        </a>
      </div>
    `;

    tooltip.style.display = "block";
    tooltip.style.opacity = "0";

    // Position — overlap cursor by 2px so mouse can reach tooltip without gap
    let x = e.clientX + 8;
    let y = e.clientY + 8;
    tooltip.style.left = String(x) + "px";
    tooltip.style.top = String(y) + "px";

    const rect = tooltip.getBoundingClientRect();
    if (x + rect.width > window.innerWidth - 20) x = e.clientX - rect.width - 4;
    if (y + rect.height > window.innerHeight - 20) y = e.clientY - rect.height - 4;

    tooltip.style.left = String(Math.max(10, x)) + "px";
    tooltip.style.top = String(Math.max(10, y)) + "px";
    tooltip.style.opacity = "1";
  }

  function hideTooltip() {
    if (tooltipHideTimer) clearTimeout(tooltipHideTimer);
    tooltipHideTimer = setTimeout(() => {
      tooltip.style.display = "none";
    }, 300);
  }

  /**
   * @param {(e: MouseEvent) => void} show
   * @returns {(e: MouseEvent) => void}
   */
  const hoverThen = (show) => (e) => {
    if (tooltipShowTimer) clearTimeout(tooltipShowTimer);
    if (tooltip.style.display === "block") {
      show(e);
      return;
    }
    tooltipShowTimer = setTimeout(() => {
      tooltipShowTimer = null;
      show(e);
    }, GRAPH_HOVER_DELAY_MS);
  };
  const leave = () => {
    if (tooltipShowTimer) {
      clearTimeout(tooltipShowTimer);
      tooltipShowTimer = null;
    }
    hideTooltip();
  };

  // Edge hover
  /** @type {NodeListOf<SVGPathElement>} */ (
    mainG.querySelectorAll(".edge-hit, .graph-edge")
  ).forEach((el) => {
    el.addEventListener(
      "mouseenter",
      hoverThen((e) => {
        showTooltip(
          e,
          /** @type {string} */ (el.dataset.from),
          /** @type {string} */ (el.dataset.to),
        );
      }),
    );
    el.addEventListener("mouseleave", leave);
  });

  // Node hover
  /** @type {NodeListOf<SVGGElement>} */ (mainG.querySelectorAll(".graph-node")).forEach((el) => {
    el.addEventListener(
      "mouseenter",
      hoverThen((e) => {
        showNodeTooltip(e, /** @type {string} */ (el.dataset.node));
      }),
    );
    el.addEventListener("mouseleave", leave);
  });

  // An "(unrequired)" chip opens the node panel on click.
  /** @type {NodeListOf<SVGGElement>} */ (mainG.querySelectorAll(".graph-unrequired-chip")).forEach(
    (el) => {
      el.addEventListener("click", (e) => {
        e.stopPropagation();
        showNodeTooltip(
          e,
          /** @type {string} */ (el.dataset.chip),
          unrequiredByName.get(/** @type {string} */ (el.dataset.chip)),
        );
      });
      el.addEventListener("mousedown", (e) => {
        e.stopPropagation();
      });
      el.addEventListener("mouseleave", hideTooltip);
    },
  );

  // ── Click-to-highlight ───────────────────────────────────────────
  /** @type {string | null} */
  let highlighted = null;

  /** @param {string} nodeName */
  function highlightNode(nodeName) {
    if (highlighted === nodeName) {
      clearHighlight();
      return;
    }
    highlighted = nodeName;

    // Find connected nodes (direct neighbors)
    /** @type {Set<string | undefined>} */
    const connected = new Set([nodeName]);
    /** @type {Set<string>} */
    const connectedEdges = new Set();
    for (const [key] of edgeLabels) {
      const [from, to] = key.split("-->");
      if (from === nodeName || to === nodeName) {
        connected.add(from);
        connected.add(to);
        connectedEdges.add(key);
      }
    }

    // Dim everything, then highlight connected
    nodeElements.forEach((el, name) => {
      el.style.opacity = connected.has(name) ? "1" : "0.15";
      el.style.transition = "opacity 0.2s";
    });
    edgeElements.forEach((els, key) => {
      const op = connectedEdges.has(key) ? "1" : "0.1";
      els.path.style.opacity = op;
      els.path.style.transition = "opacity 0.2s";
    });
  }

  function clearHighlight() {
    highlighted = null;
    nodeElements.forEach((el) => {
      el.style.opacity = "1";
      el.style.transition = "opacity 0.2s";
    });
    edgeElements.forEach((els) => {
      els.path.style.opacity = "1";
      els.path.style.transition = "opacity 0.2s";
    });
  }

  /** @type {NodeListOf<SVGGElement>} */ (mainG.querySelectorAll(".graph-node")).forEach((el) => {
    el.addEventListener("click", (e) => {
      e.stopPropagation();
      highlightNode(/** @type {string} */ (el.dataset.node));
    });
  });

  // Handler properties, not listeners: the canvas outlives every redraw, and
  // added listeners piled up one set per redraw.
  svgElement.onclick = clearHighlight;

  // ── Legend hover-to-highlight ────────────────────────────────────
  // Expose nodeElements/edgeElements so the legend hover code can access them
  window._graphNodeElements = nodeElements;
  window._graphEdgeElements = edgeElements;

  // Re-apply the persistent Outdated / Snapshot-pinned highlight toggles.
  applyGraphHighlights();

  // ── Zoom & Pan ───────────────────────────────────────────────────
  let scale = 1;
  let panX = 0;
  let panY = 0;
  let isPanning = false,
    startX = 0,
    startY = 0;

  function fitToView() {
    const curVw = svgElement.viewBox.baseVal.width || vw;
    const curVh = svgElement.viewBox.baseVal.height || vh;
    const pad = 40; // use a reasonable padding
    scale = Math.min((curVw - pad * 2) / contentW, (curVh - pad * 2) / contentH);

    // Limit max scale to avoid pixelated nodes on tiny graphs
    if (scale > 1.2) scale = 1.2;

    // Pan to center the content
    panX = curVw / 2 - centerX * scale;
    panY = curVh / 2 - centerY * scale;

    updateTransform();
  }

  _graphFitToView = fitToView;
  fitToView();

  function updateTransform() {
    mainG.setAttribute(
      "transform",
      `translate(${String(panX)},${String(panY)}) scale(${String(scale)})`,
    );
  }

  svgElement.onwheel = (e) => {
    e.preventDefault();
    const delta = e.deltaY > 0 ? 0.9 : 1.1;
    const newScale = Math.max(0.2, Math.min(3, scale * delta));

    // Convert mouse position from screen pixels to SVG viewBox coordinates
    const rect = svgElement.getBoundingClientRect();
    const vb = svgElement.viewBox.baseVal;
    const mx = ((e.clientX - rect.left) / rect.width) * vb.width;
    const my = ((e.clientY - rect.top) / rect.height) * vb.height;

    // Zoom toward cursor in SVG space
    panX = mx - (mx - panX) * (newScale / scale);
    panY = my - (my - panY) * (newScale / scale);
    scale = newScale;
    updateTransform();
  };

  svgElement.onmousedown = (e) => {
    if (e.button !== 0) return;
    isPanning = true;
    startX = e.clientX;
    startY = e.clientY;
    svgElement.style.cursor = "grabbing";
  };

  // A drag may leave the canvas, so moving and letting go are watched on the
  // window: the previous redraw's pair is taken off first.
  graphDetachPan();
  /** @param {MouseEvent} e */
  const onMove = (e) => {
    if (!isPanning) return;
    const rect = svgElement.getBoundingClientRect();
    const vb = svgElement.viewBox.baseVal;
    const dx = ((e.clientX - startX) / rect.width) * vb.width;
    const dy = ((e.clientY - startY) / rect.height) * vb.height;
    panX += dx;
    panY += dy;
    startX = e.clientX;
    startY = e.clientY;
    updateTransform();
  };
  const onUp = () => {
    isPanning = false;
    svgElement.style.cursor = "default";
  };
  window.addEventListener("mousemove", onMove);
  window.addEventListener("mouseup", onUp);
  _graphPanHandlers = { onMove, onUp };
}

// The window handlers of the drawn graph's pan, so a redraw or the domain
// view can take them off.
/** @type {{ onMove: (e: MouseEvent) => void, onUp: () => void } | null} */
let _graphPanHandlers = null;
function graphDetachPan() {
  if (!_graphPanHandlers) return;
  window.removeEventListener("mousemove", _graphPanHandlers.onMove);
  window.removeEventListener("mouseup", _graphPanHandlers.onUp);
  _graphPanHandlers = null;
}
window.graphDetachPan = graphDetachPan;

/**
 * Returns the SVG markup string for copy/download.
 */
/**
 * @param {Element} svgElement
 * @returns {string}
 */
function getCustomGraphSVG(svgElement) {
  const clone = /** @type {Element} */ (svgElement.cloneNode(true));
  if (!clone.getAttribute("xmlns")) {
    clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  }
  return clone.outerHTML;
}

/**
 * Exports the current graph to a PNG image.
 */
/** @param {string} currentGraphMode */
function exportToPng(currentGraphMode) {
  /** @type {SVGSVGElement | null} */
  let svg;
  if (currentGraphMode === "custom") {
    svg = /** @type {SVGSVGElement | null} */ (
      /** @type {unknown} */ (document.getElementById("custom-graph"))
    );
  } else {
    const mermaidDiv = document.getElementById("mermaid-graph");
    svg = mermaidDiv ? mermaidDiv.querySelector("svg") : null;
  }
  if (!svg) return;
  if (currentGraphMode === "custom" && !svg.firstChild) return;

  // Exports carry their scope (ADR-0005): view, branch and instant.
  const view = window.graphStreamView || "dev";
  let stamp = view === "branch" ? `branch ${String(window.graphBranchName)}` : view;
  if (window.graphTimelineAt) stamp += ` @ ${window.graphTimelineAt}`;
  const filename = `dependency_graph_${stamp.replace(/[^a-zA-Z0-9.@-]+/g, "_")}.png`;

  // Clone the SVG to avoid modifying the live one
  const svgClone = /** @type {SVGSVGElement} */ (svg.cloneNode(true));
  const stampText = document.createElementNS("http://www.w3.org/2000/svg", "text");
  stampText.setAttribute("x", "8");
  stampText.setAttribute("y", "16");
  stampText.setAttribute("font-size", "12");
  stampText.setAttribute("fill", "#64748b");
  stampText.setAttribute("font-family", "ui-monospace, monospace");
  stampText.textContent = `Sanshain — ${stamp}`;
  svgClone.appendChild(stampText);
  if (!svgClone.getAttribute("xmlns")) {
    svgClone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  }

  let width, height;

  if (currentGraphMode === "custom") {
    // For custom graph, we want to export the whole graph content, not just visible area
    const mainG = svg.querySelector("g");
    if (!mainG) return;

    const bbox = mainG.getBBox();
    width = bbox.width + 80; // Add some margin
    height = bbox.height + 80;

    // Reset transform in clone
    const cloneG = /** @type {SVGGElement} */ (svgClone.querySelector("g"));
    cloneG.setAttribute("transform", `translate(${String(-bbox.x + 40)}, ${String(-bbox.y + 40)})`);

    svgClone.setAttribute("width", String(width));
    svgClone.setAttribute("height", String(height));
    svgClone.setAttribute("viewBox", `0 0 ${String(width)} ${String(height)}`);
  } else {
    // For Mermaid, use its own viewBox/dimensions
    // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition, @typescript-eslint/prefer-optional-chain -- Browsers have given no base value for an SVG without a viewBox, whatever the DOM types say.
    if (svg.viewBox && svg.viewBox.baseVal && svg.viewBox.baseVal.width) {
      width = svg.viewBox.baseVal.width;
      height = svg.viewBox.baseVal.height;
    } else {
      width = svg.clientWidth || 800;
      height = svg.clientHeight || 600;
    }
    svgClone.setAttribute("width", String(width));
    svgClone.setAttribute("height", String(height));
  }

  // Dynamic scale factor for high resolution (extra huge for detailed export)
  // We target ~10000 pixels on the longest side for maximum readability,
  // but cap it to avoid browser canvas limits (usually 16k-32k).
  const targetLongSide = 10000;
  const maxSafeDim = 16384;
  let factor = targetLongSide / Math.max(width, height);

  // Ensure we don't scale down below 3.0x (minimum high-res)
  // and don't scale up above 10.0x (prevent pixelation if tiny)
  factor = Math.max(3.0, Math.min(10.0, factor));

  // Final safety check for absolute dimensions
  if (width * factor > maxSafeDim) factor = maxSafeDim / width;
  if (height * factor > maxSafeDim) factor = Math.min(factor, maxSafeDim / height);

  // Ensure factor is at least 1.0 (never scale down)
  factor = Math.max(1.0, factor);

  // For Mermaid, we need to strip interactive elements that might taint the canvas
  // (like links or external resource references in foreignObject)
  if (currentGraphMode !== "custom") {
    svgClone.querySelectorAll("a").forEach((a) => {
      // Replace <a> with a <g> or just remove href
      a.removeAttribute("href");
      a.removeAttribute("xlink:href");
      a.style.cursor = "default";
    });
  }

  const svgData = new XMLSerializer().serializeToString(svgClone);
  const canvas = document.createElement("canvas");
  canvas.width = width * factor;
  canvas.height = height * factor;
  const ctx = /** @type {CanvasRenderingContext2D} */ (canvas.getContext("2d"));

  // Fill background white
  ctx.fillStyle = "white";
  ctx.fillRect(0, 0, canvas.width, canvas.height);

  const img = new Image();
  // Using a data URL instead of a Blob URL can sometimes help with tainted canvas issues
  // in some browsers, but let's stick to blob if it works, and just add error handling.
  const blob = new Blob([svgData], { type: "image/svg+xml;charset=utf-8" });
  const url = URL.createObjectURL(blob);

  img.onload = () => {
    try {
      ctx.drawImage(img, 0, 0, width * factor, height * factor);
      const pngUrl = canvas.toDataURL("image/png");
      const a = document.createElement("a");
      a.href = pngUrl;
      a.download = filename;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
    } catch (err) {
      console.error("Failed to export PNG:", err);
      alert(
        "Failed to export PNG. This usually happens because of browser security restrictions with Mermaid graphs. Try using the default 'Graph' mode for export.",
      );
    } finally {
      URL.revokeObjectURL(url);
    }
  };
  img.onerror = (err) => {
    console.error("Failed to load SVG for PNG export:", err);
    alert("Failed to load graph for export.");
    URL.revokeObjectURL(url);
  };
  img.src = url;
}
window.exportToPng = exportToPng;

// ── Debounced resize handler ────────────────────────────────────────
/** @type {ReturnType<typeof setTimeout> | null} */
let _graphResizeTimer = null;
window.addEventListener("resize", () => {
  // Before the first resize there is no timer: null clears nothing, as undefined does.
  clearTimeout(/** @type {ReturnType<typeof setTimeout> | undefined} */ (_graphResizeTimer));
  _graphResizeTimer = setTimeout(() => {
    redrawGraph();
  }, 200);
});
