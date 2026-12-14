// Extracted from static/consumers.html: inline
// script moved to an external classic file so the CSP can forbid inline
// execution. Declarations stay global as when inline; the file loads at
// the same document position, so DOM timing is unchanged.

// What the breadcrumb names in its data-click attribute.
/* exported goBackToClients */

/**
 * `ListedConsumerEndpoint` in `src/application/admin_service.rs`: one endpoint a Consumer
 * requires, as `GET /admin/consumers/{name}/endpoints` lists it.
 * @typedef {object} ConsumerRequirement
 * @property {string | null} [api_type]
 * @property {string} service
 * @property {string} version
 * @property {string} stability
 * @property {string} path
 * @property {string} method
 * @property {string | null} [yaml_content] Missing when the pinned version no longer serves it.
 * @property {boolean} [deprecated]
 * @property {boolean} [external]
 * @property {string | null} [summary]
 */

/**
 * The requirements of one Pin: a Producer's line at one version.
 * @typedef {object} ConsumerPinGroup
 * @property {string} service
 * @property {string | null | undefined} api_type
 * @property {string} version
 * @property {string} stability
 * @property {ConsumerRequirement[]} endpoints
 */

/** @type {string[]} */
let allClients = [];
/** @type {SanshainUser | null} */
let consumersUser = null;
// san-1076: retired Consumers are hidden unless "Show retired" is on.
/** @type {Set<string>} */
let consumerRetired = new Set();

async function showClients() {
  showLoader();
  const list = /** @type {HTMLElement} */ (document.getElementById("clients-list"));
  list.innerHTML = '<div class="text-center py-10 text-slate-500">Loading consumers...</div>';

  try {
    await loadUserFavorites();
    const clients = /** @type {string[] | null} */ (await fetchJSON("/admin/consumers"));
    allClients = clients ?? [];
    /** @type {HTMLInputElement} */ (document.getElementById("client-search")).value = "";
    renderClientList(allClients);
    hideLoader();
  } catch (err) {
    hideLoader();
    list.innerHTML = `<div class="text-red-500 text-center py-10">Error: ${escapeHtml(/** @type {Error} */ (err).message)}</div>`;
  }
}

function goBackToClients() {
  history.pushState({}, "", window.location.pathname + retiredListQuery());
  void showClients();
}

