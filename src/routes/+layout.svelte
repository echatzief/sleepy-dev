<script lang="ts">
  import "../app.css";
  import { onMount, type Snippet } from "svelte";
  import DockerBanner from "$lib/components/DockerBanner.svelte";
  import Sidebar from "$lib/components/Sidebar.svelte";
  import Toasts from "$lib/components/Toasts.svelte";
  import { startClock } from "$lib/clock.svelte";
  import { initApp } from "$lib/stores.svelte";
  import { initTheme } from "$lib/theme.svelte";

  let { children }: { children: Snippet } = $props();

  onMount(() => {
    initTheme();
    startClock();
    void initApp();
  });
</script>

<div class="app">
  <Sidebar />
  <div class="main">
    <DockerBanner />
    <main>
      {@render children()}
    </main>
  </div>
</div>
<Toasts />

<style>
  .app {
    display: flex;
    height: 100vh;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  main {
    flex: 1;
    min-height: 0;
    overflow: auto;
    position: relative;
  }
</style>
