<script>
  import { onMount } from 'svelte';
  import { emitTo } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  
  let input = "";
  let inputRef;

  // --- SAFE REACTIVE PARSING --- 
  // We use `safeInput` to guarantee Svelte never silently crashes on undefined/null
  $: safeInput = input || "";
  $: durMatch = safeInput.match(/(\d+)[mM]/) || safeInput.match(/(\d+)[hH]/);
  $: duration = durMatch ? durMatch[0] : null;
  
  $: catMatch = safeInput.match(/#(\w+)/);
  $: category = catMatch ? catMatch[1] : null;

  $: isTomorrow = /tomorrow/i.test(safeInput);

  $: cleanTitle = safeInput.replace(/(\d+)[mMhH]/g, '').replace(/#\w+/g, '').replace(/tomorrow/i, '').trim();

  // Centralized, error-handled close mechanism
  async function closePanel() {
    input = ""; 
    try {
      await getCurrentWindow().hide();
    } catch (err) {
      console.error("Window hide error:", err);
    }
  }

  onMount(() => {
    const win = getCurrentWindow();
    let unlistenFocus;
    
    // Tauri Focus tracking
    win.onFocusChanged(({ payload: focused }) => {
      if (focused) {
        setTimeout(() => { if (inputRef) inputRef.focus(); }, 50);
      } else {
        // Safe auto-close when clicking on the desktop/other apps
        closePanel();
      }
    }).then(fn => unlistenFocus = fn).catch(console.error);

    return () => {
      if (unlistenFocus) unlistenFocus();
    };
  });

  async function handleKey(e) {
    if (e.key === 'Enter' && safeInput.trim() !== '') {
      e.preventDefault(); // Stop native HTML input submission behavior
      
      const taskText = safeInput.trim();
      input = ""; 
      
      try {
        // 🔥 MAGIC FIX: Emit STRICTLY to the 'main' window label to guarantee delivery
        await emitTo('main', 'quick-add-task', taskText);
      } catch (error) {
        console.error("Failed to route task to main window:", error);
      }
      
      closePanel();
    }
  }

  function handleGlobalKey(e) {
    if (e.key === 'Escape') closePanel();
  }
</script>

<svelte:window on:keydown={handleGlobalKey} />

<main>
  <div class="qa-container">
    <div class="qa-box">
      <span class="bolt">⚡</span>
      
      <div class="input-wrapper">
        <input 
          bind:this={inputRef}
          bind:value={input} 
          on:keydown={handleKey} 
          placeholder="e.g., Read book for 45m #Personal tomorrow" 
          autofocus 
        />
        
        <div class="magic-chips">
           {#if cleanTitle} <span class="m-chip title-chip">📝 {cleanTitle}</span> {/if}
           {#if duration} <span class="m-chip dur-chip">⏱️ {duration}</span> {/if}
           {#if category} <span class="m-chip cat-chip">📁 {category}</span> {/if}
           {#if isTomorrow} <span class="m-chip date-chip">🌅 Tomorrow</span> {/if}
        </div>
      </div>

      <div class="hints">
        <kbd>Enter</kbd> to save
      </div>

      <button type="button" class="close-btn" on:click={closePanel} title="Close Panel">✕</button>
    </div>
  </div>
</main>

<style>
  :global(body) { 
    margin: 0; 
    background: transparent !important; 
    overflow: hidden; 
    font-family: 'Inter', system-ui, sans-serif;
  }
  
  .qa-container { 
    height: 100vh; 
    display: flex; 
    align-items: center; 
    justify-content: center; 
    padding: 10px; 
    box-sizing: border-box;
  }
  
  .qa-box { 
    width: 100%; 
    display: flex; 
    align-items: center; 
    gap: 15px; 
    background: rgba(17, 24, 39, 0.95); 
    backdrop-filter: blur(20px); 
    border: 1px solid rgba(255,255,255,0.1); 
    padding: 15px 25px; 
    border-radius: 16px; 
    box-shadow: 0 20px 40px rgba(0,0,0,0.6);
    position: relative;
  }
  
  .bolt { font-size: 1.5rem; flex-shrink: 0; }
  
  .input-wrapper {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  
  input { 
    width: 100%; 
    background: transparent; 
    border: none; 
    color: white; 
    font-size: 1.2rem; 
    outline: none; 
  }
  
  input::placeholder { color: rgba(255,255,255,0.3); font-weight: 300; }
  
  .magic-chips {
    display: flex; 
    gap: 8px; 
    min-height: 24px;
    align-items: center;
  }
  
  .m-chip {
    font-size: 0.7rem; 
    font-weight: bold; 
    padding: 4px 8px; 
    border-radius: 6px;
    background: rgba(255,255,255,0.1); 
    color: rgba(255,255,255,0.8);
    display: flex; 
    align-items: center; 
    gap: 4px; 
    border: 1px solid rgba(255,255,255,0.05);
  }

  .title-chip { color: #f8fafc; background: rgba(255, 255, 255, 0.05); border-color: rgba(255, 255, 255, 0.1); }
  .dur-chip { color: #60a5fa; background: rgba(96, 165, 250, 0.1); border-color: rgba(96, 165, 250, 0.2); }
  .cat-chip { color: #c084fc; background: rgba(192, 132, 252, 0.1); border-color: rgba(192, 132, 252, 0.2); }
  .date-chip { color: #f59e0b; background: rgba(245, 158, 11, 0.1); border-color: rgba(245, 158, 11, 0.2); }

  .hints { 
    color: rgba(255,255,255,0.4); 
    font-size: 0.7rem; 
    flex-shrink: 0; 
    display: flex; 
    align-items: center;
    padding-right: 15px;
    border-right: 1px solid rgba(255,255,255,0.1);
  }
  
  kbd { 
    background: rgba(255,255,255,0.1); 
    padding: 4px 6px; 
    border-radius: 4px; 
    color: white; 
    font-family: monospace;
    font-weight: bold;
    margin-right: 6px;
  }

  .close-btn {
    background: transparent;
    border: none;
    color: rgba(255,255,255,0.4);
    font-size: 1.2rem;
    cursor: pointer;
    padding: 5px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    transition: all 0.2s ease;
    z-index: 50; /* Ensure it is clickable over any other elements */
  }

  .close-btn:hover {
    color: #ef4444;
    background: rgba(239, 68, 68, 0.1);
  }
</style>