/** @param {string[] | null | undefined} clients */
function renderClientList(clients) {
  const list = /** @type {HTMLElement} */ (document.getElementById("clients-list"));
  const showRetired = showRetiredWanted();
  clients = (clients ?? []).filter((name) => showRetired || !consumerRetired.has(name));
  if (clients.length === 0) {
    list.innerHTML = `
          <div class="bg-white p-10 rounded-2xl border-2 border-dashed border-slate-200 text-center">
              <div class="text-slate-500 mb-4">
                  <svg class="w-16 h-16 mx-auto" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                      <path stroke-linecap="round" stroke-linejoin="round" stroke-width="1.5" d="M17 20h5v-2a3 3 0 00-5.356-1.857M17 20H7m10 0v-2c0-.656-.126-1.283-.356-1.857M7 20H2v-2a3 3 0 015.356-1.857M7 20v-2c0-.656.126-1.283.356-1.857m0 0a5.002 5.002 0 019.288 0M15 7a3 3 0 11-6 0 3 3 0 016 0zm6 3a2 2 0 11-4 0 2 2 0 014 0zM7 10a2 2 0 11-4 0 2 2 0 014 0z"></path>
                  </svg>
              </div>
              <h3 class="text-lg font-medium text-slate-900">No consumers found</h3>
              <p class="text-slate-500 mt-1">Consumers will appear here once they request endpoints via GET /require.</p>
          </div>`;
    return;
  }
  list.innerHTML = "";
  for (const name of clients) {
    const isFav = !!userFavorites.clients?.includes(name);
    const card = document.createElement("div");
    card.className =
      "bg-white p-5 rounded-xl border border-slate-200 shadow-xs endpoint-card cursor-pointer";
    if (consumerRetired.has(name)) {
      card.classList.add("opacity-50");
      card.dataset.retired = "1";
    }
    card.onclick = () => {
      const keep = showRetiredWanted() ? "&retired=1" : "";
      history.pushState({ name }, "", `?name=${encodeURIComponent(name)}${keep}`);
      void showClientDependencies(name);
    };
    // Consumer names are client-supplied and unvalidated: set as text,
    // bind handlers as listeners, never splice into markup.
    card.innerHTML = `
          <div class="flex items-center justify-between">
              <div class="flex items-center">
                  <span class="bg-teal-100 text-teal-700 p-2 rounded-lg mr-3">
                      <svg class="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M16 7a4 4 0 11-8 0 4 4 0 018 0zM12 14a7 7 0 00-7 7h14a7 7 0 00-7-7z"></path>
                      </svg>
                  </span>
                  <div class="flex items-center gap-2">
                      <h3 class="font-bold text-lg text-slate-800" data-client-name></h3>
                      <button type="button" data-toggle-favorite class="text-amber-400 hover:text-amber-500 p-1 focus:outline-hidden rounded-sm transition-colors" title="${isFav ? "Remove from favorites" : "Mark as favorite"}">
                          ${
                            isFav
                              ? `
                              <svg class="w-5 h-5" fill="currentColor" viewBox="0 0 20 20"><path d="M9.049 2.927c.3-.921 1.603-.921 1.902 0l1.07 3.292a1 1 0 00.95.69h3.462c.969 0 1.371 1.24.588 1.81l-2.8 2.034a1 1 0 00-.364 1.118l1.07 3.292c.3.921-.755 1.688-1.54 1.118l-2.8-2.034a1 1 0 00-1.175 0l-2.8 2.034c-.784.57-1.838-.197-1.539-1.118l1.07-3.292a1 1 0 00-.364-1.118L2.98 8.72c-.783-.57-.38-1.81.588-1.81h3.461a1 1 0 00.951-.69l1.07-3.292z"/></svg>
                          `
                              : `
                              <svg class="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M11.049 2.927c.3-.921 1.603-.921 1.902 0l1.519 4.674a1 1 0 00.95.69h4.915c.969 0 1.371 1.24.588 1.81l-3.976 2.888a1 1 0 00-.363 1.118l1.518 4.674c.3.922-.755 1.688-1.538 1.118l-3.976-2.888a1 1 0 00-1.176 0l-3.976 2.888c-.783.57-1.838-.197-1.538-1.118l1.518-4.674a1 1 0 00-.363-1.118l-3.976-2.888c-.784-.57-.38-1.81.588-1.81h4.914a1 1 0 00.951-.69l1.519-4.674z"/></svg>
                          `
                          }
                      </button>
                  </div>
              </div>
              <svg class="w-5 h-5 text-slate-500" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7"></path>
              </svg>
          </div>`;
    /** @type {HTMLElement} */ (card.querySelector("[data-client-name]")).textContent = name;
    /** @type {HTMLElement} */ (card.querySelector("[data-toggle-favorite]")).addEventListener(
      "click",
      (event) => {
        void toggleFavorite(event, "client", name, isFav);
      },
    );
    list.appendChild(card);
  }
}

