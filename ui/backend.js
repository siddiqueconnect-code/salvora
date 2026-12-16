// Thin wrapper over the Tauri API. When the page is opened in a plain browser
// (design preview), a small mock backend is used instead so the UI still works.
(function () {
  const T = window.__TAURI__;
  if (T) {
    window.backend = {
      real: true,
      invoke: (cmd, args) => T.core.invoke(cmd, args),
      listen: (ev, cb) => T.event.listen(ev, (e) => cb(e.payload)),
      pickFolder: async (title) => await T.dialog.open({ directory: true, multiple: false, title }),
      pickFile: async (title) => await T.dialog.open({ directory: false, multiple: false, title }),
      saveFile: async (title, name) => await T.dialog.save({ title, defaultPath: name, filters: [{ name: "CSV", extensions: ["csv"] }] }),
      reveal: (path) => T.opener.revealItemInDir(path),
    };
    return;
  }

  // ---------------- mock (browser preview only) ----------------
  const listeners = {};
  const emit = (ev, p) => (listeners[ev] || []).forEach((cb) => cb(p));
  const GB = 1024 ** 3;
  let job = null;
  const baselines = [
    { id: "demo-1", name: "Office documents", paths: ["D:\\Office"], created: new Date().toISOString(), updated: new Date().toISOString(), file_count: 1284, watching: false },
  ];
  const mock = {
    app_info: () => ({ name: "Salvora", version: "0.1.0", os: "preview" }),
    engine_status: () => ({ found: true, version: "PhotoRec 7.3 (preview)", json_progress: true }),
    list_sources: () => [
      { device: "\\\\.\\C:", label: "Windows (C:)", kind: "volume", file_system: "NTFS", total_bytes: 476 * GB, free_bytes: 120 * GB, removable: false, media: "ssd" },
      { device: "\\\\.\\D:", label: "Data (D:)", kind: "volume", file_system: "NTFS", total_bytes: 931 * GB, free_bytes: 400 * GB, removable: false, media: "hdd" },
      { device: "\\\\.\\E:", label: "SANDISK (E:)", kind: "volume", file_system: "FAT32", total_bytes: 32 * GB, free_bytes: 30 * GB, removable: true, media: "unknown" },
      { device: "\\\\.\\PhysicalDrive2", label: "Physical Disk 2", kind: "physical", total_bytes: 32 * GB, removable: false, media: "unknown" },
    ],
    start_recovery: ({ req }) => {
      job = { t: 0, files: 0, by: {}, dest: req.dest + "\\Salvora-preview" };
      const exts = ["jpg", "jpg", "png", "mp4", "docx", "pdf", "jpg", "xlsx"];
      job.timer = setInterval(() => {
        job.t++;
        const add = Math.floor(Math.random() * 9);
        const recent = [];
        for (let i = 0; i < add; i++) {
          const e = exts[Math.floor(Math.random() * exts.length)];
          job.by[e] = (job.by[e] || 0) + 1;
          job.files++;
          recent.push(`f${String(1000000 + job.files * 37)}.${e}`);
        }
        const pct = Math.min(100, job.t * 4);
        const done = pct >= 100;
        emit("recovery-progress", { running: !done, finished: done, device: req.device, dest: job.dest, elapsed_secs: job.t,
          percent: pct, estimated_time: done ? null : `0h00m${String(25 - job.t).padStart(2, "0")}s`, files_found: job.files,
          bytes_recovered: job.files * 2.4e6, by_type: { ...job.by }, recent });
        if (done) clearInterval(job.timer);
      }, 1000);
    },
    stop_recovery: () => { if (job) { clearInterval(job.timer); emit("recovery-progress", { running: false, finished: true, stopped: true, files_found: job.files, by_type: job.by, elapsed_secs: job.t, recent: [], dest: job.dest }); } },
    fim_list: () => baselines.slice(),
    fim_create_baseline: ({ name, paths }) => { const b = { id: "demo-" + Date.now(), name, paths, created: new Date().toISOString(), updated: new Date().toISOString(), file_count: 57, watching: false }; baselines.unshift(b); return b; },
    fim_delete: ({ id }) => { const i = baselines.findIndex((b) => b.id === id); if (i >= 0) baselines.splice(i, 1); },
    fim_scan: ({ id }) => ({ baseline_id: id, scanned_at: new Date().toISOString(), files_checked: 1285, added: 1, removed: 1, modified: 2, changes: [
      { kind: "modified", path: "D:\\Office\\Salaries 2026.xlsx", old_sha256: "9f2c1e…", new_sha256: "a71b04…" },
      { kind: "modified", path: "D:\\Office\\Contract.docx", old_sha256: "11de9a…", new_sha256: "c0ffee…" },
      { kind: "added", path: "D:\\Office\\invoice.pdf.exe", new_sha256: "deadbe…" },
      { kind: "removed", path: "D:\\Office\\Backup\\ledger.qbb", old_sha256: "77aa31…" } ] }),
    fim_accept_changes: () => {},
    fim_watch_start: ({ id }) => { const b = baselines.find((x) => x.id === id); if (b) b.watching = true;
      setTimeout(() => emit("fim-alert", { baseline_id: id, baseline_name: b ? b.name : "", time: new Date().toISOString(), change: { kind: "modified", path: "D:\\Office\\Contract.docx" } }), 2500); },
    fim_watch_stop: ({ id }) => { const b = baselines.find((x) => x.id === id); if (b) b.watching = false; },
    fim_export_report: () => {},
  };
  window.backend = {
    real: false,
    invoke: async (cmd, args) => mock[cmd](args || {}),
    listen: async (ev, cb) => { (listeners[ev] = listeners[ev] || []).push(cb); },
    pickFolder: async () => "F:\\Recovered",
    pickFile: async () => "F:\\images\\usb.img",
    saveFile: async () => "F:\\report.csv",
    reveal: async () => {},
  };
})();
