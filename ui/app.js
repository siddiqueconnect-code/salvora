const $ = (s) => document.querySelector(s);
const $$ = (s) => Array.from(document.querySelectorAll(s));
const B = window.backend;
const CATS = window.SALVORA_CATEGORIES;

const fmtBytes = (n) => {
  if (!n && n !== 0) return "–";
  const u = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1024 && i < u.length - 1) { n /= 1024; i++; }
  return `${n.toFixed(n < 10 && i ? 1 : 0)} ${u[i]}`;
};
const fmtSecs = (s) => {
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), x = s % 60;
  return h ? `${h}h ${m}m` : m ? `${m}m ${x}s` : `${x}s`;
};
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
function toast(msg, kind = "") {
  const t = $("#toast");
  t.textContent = msg; t.className = "toast " + kind; t.hidden = false;
  clearTimeout(toast._t); toast._t = setTimeout(() => (t.hidden = true), 4200);
}

// ---------------- navigation ----------------
$$(".nav-item").forEach((b) => b.addEventListener("click", () => {
  $$(".nav-item").forEach((x) => x.classList.toggle("active", x === b));
  $$(".view").forEach((v) => v.classList.toggle("active", v.id === "view-" + b.dataset.view));
  if (b.dataset.view === "fim") { loadBaselines(); alertCount = 0; updateBadge(); }
}));

// ---------------- engine / about ----------------
(async () => {
  const info = await B.invoke("app_info");
  $("#aboutVersion").textContent = "v" + info.version;
  const eng = await B.invoke("engine_status");
  $("#engineInfo").innerHTML = eng.found
    ? `<span class="dot ok"></span>Recovery engine ready`
    : `<span class="dot bad"></span>Recovery engine missing`;
})();

// ---------------- recover wizard ----------------
const state = { step: 1, source: null, cats: new Set(["photos", "videos", "documents"]), extraKeys: new Set(), dest: "", sources: [] };

async function loadDrives() {
  $("#driveGrid").innerHTML = `<div class="muted">Looking for drives…</div>`;
  try { state.sources = await B.invoke("list_sources"); }
  catch (e) { state.sources = []; toast(String(e), "bad"); }
  renderDrives();
}
function driveIcon(s) {
  if (s.kind === "image") return "💿";
  if (s.removable) return "🔌";
  if (s.media === "ssd") return "⚡";
  return "🖴";
}
function renderDrives() {
  const showPhys = $("#showPhysical").checked;
  const list = state.sources.filter((s) => showPhys || s.kind !== "physical");
  if (state.image) list.push(state.image);
  if (!list.length) { $("#driveGrid").innerHTML = `<div class="muted">No drives found. Run Salvora as Administrator and plug the drive in.</div>`; return; }
  $("#driveGrid").innerHTML = list.map((s, i) => {
    const used = s.free_bytes != null && s.total_bytes ? 1 - s.free_bytes / s.total_bytes : null;
    const tags = [s.media !== "unknown" ? s.media.toUpperCase() : null, s.removable ? "USB / removable" : null, s.file_system, s.kind === "physical" ? "Whole disk" : null].filter(Boolean);
    return `<button class="drive ${state.source && state.source.device === s.device ? "selected" : ""}" data-i="${i}">
      <div class="drive-ico">${driveIcon(s)}</div>
      <div class="drive-body"><div class="drive-name">${esc(s.label)}</div>
      <div class="drive-meta">${esc(fmtBytes(s.total_bytes))}${s.free_bytes != null ? " · " + esc(fmtBytes(s.free_bytes)) + " free" : ""}</div>
      ${used != null ? `<div class="meter"><span style="width:${(used * 100).toFixed(0)}%"></span></div>` : ""}
      <div class="tags">${tags.map((t) => `<span>${esc(t)}</span>`).join("")}</div></div></button>`;
  }).join("");
  $$("#driveGrid .drive").forEach((el) => el.addEventListener("click", () => {
    state.source = list[+el.dataset.i]; renderDrives(); updateNav();
  }));
}
$("#refreshDrives").onclick = loadDrives;
$("#showPhysical").onchange = renderDrives;
$("#pickImage").onclick = async () => {
  const f = await B.pickFile("Choose a disk image (.dd, .img, .e01)");
  if (!f) return;
  state.image = { device: f, label: f.split(/[\\/]/).pop(), kind: "image", total_bytes: null, media: "unknown", file_system: "Disk image" };
  state.source = state.image; renderDrives(); updateNav();
};