// A Consumer's dependencies, grouped by the Producer they pin. Each group
// header names the Pin (version + stability); each row is one endpoint.
/** @param {string} clientName */
async function showClientDependencies(clientName) {
  showLoader();
  const list = /** @type {HTMLElement} */ (document.getElementById("clients-list"));
  list.innerHTML = '<div class="text-center py-10 text-slate-500">Loading dependencies...</div>';

  try {
    const endpoints = /** @type {ConsumerRequirement[] | null} */ (
      await fetchJSON(`/admin/consumers/${encodeURIComponent(clientName)}/endpoints`)
    );
    list.innerHTML = "";

    const breadcrumb = document.createElement("div");
    breadcrumb.className = "flex items-center text-sm text-slate-500 mb-4";
    breadcrumb.innerHTML = `
          <button data-click="goBackToClients" class="hover:text-teal-600 font-medium">Consumers</button>
          <svg class="w-4 h-4 mx-2" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7"></path></svg>
          <span class="text-slate-800 font-semibold" data-crumb-client></span>`;
    /** @type {HTMLElement} */ (breadcrumb.querySelector("[data-crumb-client]")).textContent =
      clientName;
    list.appendChild(breadcrumb);

    // san-1032: what each version of the require set requires, on top.
    const strip = document.createElement("div");
    strip.className = "bg-white p-4 rounded-xl border border-slate-200 shadow-xs";
    strip.dataset.versionStrip = "consumer";
    list.appendChild(strip);
    void renderConsumerStrip(clientName, strip);

    // san-1076: retired or not, and the button for those who may change it.
    appendRetirementCard(
      list,
      clientName,
      consumerRetired.has(clientName),
      gateAllows(consumersUser, "manage_producers", clientName),
      () => {
        void (async () => {
          consumerRetired = await loadRetiredSystems();
          await showClientDependencies(clientName);
        })();
      },
    );

    // Owner, description, repository and links from the Consumer's
    // catalog-info (#48), under the title. Optional: the page reads without it.
    try {
      const { context, annotations } = /** @type {ParticipantContext} */ (
        await fetchJSON(`/admin/consumers/${encodeURIComponent(clientName)}`)
      );
      // The system annotations (#91) its builds sent ride the same card.
      const block = systemContextHtml(context, false) + annotationsHtml(annotations, false);
      if (block) {
        const card = document.createElement("div");
        card.className = "bg-white p-4 rounded-xl border border-slate-200 shadow-xs";
        card.innerHTML = block;
        appendClearSystemInfo(card, clientName, () => {
          card.remove();
        });
        list.appendChild(card);
      }
    } catch {
      /* the context is optional */
    }

    // The Consumer's webhooks (#47): the events of everything it requires,
    // managed by a Maintainer of the Producer of the same name or an admin.
    const webhooks = document.createElement("div");
    webhooks.className = "bg-white p-4 rounded-xl border border-slate-200 shadow-xs hidden";
    webhooks.innerHTML =
      '<h3 class="font-semibold text-slate-800 mb-1">Webhooks</h3><p class="text-xs text-slate-500 mb-3">Signed POSTs for the events of every Producer this Consumer currently requires — the hook follows the require graph.</p>';
    const webhooksPanel = document.createElement("div");
    webhooks.appendChild(webhooksPanel);
    list.appendChild(webhooks);
    void renderWebhookPanel(
      webhooksPanel,
      `/admin/consumers/${encodeURIComponent(clientName)}/webhooks`,
    ).then((visible) => {
      if (visible) webhooks.classList.remove("hidden");
    });

    if (!endpoints || endpoints.length === 0) {
      const empty = document.createElement("div");
      empty.className = "text-center py-10 text-slate-500 italic";
      empty.textContent = "No dependencies recorded for this Consumer.";
      list.appendChild(empty);
      hideLoader();
      return;
    }

    const filterCard = document.createElement("div");
    filterCard.className = "bg-white p-4 rounded-xl border border-slate-200 shadow-xs";
    list.appendChild(filterCard);
    /** @type {{ ep: ConsumerRequirement, row: HTMLElement, section: HTMLElement }[]} */
    const filterRows = [];
    /** @type {HTMLElement[]} */
    const filterSections = [];

    // Group by (producer, api_type, pinned version) — one Pin per group.
    /** @type {Map<string, ConsumerPinGroup>} */
    const groups = new Map();
    for (const ep of endpoints) {
      const key = `${ep.service} ${String(ep.api_type)} ${ep.version}`;
      if (!groups.has(key))
        groups.set(key, {
          service: ep.service,
          api_type: ep.api_type,
          version: ep.version,
          stability: ep.stability,
          endpoints: [],
        });
      /** @type {ConsumerPinGroup} */ (groups.get(key)).endpoints.push(ep);
    }
    const sortedGroups = [...groups.values()].sort(
      (a, b) =>
        a.service.localeCompare(b.service) ||
        String(a.api_type).localeCompare(String(b.api_type)) ||
        compareSemver(a.version, b.version),
    );

    // san-1031: per Pin the newer versions and the free move. Optional.
    /** @type {Map<string, PinMoves>} */
    const moves = new Map();
    try {
      const all = /** @type {PinMoves[]} */ (
        await fetchJSON(`/admin/consumers/${encodeURIComponent(clientName)}/moves`)
      );
      for (const m of all) moves.set(`${m.producer} ${m.api_type} ${m.version}`, m);
    } catch {
      /* the page reads without it */
    }

    for (const group of sortedGroups) {
      const section = document.createElement("div");
      section.className = "bg-white p-4 rounded-xl border border-slate-200 shadow-xs";

      const header = document.createElement("div");
      header.className = "flex items-center justify-between gap-2 flex-wrap mb-3";
      header.innerHTML = `
              <div class="flex items-center gap-2 flex-wrap">
                  <span class="bg-indigo-100 text-indigo-700 p-1.5 rounded-lg">
                      <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 11H5m14 0a2 2 0 012 2v6a2 2 0 01-2 2H5a2 2 0 01-2-2v-6a2 2 0 012-2m14 0V9a2 2 0 00-2-2M5 11V9a2 2 0 012-2m0 0V5a2 2 0 012-2h6a2 2 0 012 2v2M7 7h10"></path>
                      </svg>
                  </span>
                  <h3 class="font-semibold text-slate-800" data-group-service></h3>
                  <span class="px-1.5 py-0.5 rounded-md text-[9px] font-bold uppercase tracking-wider bg-slate-100 text-slate-500 border border-slate-200">${escapeHtml((group.api_type ?? "") || "REST")}</span>
                  <span class="text-xs text-slate-500">pinned to</span>
                  <span class="font-mono text-sm text-slate-700">${escapeHtml(group.version)}</span>
                  ${stabilityBadge(group.stability)}
              </div>
              <div class="flex items-center gap-3">
                  <button type="button" data-remove-dependencies class="text-xs font-semibold text-rose-600 hover:text-rose-800" title="Remove every dependency of this Consumer on this Producer">Remove</button>
                  <button type="button" data-view-producer class="text-xs font-semibold text-indigo-600 hover:text-indigo-800">View version →</button>
              </div>`;
      /** @type {HTMLElement} */ (header.querySelector("[data-group-service]")).textContent =
        group.service;
      /** @type {HTMLElement} */ (header.querySelector("[data-view-producer]")).addEventListener(
        "click",
        () => {
          window.location.href = `/producers.html?service=${encodeURIComponent(group.service)}&api_type=${encodeURIComponent(/** @type {string} */ (group.api_type))}&version=${encodeURIComponent(group.version)}`;
        },
      );
      // san-1018: a Producer the Consumer no longer requires gets no require
      // that would replace its dependencies; this removes all of them, every
      // version and API type. The server decides who may (manage_consumers).
      /** @type {HTMLElement} */ (
        header.querySelector("[data-remove-dependencies]")
      ).addEventListener("click", () => {
        void removeDependencies(clientName, group.service);
      });
      section.appendChild(header);

      const rows = document.createElement("div");
      rows.className = "space-y-2";
      for (const ep of group.endpoints) {
        const row = document.createElement("div");
        const resolved = !!ep.yaml_content;
        row.className =
          "bg-slate-50 p-3 rounded-lg border border-slate-100 endpoint-card" +
          (resolved ? " cursor-pointer" : "");
        if (resolved) {
          row.onclick = () => {
            window.location.href = `/yaml.html?service=${encodeURIComponent(ep.service)}&api_type=${encodeURIComponent((ep.api_type ?? "") || "openapi")}&version=${encodeURIComponent(ep.version)}&path=${encodeURIComponent(ep.path)}&method=${encodeURIComponent(ep.method)}`;
          };
        }
        row.innerHTML = `
                  <div class="flex items-center justify-between">
                      <div class="flex items-center">
                          <span class="px-2 py-1 rounded-sm text-[10px] font-bold uppercase mr-3 ${getMethodColor(ep.method)}">
                              ${escapeHtml(ep.method)}
                          </span>
                          <span class="font-mono text-sm text-slate-700">${escapeHtml(ep.path)}</span>
                          ${ep.deprecated ? '<span class="text-[10px] text-amber-600 bg-amber-100 px-2 py-0.5 rounded-full font-bold uppercase tracking-tighter ml-2">deprecated</span>' : ""}
                          ${ep.external ? '<span class="text-[10px] text-emerald-600 bg-emerald-100 px-2 py-0.5 rounded-full font-bold uppercase tracking-tighter ml-2">external</span>' : ""}
                      </div>
                      ${ep.summary ? `<div class="endpoint-summary text-xs text-slate-500 mt-1.5 ml-1">${escapeHtml(ep.summary)}</div>` : ""}
                      <div class="flex items-center">
                          ${
                            resolved
                              ? '<span class="text-xs text-green-600 bg-green-50 px-2 py-1 rounded-full mr-2">served</span><svg class="w-5 h-5 text-slate-500" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7"></path></svg>'
                              : '<span class="text-xs text-red-600 bg-red-50 px-2 py-1 rounded-full mr-2" title="The pinned version no longer serves this endpoint — the Consumer\'s next require will fail.">not served</span>'
                          }
                      </div>
                  </div>`;
        rows.appendChild(row);
        filterRows.push({ ep, row, section });
      }
      section.appendChild(rows);
      const pinMoves = moves.get(
        `${group.service} ${((group.api_type ?? "") || "openapi").toLowerCase()} ${group.version}`,
      );
      if (pinMoves) section.insertAdjacentHTML("beforeend", pinMovesHtml(pinMoves));
      list.appendChild(section);
      filterSections.push(section);
    }

    // A group with no matching endpoint hides with its rows.
    const empty = document.createElement("div");
    empty.innerHTML = endpointFilterEmptyHtml();
    list.appendChild(empty);
    const filter = endpointFilterFromUrl();
    const apply = () => {
      /** @type {Set<HTMLElement>} */
      const visible = new Set();
      for (const { ep, row, section } of filterRows) {
        const match = endpointFilterMatches(ep, filter);
        row.classList.toggle("hidden", !match);
        if (match) visible.add(section);
      }
      for (const section of filterSections)
        section.classList.toggle("hidden", !visible.has(section));
      empty.classList.toggle("hidden", visible.size > 0);
    };
    const control = renderEndpointFilter(filterCard, filter, ["deprecated"], apply);
    /** @type {HTMLElement} */ (
      empty.querySelector("[data-endpoint-filter-clear]")
    ).addEventListener("click", () => {
      control.clear();
    });
    apply();
    hideLoader();
  } catch (err) {
    hideLoader();
    list.innerHTML = `<div class="text-red-500 text-center py-10">Error: ${escapeHtml(/** @type {Error} */ (err).message)}</div>`;
  }
}

