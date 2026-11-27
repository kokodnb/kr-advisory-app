// Interface de l'app KR Advisory. Les appels GitHub sont faits côté Rust (main.rs).
const invoke = window.__TAURI__.core.invoke;
const $ = (id) => document.getElementById(id);

const state = {
  runs: [],
  versions: [],
  watching: new Set(),   // mises en ligne en cours que l'on suit pour la notification
  known: new Set(),      // mises en ligne déjà vues
  awaitingSince: 0,      // horodatage d'une action lancée depuis l'app
  timer: null,
  first: true,
};

// ---------- Utilitaires ----------
const rtf = new Intl.RelativeTimeFormat("fr", { numeric: "auto" });
function ago(iso) {
  const s = (new Date(iso).getTime() - Date.now()) / 1000;
  const steps = [[60, "second"], [3600, "minute"], [86400, "hour"], [604800, "day"], [2629800, "week"], [Infinity, "month"]];
  const div = { second: 1, minute: 60, hour: 3600, day: 86400, week: 604800, month: 2629800 };
  for (const [limit, unit] of steps) {
    if (Math.abs(s) < limit) return rtf.format(Math.round(s / div[unit]), unit);
  }
  return "";
}
function fullDate(iso) {
  return new Date(iso).toLocaleString("fr-CH", { dateStyle: "medium", timeStyle: "short" });
}
function el(tag, props = {}, children = []) {
  const n = document.createElement(tag);
  Object.assign(n, props);
  for (const c of [].concat(children)) n.append(c);
  return n;
}
function setMsg(id, text, kind = "") {
  const m = $(id);
  m.textContent = text || "";
  m.className = "msg" + (kind ? " " + kind : "");
}
const eventLabel = {
  push: "après une modification du thème",
  workflow_dispatch: "lancée à la main",
};

// ---------- Démarrage ----------
async function start() {
  const ok = await invoke("has_token");
  $("setup").hidden = ok;
  $("main").hidden = !ok;
  if (ok) refresh();
}

$("token-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  setMsg("setup-msg", "Vérification du jeton…");
  try {
    await invoke("save_token", { token: $("token").value });
    $("token").value = "";
    setMsg("setup-msg", "");
    start();
  } catch (err) {
    setMsg("setup-msg", String(err), "err");
  }
});

$("forget").addEventListener("click", async () => {
  await invoke("forget_token");
  clearTimeout(state.timer);
  start();
});

document.querySelectorAll("[data-open]").forEach((b) =>
  b.addEventListener("click", () => invoke("open_link", { target: b.dataset.open }).catch(() => {}))
);

$("refresh").addEventListener("click", () => refresh());

// ---------- Mise en ligne ----------
$("deploy").addEventListener("click", async () => {
  $("deploy").disabled = true;
  setMsg("deploy-msg", "Demande envoyée à GitHub…");
  try {
    await invoke("deploy_now");
    state.awaitingSince = Date.now();
    setMsg("deploy-msg", "C'est parti. Le statut se met à jour tout seul.", "ok");
    setTimeout(refresh, 4000);
  } catch (err) {
    setMsg("deploy-msg", String(err), "err");
    $("deploy").disabled = false;
  }
});

// ---------- Rafraîchissement ----------
async function refresh() {
  clearTimeout(state.timer);
  try {
    const [runs, versions] = await Promise.all([invoke("list_runs"), invoke("list_versions")]);
    refreshPreview();
    state.runs = runs;
    state.versions = versions;
    checkNotifications(runs);
    renderStatus();
    renderVersions();
  } catch (err) {
    $("dot").className = "dot err";
    $("status-title").textContent = "Impossible de lire l'état";
    $("status-detail").textContent = String(err);
  }
  const busy = state.runs.some((r) => r.status !== "completed") || Date.now() - state.awaitingSince < 120000;
  state.timer = setTimeout(refresh, busy ? 6000 : 60000);
}

function checkNotifications(runs) {
  for (const r of runs) {
    const isNew = !state.known.has(r.id);
    state.known.add(r.id);
    if (state.first) {
      if (r.status !== "completed") state.watching.add(r.id);
      continue;
    }
    const startedFromApp = isNew && new Date(r.created_at).getTime() >= state.awaitingSince - 60000 && state.awaitingSince;
    if (r.status !== "completed") {
      state.watching.add(r.id);
    } else if (state.watching.has(r.id) || startedFromApp) {
      state.watching.delete(r.id);
      if (r.conclusion === "success") {
        invoke("notify", { title: "KR Advisory", body: "Le thème est en ligne sur kr-advisory.ch." });
      } else {
        invoke("notify", { title: "KR Advisory — échec", body: "La mise en ligne a échoué. Le site n'a pas changé." });
      }
    }
  }
  state.first = false;
}

function renderStatus() {
  const last = state.runs[0];
  const dot = $("dot");
  const deploy = $("deploy");
  if (!last) {
    dot.className = "dot";
    $("status-title").textContent = "Aucune mise en ligne pour l'instant";
    $("status-detail").textContent = "";
    deploy.disabled = false;
    return;
  }
  const how = eventLabel[last.event] || "";
  if (last.status !== "completed") {
    dot.className = "dot run";
    $("status-title").textContent = "Mise en ligne en cours…";
    $("status-detail").textContent = `Démarrée ${ago(last.created_at)} ${how}`.trim();
    deploy.disabled = true;
  } else if (last.conclusion === "success") {
    dot.className = "dot ok";
    $("status-title").textContent = "En ligne";
    $("status-detail").textContent = `Dernière mise en ligne ${ago(last.updated_at)} ${how}`.trim();
    deploy.disabled = false;
    if (Date.now() - state.awaitingSince > 120000) setMsg("deploy-msg", "");
  } else {
    dot.className = "dot err";
    $("status-title").textContent = "La dernière mise en ligne a échoué";
    $("status-detail").textContent = `${fullDate(last.updated_at)} · le site garde la version précédente.`;
    deploy.disabled = false;
  }
}