function renderTypes() {
  $("#typeGrid").innerHTML = CATS.map((c) => `<button class="type ${state.cats.has(c.id) ? "selected" : ""}" data-id="${c.id}">
    <div class="type-ico">${c.icon}</div><div><div class="type-name">${c.name}</div><div class="type-desc">${c.desc}</div></div><div class="tick">✓</div></button>`).join("");
  $$("#typeGrid .type").forEach((el) => el.addEventListener("click", () => {
    const id = el.dataset.id;
    if (id === "everything") { state.cats = state.cats.has("everything") ? new Set() : new Set(["everything"]); }
    else { state.cats.delete("everything"); state.cats.has(id) ? state.cats.delete(id) : state.cats.add(id); }
    renderTypes(); updateNav();
  }));
  const all = [...new Set(CATS.flatMap((c) => c.keys))].sort();
  $("#extList").innerHTML = all.map((k) => `<button class="chip ${state.extraKeys.has(k) ? "on" : ""}" data-k="${k}">${k}</button>`).join("");
  $$("#extList .chip").forEach((el) => el.addEventListener("click", () => {
    const k = el.dataset.k; state.extraKeys.has(k) ? state.extraKeys.delete(k) : state.extraKeys.add(k); renderTypes(); updateNav();
  }));
}
function selectedKeys() {
  if (state.cats.has("everything")) return [];
  const keys = new Set(state.extraKeys);
  CATS.filter((c) => state.cats.has(c.id)).forEach((c) => c.keys.forEach((k) => keys.add(k)));
  return [...keys];
}

$("#pickDest").onclick = async () => {
  const d = await B.pickFolder("Choose where to save recovered files");
  if (!d) return;
  state.dest = d; $("#destPath").value = d; checkDest(); updateNav();
};
function checkDest() {
  const w = $("#destWarn");
  const src = state.source;
  const m = src && /^\\\\\.\\([A-Za-z]):$/.exec(src.device);
  if (m && state.dest && state.dest[0].toUpperCase() === m[1].toUpperCase()) {
    w.textContent = "This folder is on the drive you are scanning. Pick a folder on another drive, or recovered files may overwrite the ones you want back.";
    w.hidden = false; return false;
  }
  w.hidden = true; return true;
}
function renderSummary() {
  const keys = selectedKeys();
  const what = state.cats.has("everything") ? "all file types" : CATS.filter((c) => state.cats.has(c.id)).map((c) => c.name.toLowerCase()).join(", ") || `${keys.length} formats`;
  $("#summary").innerHTML = state.source ? `Salvora will scan <b>${esc(state.source.label)}</b> for <b>${esc(what)}</b>. Nothing is written to that drive.` : "";
}

function goStep(n) {
  state.step = n;
  $$(".step-panel").forEach((p) => p.classList.toggle("active", +p.dataset.step === n));
  $$("#steps li").forEach((li, i) => { li.classList.toggle("active", i + 1 === n); li.classList.toggle("done", i + 1 < n); });
  if (n === 2) renderTypes();
  if (n === 3) { renderSummary(); checkDest(); }
  $(".wizard-nav").hidden = n === 4;
  updateNav();
}
function updateNav() {
  $("#backBtn").disabled = state.step === 1;
  const ok = { 1: !!state.source, 2: state.cats.size > 0 || state.extraKeys.size > 0, 3: !!state.dest && checkDest() }[state.step];
  $("#nextBtn").disabled = !ok;
  $("#nextBtn").textContent = state.step === 3 ? "Start scan" : "Next";
}
$("#backBtn").onclick = () => goStep(Math.max(1, state.step - 1));
$("#nextBtn").onclick = async () => {
  if (state.step < 3) return goStep(state.step + 1);
  const req = {
    device: state.source.device,
    dest: state.dest,
    file_types: selectedKeys(),
    free_space_only: document.querySelector('input[name="space"]:checked').value === "free",
    keep_corrupted: $("#keepCorrupt").checked,
    deep_scan: $("#deepScan").checked,
    partition: null,
    file_system: state.source.file_system || null,
  };
  try {
    resetScanView();
    await B.invoke("start_recovery", { req });
    goStep(4);
  } catch (e) { toast(String(e), "bad"); }
};

