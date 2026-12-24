<script>
  import { onMount, onDestroy } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { open } from "@tauri-apps/plugin-dialog";
  import { openPath } from "@tauri-apps/plugin-opener";
  import checkhashLogo from "./assets/checkhash-logo.svg";

  const ALGORITHMS = [
    "md5",
    "sha1",
    "sha224",
    "sha256",
    "sha384",
    "sha512",
    "blake2b",
    "blake2s",
    "crc32",
  ];

  let selectedPaths = $state([]);
  let algorithm = $state("sha256");
  let saveDir = $state("");
  let isDragging = $state(false);
  let isRunning = $state(false);
  let errorMsg = $state("");
  let progress = $state(null);
  let summary = $state(null);
  let statusFilter = $state("ALL");
  let copiedKey = $state("");
  let copyTimer = null;

  function formatBytes(bytes) {
    if (!bytes && bytes !== 0) return "";
    if (bytes === 0) return "0 B";
    const units = ["B", "KB", "MB", "GB", "TB"];
    const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
    const val = bytes / Math.pow(1024, i);
    return `${i === 0 ? val : val.toFixed(2)} ${units[i]}`;
  }

  async function copyHash(hash, key) {
    if (!hash) return;
    try {
      await navigator.clipboard.writeText(hash);
      copiedKey = key;
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => {
        copiedKey = "";
      }, 1500);
    } catch {
      // Clipboard unavailable
    }
  }

  let unlistenProgress = null;
  let unlistenDrop = null;

  onMount(async () => {
    try {
      unlistenProgress = await listen("scan-progress", (event) => {
        progress = event.payload;
      });
      unlistenDrop = await getCurrentWebview().onDragDropEvent((event) => {
        if (event.payload.type === "over") {
          isDragging = true;
        } else if (event.payload.type === "drop") {
          isDragging = false;
          addPaths(event.payload.paths || []);
        } else {
          isDragging = false;
        }
      });
    } catch {
      // Running in plain browser preview without Tauri runtime
    }
  });

  onDestroy(() => {
    if (unlistenProgress) unlistenProgress();
    if (unlistenDrop) unlistenDrop();
  });

  function addPaths(paths) {
    if (!paths || paths.length === 0) return;
    const merged = new Set(selectedPaths);
    for (const p of paths) {
      if (p) merged.add(p);
    }
    selectedPaths = Array.from(merged);
    errorMsg = "";
  }

  function removePath(path) {
    selectedPaths = selectedPaths.filter((p) => p !== path);
  }

  function clearAll() {
    selectedPaths = [];
    summary = null;
    progress = null;
    errorMsg = "";
    statusFilter = "ALL";
  }

  async function pickFolder() {
    const res = await open({ directory: true, multiple: true });
    if (Array.isArray(res)) addPaths(res);
    else if (typeof res === "string") addPaths([res]);
  }

  async function pickFiles() {
    const res = await open({ directory: false, multiple: true });
    if (Array.isArray(res)) addPaths(res);
    else if (typeof res === "string") addPaths([res]);
  }

  async function pickSaveDir() {
    const res = await open({ directory: true, multiple: false });
    if (typeof res === "string") saveDir = res;
  }

  async function startScan() {
    if (selectedPaths.length === 0 || isRunning) return;
    isRunning = true;
    errorMsg = "";
    summary = null;
    statusFilter = "ALL";
    progress = {
      current: 0,
      total: 0,
      overallPercent: 0,
      filePercent: 0,
      currentFile: "INITIALIZING SCAN...",
    };

    try {
      const res = await invoke("start_scan", {
        request: {
          paths: selectedPaths,
          algorithm,
          saveDir: saveDir.trim() ? saveDir.trim() : null,
        },
      });
      summary = res;
    } catch (err) {
      errorMsg = String(err);
    } finally {
      isRunning = false;
      progress = null;
    }
  }

  async function cancelScan() {
    await invoke("cancel_scan");
  }

  async function openOutputFolder() {
    if (summary?.outputDir) {
      await openPath(summary.outputDir);
    }
  }

  let filteredResults = $derived(
    summary
      ? statusFilter === "ALL"
        ? summary.results
        : summary.results.filter((r) => r.status === statusFilter)
      : []
  );

  let statusPillClass = $derived(
    isRunning
      ? "live-pill scanning"
      : summary && summary.mismatches > 0
        ? "live-pill alert"
        : summary
          ? "live-pill ready"
          : "live-pill"
  );

  let statusPillLabel = $derived(
    isRunning
      ? "SCANNING"
      : summary && summary.mismatches > 0
        ? `${summary.mismatches} CORRUPT`
        : summary && summary.matches > 0
          ? "VERIFIED"
          : summary
            ? "HASHED"
            : "STANDBY"
  );