/**
 * The newer versions of one Pin, seen through this Consumer's endpoints, and
 * the free move when there is one (san-1031).
 * @param {PinMoves} m
 * @returns {string}
 */
function pinMovesHtml(m) {
  if (m.newer.length === 0) return "";
  /** @type {Record<string, string>} */
  const tone = {
    unchanged: "bg-emerald-50 text-emerald-700 border-emerald-200",
    compatible: "bg-emerald-50 text-emerald-700 border-emerald-200",
    replaced: "bg-amber-50 text-amber-700 border-amber-200",
    changed: "bg-indigo-50 text-indigo-700 border-indigo-200",
    removed: "bg-red-50 text-red-700 border-red-200",
  };
  const proposal = m.proposal
    ? `<div class="mt-3 p-3 rounded-lg bg-emerald-50 border border-emerald-200 text-sm text-emerald-800" data-move-proposal="${escapeHtml(m.proposal.version)}">
        Move to <span class="font-mono font-semibold">${escapeHtml(m.proposal.version)}</span>: none of the endpoints you require breaks.${
          (m.proposal.replaced ?? []).length
            ? ` Move ${(m.proposal.replaced ?? [])
                .map((e) =>
                  escapeHtml(
                    `${e.method} ${e.path} to ${e.replaced_by.method} ${e.replaced_by.path}`,
                  ),
                )
                .join(", ")}.`
            : ""
        }${
          m.proposal.deprecated.length
            ? ` <span class="text-amber-700">Deprecated there: ${m.proposal.deprecated
                .map((e) => escapeHtml(`${e.method} ${e.path}`))
                .join(", ")}.</span>`
            : ""
        }
      </div>`
    : "";
  const versions = m.newer
    .map(
      (v) => `<li class="py-1" data-move-version="${escapeHtml(v.version)}">
        <div class="flex flex-wrap items-center gap-2 text-sm">
          <span class="font-mono font-semibold text-slate-700">${escapeHtml(v.version)}</span>${stabilityBadge(v.stability)}
          ${v.free ? '<span class="text-[10px] font-bold uppercase text-emerald-700">free move</span>' : ""}
        </div>
        <ul class="pl-3 mt-0.5 space-y-0.5">${v.endpoints
          .map(
            (e) =>
              `<li class="flex items-center gap-2 text-xs"><span class="px-1.5 py-0.5 rounded border text-[10px] font-bold uppercase ${tone[e.change] ?? ""}">${escapeHtml(e.change)}</span><span class="font-mono">${escapeHtml(e.method)} ${escapeHtml(e.path)}</span>${e.replaced_by ? `<span class="font-mono text-amber-700">→ ${escapeHtml(`${e.replaced_by.method} ${e.replaced_by.path}`)}</span>` : ""}${e.deprecated ? '<span class="text-[10px] text-amber-600 font-bold uppercase">deprecated</span>' : ""}</li>`,
          )
          .join("")}</ul>
      </li>`,
    )
    .join("");
  return `${proposal}<details class="mt-2 text-sm" data-pin-moves>
      <summary class="cursor-pointer text-slate-600">${String(m.newer.length)} newer version${m.newer.length === 1 ? "" : "s"}, compared on your endpoints</summary>
      <ul class="mt-1 divide-y divide-slate-100">${versions}</ul>
    </details>`;
}