// ---------------- scan progress ----------------
const RING = 2 * Math.PI * 52;
$("#ringBar").style.strokeDasharray = RING;
let lastDest = "";
function resetScanView() {
  $("#scanTitle").textContent = "Scanning…"; $("#stopBtn").hidden = false; $("#newScan").hidden = true; $("#openOut").disabled = true;
  $("#scanError").hidden = true; $("#byType").innerHTML = ""; $("#recent").innerHTML = "";
  setRing(null); ["#stFiles", "#stSize", "#stTime"].forEach((s) => ($(s).textContent = "0")); $("#stEta").textContent = "–";
}
function setRing(pct) {
  const ring = $("#ring");
  ring.classList.toggle("indeterminate", pct == null);
  $("#ringBar").style.strokeDashoffset = pct == null ? RING * 0.75 : RING * (1 - pct / 100);
  $("#ringText").textContent = pct == null ? "…" : `${Math.floor(pct)}%`;
}
B.listen("recovery-progress", (p) => {
  lastDest = p.dest || lastDest;
  $("#stFiles").textContent = (p.files_found || 0).toLocaleString();
  $("#stSize").textContent = fmtBytes(p.bytes_recovered || 0);
  $("#stTime").textContent = fmtSecs(p.elapsed_secs || 0);
  $("#stEta").textContent = p.estimated_time ? p.estimated_time.replace(/^0h/, "").replace(/^00m/, "") : "–";
  setRing(p.percent ?? null);
  $("#openOut").disabled = !(p.files_found > 0);
  const by = Object.entries(p.by_type || {}).sort((a, b) => b[1] - a[1]);
  const max = by.length ? by[0][1] : 1;
  $("#byType").innerHTML = by.slice(0, 10).map(([k, v]) => `<div class="bt"><span class="bt-k">.${esc(k)}</span><span class="bt-bar"><i style="width:${(v / max) * 100}%"></i></span><span class="bt-v">${v}</span></div>`).join("") || `<div class="muted">Nothing yet…</div>`;
  if (p.recent && p.recent.length) $("#recent").innerHTML = p.recent.slice(0, 12).map((n) => `<li>${esc(n)}</li>`).join("");
  if (p.finished) {
    $("#stopBtn").hidden = true; $("#newScan").hidden = false;
    $("#scanTitle").textContent = p.stopped ? `Stopped. ${p.files_found} files recovered.` : `Done! ${p.files_found} files recovered.`;
    if (p.error) { $("#scanError").textContent = p.error; $("#scanError").hidden = false; }
    if (!p.stopped && !p.error) setRing(100);
  }
});
$("#stopBtn").onclick = () => B.invoke("stop_recovery");
$("#openOut").onclick = () => lastDest && B.reveal(lastDest);
$("#newScan").onclick = () => goStep(1);

// ---------------- FIM ----------------
let currentReport = null, alertCount = 0, newFolders = [];
function updateBadge() { const b = $("#alertBadge"); b.textContent = alertCount; b.classList.toggle("hidden", alertCount === 0); }