function onlineSha() {
  const ok = state.runs.find((r) => r.status === "completed" && r.conclusion === "success");
  return ok ? ok.head_sha : null;
}

function renderVersions() {
  const list = $("versions");
  list.replaceChildren();
  const online = onlineSha();
  const running = state.runs.find((r) => r.status !== "completed");
  state.versions.forEach((v, i) => {
    const meta = el("p", { className: "v-meta", textContent: `${fullDate(v.date)} · ${v.short}` });
    const li = el("li", {}, [el("p", { className: "v-title", textContent: v.message || "(sans titre)" }), meta]);
    if (v.sha === online) {
      li.append(el("span", { className: "badge", textContent: "En ligne" }));
    } else if (running && running.head_sha === v.sha) {
      li.append(el("span", { className: "badge", textContent: "En cours de mise en ligne" }));
    } else if (i > 0) {
      li.append(restoreButton(v, li));
    }
    list.append(li);
  });
}

function restoreButton(v, li) {
  const btn = el("button", { className: "btn small", textContent: "Revenir à cette version" });
  btn.addEventListener("click", () => {
    const box = el("div", { className: "confirm" });
    const yes = el("button", { className: "btn small danger", textContent: "Oui, revenir" });
    const no = el("button", { className: "btn small", textContent: "Annuler" });
    box.append("Le site reprendra cette version.", yes, no);
    btn.replaceWith(box);
    no.addEventListener("click", () => box.replaceWith(restoreButton(v, li)));
    yes.addEventListener("click", async () => {
      yes.disabled = no.disabled = true;
      setMsg("deploy-msg", "Retour à la version choisie…");
      try {
        await invoke("restore_version", { sha: v.sha });
        state.awaitingSince = Date.now();
        setMsg("deploy-msg", "Version rétablie. La mise en ligne démarre.", "ok");
        setTimeout(refresh, 4000);
      } catch (err) {
        setMsg("deploy-msg", String(err), "err");
        box.replaceWith(restoreButton(v, li));
      }
    });
  });
  return btn;
}

// ---------- Aperçu local ----------
async function refreshPreview() {
  try {
    const p = await invoke("preview_status");
    const list = $("pending");
    list.replaceChildren(...p.pending.map((c) => el("li", { textContent: `${c.message} · ${fullDate(c.date)}` })));
    let text;
    if (!p.local_found) {
      text = "WordPress local introuvable. Installez l'app Local et créez le site « kr-advisory ».";
    } else if (p.local_sha && p.local_sha === p.preview_sha) {
      text = "L'aperçu est à jour.";
    } else if (p.local_sha) {
      text = "De nouvelles modifications sont prêtes : mettez à jour l'aperçu.";
    } else {
      text = "Aperçu jamais chargé : cliquez sur « Mettre à jour l'aperçu ».";
    }
    if (p.pending.length) {
      text += ` ${p.pending.length} modification${p.pending.length > 1 ? "s" : ""} en attente de publication :`;
    } else {
      text += " Rien en attente : le site est identique à l'aperçu.";
    }
    $("preview-state").textContent = text;
    $("sync").disabled = !p.local_found;
    $("publish").disabled = p.pending.length === 0;
  } catch (err) {
    $("preview-state").textContent = String(err);
  }
}

$("sync").addEventListener("click", async () => {
  $("sync").disabled = true;
  setMsg("preview-msg", "Téléchargement des modifications…");
  try {
    await invoke("sync_preview");
    setMsg("preview-msg", "Aperçu mis à jour. Rechargez la page dans le navigateur.", "ok");
    invoke("open_link", { target: "preview" }).catch(() => {});
  } catch (err) {
    setMsg("preview-msg", String(err), "err");
  }
  refreshPreview();
});

$("publish").addEventListener("click", () => {
  const btn = $("publish");
  const box = el("div", { className: "confirm" });
  const yes = el("button", { className: "btn small danger", textContent: "Oui, publier" });
  const no = el("button", { className: "btn small", textContent: "Annuler" });
  box.append("Ces modifications partent sur kr-advisory.ch.", yes, no);
  btn.parentElement.after(box);
  btn.disabled = true;
  no.addEventListener("click", () => { box.remove(); refreshPreview(); });
  yes.addEventListener("click", async () => {
    yes.disabled = no.disabled = true;
    setMsg("preview-msg", "Publication…");
    try {
      const done = await invoke("publish_preview");
      state.awaitingSince = Date.now();
      setMsg("preview-msg", done ? "Publié. La mise en ligne démarre." : "Rien à publier.", "ok");
      setTimeout(refresh, 4000);
    } catch (err) {
      setMsg("preview-msg", String(err), "err");
    }
    box.remove();
    refreshPreview();
  });
});

window.addEventListener("focus", () => { if (!$("main").hidden) refresh(); });
start();