</script>

<div class="shell">
  <!-- ZONE 1: TOP BROADCAST HEADER (44px) -->
  <header class="top-bar">
    <div class="brand-group">
      <img src={checkhashLogo} alt="CheckHash" class="brand-logo" draggable={false} />
      <span class="brand-title">CheckHash</span>
    </div>

    <div class="header-controls">
      <span class="hud-label">Algorithm</span>
      <select class="algo-select mono" bind:value={algorithm} disabled={isRunning} aria-label="Hash Algorithm">
        {#each ALGORITHMS as algo}
          <option value={algo}>
            {algo.toUpperCase()}{algo === "crc32" ? " // FILENAME" : ""}
          </option>
        {/each}
      </select>

      <div class={statusPillClass}>
        <span>
          <i class="live-dot"></i>
          {statusPillLabel}
        </span>
      </div>
    </div>
  </header>

  <!-- ZONE 2: MAIN TELEMETRY CANVAS (flex-1) -->
  <main class="canvas">
    {#if errorMsg}
      <div class="error-strip mono">{errorMsg}</div>
    {/if}

    {#if isRunning && progress}
      <section class="hud-progress">
        <div class="hud-progress-meta mono">
          <span class="hud-progress-file">{progress.currentFile}</span>
          <span>
            {progress.current}/{progress.total} &bull; {progress.overallPercent.toFixed(1)}%
          </span>
        </div>
        <div class="hud-track">
          <div class="hud-fill" style="width: {progress.overallPercent}%"></div>
        </div>
      </section>
    {/if}

    {#if !summary && selectedPaths.length === 0}
      <!-- Full-Height Broadcast Camera-Framed Dropzone -->
      <section class={isDragging ? "drop-stage dragging" : "drop-stage"}>
        <span class="bracket tl"></span>
        <span class="bracket tr"></span>
        <span class="bracket bl"></span>
        <span class="bracket br"></span>

        <div class="drop-title">Drop Target Files or Folders</div>
        <div class="drop-sub">
          Folders are scanned recursively. Existing hash files, reports, and logs are excluded automatically.
        </div>

        <div class="drop-actions">
          <button class="hud-btn accent" onclick={pickFolder} disabled={isRunning}>Select Folder</button>
          <button class="hud-btn" onclick={pickFiles} disabled={isRunning}>Select Files</button>
        </div>
      </section>
    {:else if summary}
      <!-- Telemetry Filter Strip -->
      <section class={summary.mismatches > 0 ? "telemetry-strip corrupt-strip" : "telemetry-strip ok-strip"}>
        <div class="stat-tabs">
          <button class={statusFilter === "ALL" ? "stat-tab active" : "stat-tab"} onclick={() => (statusFilter = "ALL")}>
            All <span class="count mono">{summary.results.length}</span>
          </button>
          <button class={statusFilter === "MATCH" ? "stat-tab tab-match active" : "stat-tab tab-match"} onclick={() => (statusFilter = "MATCH")}>
            Match <span class="count mono">{summary.matches}</span>
          </button>
          <button class={statusFilter === "CORRUPT" ? "stat-tab tab-corrupt active" : "stat-tab tab-corrupt"} onclick={() => (statusFilter = "CORRUPT")}>
            Corrupt <span class="count mono">{summary.mismatches}</span>
          </button>
          {#if summary.algorithm === "crc32"}
            <button class={statusFilter === "RENAMED" ? "stat-tab tab-missing active" : "stat-tab tab-missing"} onclick={() => (statusFilter = "RENAMED")}>
              Renamed <span class="count mono">{summary.renamedFiles}</span>
            </button>
          {:else}
            <button class={statusFilter === "NEW" ? "stat-tab tab-new active" : "stat-tab tab-new"} onclick={() => (statusFilter = "NEW")}>
              New <span class="count mono">{summary.newFiles}</span>
            </button>
            <button class={statusFilter === "MISSING" ? "stat-tab tab-missing active" : "stat-tab tab-missing"} onclick={() => (statusFilter = "MISSING")}>
              Missing <span class="count mono">{summary.missingFiles}</span>
            </button>
          {/if}
        </div>

        <div class="header-controls">
          <span class="hud-label mono">{summary.durationSecs.toFixed(2)}s</span>
          <button class="hud-btn accent" onclick={pickFiles} disabled={isRunning}>+ Add</button>
          <button class="hud-btn" onclick={openOutputFolder}>Open Folder</button>
          <button class="hud-btn" onclick={clearAll} disabled={isRunning}>Clear</button>
        </div>
      </section>

      <!-- Scrollable Results Table -->
      <section class="table-panel">
        {#if isDragging}
          <div class="drop-overlay">
            <div class="drop-title">Drop to Add Targets</div>
          </div>
        {/if}
        <div class="table-scroll">
          <table>
            <thead>
              <tr>
                <th style="width: 100px;">Status</th>
                <th>File Path</th>
                <th>Digest ({summary.algorithm.toUpperCase()})</th>
                <th style="width: 190px;">Telemetry Note</th>
                <th style="width: 76px; text-align: right;">Action</th>
              </tr>
            </thead>
            <tbody>
              {#each filteredResults as row}
                <tr class="row-{row.status}">
                  <td>
                    <span class="status-tag {row.status}"><span>{row.status}</span></span>
                  </td>
                  <td>{row.relativePath}</td>
                  <td class="hash-cell mono selectable">{row.calculatedHash || row.expectedHash || "—"}</td>
                  <td class="note-cell mono">
                    {row.message ? row.message : formatBytes(row.sizeBytes)}
                  </td>
                  <td style="text-align: right;">
                    {#if row.calculatedHash || row.expectedHash}
                      <button
                        class={copiedKey === row.relativePath ? "copy-btn copied" : "copy-btn"}
                        onclick={() => copyHash(row.calculatedHash || row.expectedHash, row.relativePath)}
                      >
                        {copiedKey === row.relativePath ? "COPIED" : "COPY"}
                      </button>
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </section>
    {:else}
      <!-- Queued Targets Table (Before Run) -->
      <section class="telemetry-strip">
        <div class="hud-label">
          Queued Targets <span class="mono" style="color: #fff; margin-left: 6px;">{selectedPaths.length}</span>
        </div>
        <div class="header-controls">
          <button class="hud-btn accent" onclick={pickFolder} disabled={isRunning}>+ Folder</button>
          <button class="hud-btn" onclick={pickFiles} disabled={isRunning}>+ Files</button>
          <button class="hud-btn" onclick={clearAll} disabled={isRunning}>Clear</button>
        </div>
      </section>

      <section class="table-panel">
        {#if isDragging}
          <div class="drop-overlay">
            <div class="drop-title">Drop to Add Targets</div>
          </div>
        {/if}
        <div class="table-scroll">
          <table>
            <thead>
              <tr>
                <th style="width: 60px;">#</th>
                <th>Target Path</th>
                <th style="width: 60px;"></th>
              </tr>
            </thead>
            <tbody>
              {#each selectedPaths as p, idx}
                <tr class="row-NEW">
                  <td class="mono" style="color: var(--steel);">{String(idx + 1).padStart(2, "0")}</td>
                  <td class="mono">{p}</td>
                  <td style="text-align: right;">
                    <button class="remove-btn" onclick={() => removePath(p)} disabled={isRunning} aria-label="Remove">&times;</button>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </section>
    {/if}
  </main>

  <!-- ZONE 3: BOTTOM LOWER-THIRD BAR (48px) -->
  <footer class="lower-third">
    <div class="lower-meta">
      <div class="meta-segment">
        <span class="hud-label">Targets</span>
        <span class="mono" style="font-weight: 700;">{selectedPaths.length}</span>
      </div>

      {#if algorithm !== "crc32"}
        <div class="meta-segment">
          <span class="hud-label">Save Dir</span>
          <span class="save-path mono selectable" title={saveDir || "Source folder (default)"}>
            {saveDir || "Source folder (default)"}
          </span>
          <button class="hud-btn" onclick={pickSaveDir} disabled={isRunning}>Choose</button>
          {#if saveDir}
            <button class="hud-btn" onclick={() => (saveDir = "")} disabled={isRunning}>Reset</button>
          {/if}
        </div>
      {:else}
        <div class="meta-segment">
          <span class="hud-label">Mode</span>
          <span class="mono" style="color: var(--gold); font-size: 11px;">CRC32 FILENAME TAG / VALIDATE</span>
        </div>
      {/if}
    </div>

    <div class="cta-group">
      {#if isRunning}
        <button class="skew-cta cancel" onclick={cancelScan}><span>Cancel Scan</span></button>
      {:else}
        <button class="skew-cta" onclick={startScan} disabled={selectedPaths.length === 0}>
          <span>Run CheckHash</span>
        </button>
      {/if}
    </div>
  </footer>
</div>