async function loadBaselines() {
  const list = await B.invoke("fim_list");
  $("#baselineList").innerHTML = list.length ? list.map((b) => `<div class="baseline card" data-id="${esc(b.id)}">
      <div class="bl-main"><div class="bl-name">${b.watching ? '<span class="dot ok pulse"></span>' : ""}${esc(b.name)}</div>
      <div class="muted small">${b.paths.map(esc).join(" · ")}</div>
      <div class="muted small">${b.file_count.toLocaleString()} files · baseline ${new Date(b.updated).toLocaleString()}</div></div>
      <div class="row">
        <button class="btn" data-act="scan">Check now</button>
        <button class="btn ghost" data-act="${b.watching ? "unwatch" : "watch"}">${b.watching ? "Stop watching" : "Watch live"}</button>
        <button class="btn ghost danger-text" data-act="delete">Delete</button>
      </div></div>`).join("")
    : `<div class="empty card"><div class="empty-ico">⛨</div><div>No baselines yet. Create one to start monitoring a folder.</div></div>`;
  $$("#baselineList .baseline button").forEach((btn) => btn.addEventListener("click", () => baselineAction(btn.closest(".baseline").dataset.id, btn.dataset.act, btn)));
}
async function baselineAction(id, act, btn) {
  try {
    if (act === "scan") {
      btn.disabled = true; btn.textContent = "Checking…";
      currentReport = await B.invoke("fim_scan", { id });
      renderReport(); btn.disabled = false; btn.textContent = "Check now";
    } else if (act === "watch") { await B.invoke("fim_watch_start", { id }); toast("Watching for changes", "ok"); loadBaselines(); }
    else if (act === "unwatch") { await B.invoke("fim_watch_stop", { id }); loadBaselines(); }
    else if (act === "delete") { await B.invoke("fim_delete", { id }); loadBaselines(); }
  } catch (e) { toast(String(e), "bad"); btn.disabled = false; }
}
function renderReport() {
  const r = currentReport; $("#reportCard").hidden = false;
  $("#reportTitle").textContent = `Scan report · ${new Date(r.scanned_at).toLocaleString()}`;
  $("#reportPills").innerHTML = `<span class="pill">${r.files_checked.toLocaleString()} checked</span>
    <span class="pill mod">${r.modified} modified</span><span class="pill add">${r.added} added</span><span class="pill del">${r.removed} removed</span>`;
  $("#reportRows").innerHTML = r.changes.length ? r.changes.map((c) => `<tr><td><span class="tag ${c.kind}">${c.kind}</span></td><td class="path">${esc(c.path)}</td>
    <td class="mono">${esc((c.old_sha256 || "").slice(0, 12))}</td><td class="mono">${esc((c.new_sha256 || "").slice(0, 12))}</td></tr>`).join("")
    : `<tr><td colspan="4" class="muted">✓ No changes. Every file matches the baseline.</td></tr>`;
}
$("#exportCsv").onclick = async () => {
  if (!currentReport) return;
  const p = await B.saveFile("Save report", "salvora-integrity-report.csv");
  if (!p) return;
  await B.invoke("fim_export_report", { path: p, changes: currentReport.changes.map((c) => ({ ...c, time: currentReport.scanned_at })) });
  toast("Report saved", "ok");
};
$("#acceptChanges").onclick = async () => {
  if (!currentReport) return;
  await B.invoke("fim_accept_changes", { id: currentReport.baseline_id });
  $("#reportCard").hidden = true; currentReport = null; toast("Baseline updated", "ok"); loadBaselines();
};

$("#newBaselineBtn").onclick = () => { $("#newBaselineCard").classList.remove("hidden"); newFolders = []; $("#blFolders").textContent = "No folders yet"; };
$("#blCancel").onclick = () => $("#newBaselineCard").classList.add("hidden");
$("#blAddFolder").onclick = async () => {
  const d = await B.pickFolder("Folder to monitor"); if (!d) return;
  if (!newFolders.includes(d)) newFolders.push(d);
  $("#blFolders").textContent = newFolders.join(" · ");
};
$("#blCreate").onclick = async () => {
  const btn = $("#blCreate");
  try {
    btn.disabled = true; $("#blProgress").textContent = "Hashing files…";
    await B.invoke("fim_create_baseline", { name: $("#blName").value, paths: newFolders,
      exclude: $("#blExclude").value.split(",").map((s) => s.trim()).filter(Boolean) });
    $("#newBaselineCard").classList.add("hidden"); $("#blName").value = ""; toast("Baseline created", "ok"); loadBaselines();
  } catch (e) { toast(String(e), "bad"); }
  btn.disabled = false; $("#blProgress").textContent = "";
};
B.listen("fim-hash-progress", (p) => { $("#blProgress").textContent = `Hashed ${p.done.toLocaleString()} files…`; });
B.listen("fim-alert", (a) => {
  const ul = $("#alerts");
  if (ul.querySelector(".muted")) ul.innerHTML = "";
  const li = document.createElement("li");
  li.innerHTML = `<span class="tag ${esc(a.change.kind)}">${esc(a.change.kind)}</span><span class="path">${esc(a.change.path)}</span><span class="muted small">${esc(a.baseline_name)} · ${new Date(a.time).toLocaleTimeString()}</span>`;
  ul.prepend(li);
  if (!$("#view-fim").classList.contains("active")) { alertCount++; updateBadge(); }
});
$("#clearAlerts").onclick = () => ($("#alerts").innerHTML = `<li class="muted">No alerts.</li>`);

// ---------------- start ----------------
loadDrives();
goStep(1);