/**
 * Remove every dependency of a Consumer on one Producer, after a confirmation,
 * then show the Consumer again.
 * @param {string} clientName
 * @param {string} producer
 */
async function removeDependencies(clientName, producer) {
  const sure = confirm(
    `Remove every dependency of '${clientName}' on '${producer}', in the dev and the main graph? A later require records it again.`,
  );
  if (!sure) return;
  const res = await apiCall(
    `/admin/consumers/${encodeURIComponent(clientName)}/dependencies/${encodeURIComponent(producer)}`,
    { method: "DELETE" },
  );
  if (!res.ok) {
    alert("Could not remove the dependencies: " + (await errorMessage(res)));
    return;
  }
  await showClientDependencies(clientName);
}

/** @type {HTMLInputElement} */ (document.getElementById("client-search")).addEventListener(
  "input",
  function () {
    const q = this.value.toLowerCase();
    if (!q) {
      renderClientList(allClients);
      return;
    }
    renderClientList(allClients.filter((name) => name.toLowerCase().includes(q)));
  },
);

async function handleDeepLink() {
  const params = new URLSearchParams(window.location.search);
  const name = params.get("name");

  if (name) {
    await showClientDependencies(name);
  } else {
    await showClients();
  }
}

const consumerRetiredBox = /** @type {HTMLInputElement} */ (
  document.getElementById("show-retired")
);
consumerRetiredBox.checked = showRetiredWanted();
consumerRetiredBox.addEventListener("change", () => {
  setShowRetired(consumerRetiredBox.checked);
  const q = /** @type {HTMLInputElement} */ (
    document.getElementById("client-search")
  ).value.toLowerCase();
  renderClientList(allClients.filter((name) => name.toLowerCase().includes(q)));
});

// Initial load
void checkDiscoveryAuth(async (user) => {
  consumersUser = user;
  consumerRetired = await loadRetiredSystems();
  await handleDeepLink();
});

// Handle back/forward navigation
window.addEventListener("popstate", () => {
  void handleDeepLink();
});

window.addEventListener("sanshain-update", () => {
  console.log("Live update received, refreshing consumers...");
  void handleDeepLink();
});
