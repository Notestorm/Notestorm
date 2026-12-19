<!--
  The whole screen: open a Storm, type to search, click a result to see its backlinks.
  Svelte 5: `$state` makes a variable "reactive", so the page updates when it changes.
-->
<script lang="ts">
  import * as core from "./core";

  let coreName = $state("…");
  let folder = $state("");
  let info = $state<core.StormInfo | null>(null);
  let query = $state("");
  let result = $state<core.SearchResult | null>(null);
  let selected = $state<string | null>(null);
  let selectedBacklinks = $state<string[]>([]);
  let error = $state("");
  let opening = $state(false);

  let status = $state("");

  // Runs once when the page loads.
  core.coreName().then((name) => (coreName = name));
  core.defaultStormPath().then((path) => (folder = path));

  // Browser only: the person picked a folder to import.
  async function importPicked(event: Event) {
    const files = (event.target as HTMLInputElement).files;
    if (!files || files.length === 0) return;
    error = "";
    opening = true;
    status = `Copying ${files.length.toLocaleString()} files into the browser…`;
    try {
      const done = await core.importFolder(files);
      status = `Imported ${done.files.toLocaleString()} notes in ${done.import_ms.toFixed(0)} ms.`;
      await open();
    } catch (e) {
      error = String(e);
    } finally {
      opening = false;
    }
  }

  async function open() {
    error = "";
    opening = true;
    try {
      info = core.isDesktop ? await core.openStorm(folder) : await core.openStoredStorm();
      result = null;
      selected = null;
      if (query) await runSearch();
    } catch (e) {
      error = String(e);
    } finally {
      opening = false;
    }
  }

  // Runs on every keystroke in the search box.
  async function runSearch() {
    if (!info) return;
    try {
      result = await core.search(query);
    } catch (e) {
      error = String(e);
    }
  }

  async function select(path: string) {
    selected = path;
    selectedBacklinks = await core.backlinks(path);
  }
</script>

<main>
  <header>
    <h1>Notestorm core test</h1>
    <span class="badge">{coreName} core</span>
  </header>

  {#if core.isDesktop}
    <form class="row" onsubmit={(e) => { e.preventDefault(); open(); }}>
      <input class="grow" bind:value={folder} placeholder="Folder of Markdown notes" />
      <button disabled={opening}>{opening ? "Opening…" : "Open Storm"}</button>
    </form>
  {:else}
    <div class="row">
      <label class="button">
        Import a folder…
        <!-- webkitdirectory lets the person pick a whole folder (Chrome and Firefox). -->
        <input type="file" webkitdirectory multiple hidden onchange={importPicked} disabled={opening} />
      </label>
      <button onclick={open} disabled={opening}>{opening ? "Opening…" : "Open stored Storm"}</button>
      <span class="stats">{status}</span>
    </div>
  {/if}

  {#if error}<p class="error">{error}</p>{/if}

  {#if info}
    <p class="stats">
      {info.notes.toLocaleString()} notes · {info.links.toLocaleString()} links
      ({info.broken_links.toLocaleString()} broken) · {info.words.toLocaleString()} words ·
      opened in {info.open_ms.toFixed(0)} ms
      {#if info.index_ms !== undefined}
        (reading {info.read_ms?.toFixed(0)} ms, indexing {info.index_ms.toFixed(0)} ms,
        WebAssembly memory {((info.wasm_memory_bytes ?? 0) / 1e6).toFixed(1)} MB)
      {/if}
    </p>

    <input class="search" bind:value={query} oninput={runSearch} placeholder="Search notes…" />

    {#if result}
      <p class="stats">
        {result.hits.length} results in {result.search_ms.toFixed(2)} ms (time inside the core)
      </p>
    {/if}

    <div class="columns">
      <ul class="results">
        {#each result?.hits ?? [] as hit (hit.path)}
          <li>
            <button class:active={hit.path === selected} onclick={() => select(hit.path)}>
              <strong>{hit.title}</strong>
              <small>{hit.path} · score {hit.score}</small>
            </button>
          </li>
        {/each}
      </ul>

      {#if selected}
        <aside>
          <h2>Backlinks</h2>
          <p class="stats">{selectedBacklinks.length} notes link to {selected}</p>
          <ul>
            {#each selectedBacklinks as path (path)}
              <li><button class="link" onclick={() => select(path)}>{path}</button></li>
            {/each}
          </ul>
        </aside>
      {/if}
    </div>
  {/if}
</main>

<style>
  :global(body) {
    margin: 0;
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    color: #1d1d1f;
    background: #fafafa;
  }
  main { padding: 20px 24px; display: flex; flex-direction: column; gap: 12px; height: 100vh; box-sizing: border-box; }
  header { display: flex; align-items: center; gap: 12px; }
  h1 { font-size: 20px; margin: 0; }
  h2 { font-size: 15px; margin: 0 0 4px; }
  .badge { background: #e8f0fe; color: #1a56db; border-radius: 999px; padding: 2px 10px; font-size: 13px; font-weight: 600; }
  .row { display: flex; gap: 8px; align-items: center; }
  .grow { flex: 1; }
  input { font: inherit; padding: 8px 10px; border: 1px solid #ccc; border-radius: 6px; }
  .search { font-size: 17px; }
  button, .button { font: inherit; padding: 8px 14px; border-radius: 6px; border: 1px solid #ccc; background: white; cursor: pointer; }
  .stats { color: #666; font-size: 13px; margin: 0; }
  .error { color: #b00020; margin: 0; }
  .columns { display: flex; gap: 16px; flex: 1; min-height: 0; }
  ul { list-style: none; margin: 0; padding: 0; overflow-y: auto; }
  .results { flex: 1; }
  .results button { width: 100%; text-align: left; border: none; border-bottom: 1px solid #eee; border-radius: 0; display: flex; flex-direction: column; gap: 2px; background: transparent; }
  .results button:hover, .results button.active { background: #eef3ff; }
  small { color: #777; }
  aside { width: 40%; overflow-y: auto; }
  .link { border: none; padding: 3px 0; color: #1a56db; background: none; text-align: left; }
</style>
