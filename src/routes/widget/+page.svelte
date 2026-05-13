<script>
  import { onMount, onDestroy } from 'svelte';
  import { listen, emit } from '@tauri-apps/api/event';
  import { getCurrentWindow, currentMonitor, LogicalSize, LogicalPosition } from '@tauri-apps/api/window';

  let data = {
    status: 'connecting',
    timeLeft: 0,
    graceTimeLeft: 0,
    stopwatchTime: 0,
    title: 'Connecting...',
    queue: [],
    theme: 'ocean'
  };
  
  let isHovered = false;
  let peekIndex = 0;
  let unlistenFn;

  let isExpanded = false; 
  let isWindowExpanded = false; 
  let resizeTimeout;

  $: isGrace = data?.status === 'grace-period';
  $: isStopwatch = data?.status === 'stopwatch';

  // Force expand during grace period or transitions
  $: targetExpanded = isHovered || isGrace || data?.status === 'transition' || data?.status === 'completed';

  $: if (typeof window !== 'undefined') {
    if (targetExpanded && !isExpanded) {
      clearTimeout(resizeTimeout);
      if (!isWindowExpanded) {
        isWindowExpanded = true;
        updateBounds(true, isGrace).then(() => {
          setTimeout(() => {
            if (targetExpanded) isExpanded = true;
            else { isWindowExpanded = false; updateBounds(false, false); }
          }, 40);
        });
      } else {
        isExpanded = true;
        updateBounds(true, isGrace); // Adjust width if transitioning to grace while open
      }
    } else if (!targetExpanded && isExpanded) {
      isExpanded = false; 
      clearTimeout(resizeTimeout);
      resizeTimeout = setTimeout(() => {
        if (!targetExpanded) {
          isWindowExpanded = false;
          updateBounds(false, false);
        }
      }, 450); 
    }
  }

  onMount(async () => {
    unlistenFn = await listen('sync-timer', (event) => { data = event.payload; });
    updateBounds(false, false);
  });

  onDestroy(() => {
    if (unlistenFn) unlistenFn();
    clearTimeout(resizeTimeout);
  });

  function handleWheel(e) {
    if (!data || !data.queue || data.queue.length === 0) return;
    if (e.deltaY > 0) peekIndex = Math.min(peekIndex + 1, data.queue.length - 1);
    else peekIndex = Math.max(peekIndex - 1, 0);
  }

  function formatTime(seconds) {
    if (seconds === null || seconds === undefined) return "--:--";
    const mins = Math.floor(seconds / 60);
    const secs = seconds % 60;
    return `${mins.toString().padStart(2, '0')}:${secs.toString().padStart(2, '0')}`;
  }

  $: displayTitle = data?.title || '';
  $: displayTime = isGrace ? formatTime(data?.graceTimeLeft) : 
                   isStopwatch ? `+${formatTime(data?.stopwatchTime)}` : 
                   formatTime(data?.timeLeft);
                   
  $: displayLabel = isGrace ? "WAITING FOR INPUT" : isStopwatch ? "OVERTIME" : "WORKING ON";

  $: if (peekIndex > 0 && data?.queue?.[peekIndex]) {
    const futureTask = data.queue[peekIndex];
    displayTitle = futureTask.title;
    displayTime = `${futureTask.duration}m`;
    displayLabel = "Up Next";
  }

  $: accentColor = data?.theme === 'amethyst' ? '#C084FC' : data?.theme === 'studio' ? '#E11D48' : '#6495ED';
  $: successColor = data?.theme === 'amethyst' ? '#2DD4BF' : '#10B981';
  $: warningColor = '#f59e0b';
  $: dangerColor = '#ef4444';

  $: borderColor = data?.status === 'transition' ? successColor : 
                   isGrace ? warningColor :
                   isStopwatch ? dangerColor :
                   data?.status === 'completed' ? accentColor :
                   peekIndex > 0 ? accentColor :
                   data?.status === 'connecting' ? 'rgba(255, 255, 255, 0.1)' :
                   data?.timeLeft === 0 ? dangerColor : 'rgba(255, 255, 255, 0.1)';

  $: indicatorColor = data?.status === 'transition' ? successColor :
                      isGrace ? warningColor :
                      isStopwatch ? dangerColor :
                      data?.status === 'completed' ? accentColor :
                      peekIndex > 0 ? accentColor : 
                      data?.status === 'connecting' ? '#9ca3af' : successColor;

  async function updateBounds(expanded, grace) {
    try {
      const win = getCurrentWindow();
      const monitor = await currentMonitor();
      if (!monitor) return;

      const scaleFactor = monitor.scaleFactor;
      const screenW = monitor.size.width / scaleFactor;
      const screenH = monitor.size.height / scaleFactor;
      const screenX = monitor.position.x / scaleFactor;
      const screenY = monitor.position.y / scaleFactor;

      const w = expanded ? (grace ? 380 : 250) : 180;
      const h = expanded ? 80 : 60;
      const x = screenX + screenW - w - 20; 
      const y = screenY + screenH - h - 70;

      await Promise.all([
        win.setSize(new LogicalSize(w, h)),
        win.setPosition(new LogicalPosition(x, y))
      ]);
    } catch (err) { console.error("Bounds update failed:", err); }
  }
</script>

<main class="widget-container theme-{data.theme || 'ocean'}" on:wheel|stopPropagation={handleWheel}>
  <div 
    class="widget-body {isExpanded ? (isGrace ? 'expanded-grace' : 'expanded-normal') : 'collapsed'}"
    style="border-color: {borderColor};"
    on:mouseenter={() => { isHovered = true; }} 
    on:mouseleave={() => { isHovered = false; peekIndex = 0; }}
  >
    <div class="indicator-wrap">
      <div class="dot {data.status === 'active' || isGrace || isStopwatch ? 'pulse' : ''}" style="background-color: {indicatorColor}; color: {indicatorColor};"></div>
    </div>

    <div class="time-text" style="color: {isGrace ? warningColor : isStopwatch ? dangerColor : 'white'}">
      {data.status === 'transition' ? 'DONE!' : data.status === 'completed' ? 'FINISH' : displayTime}
    </div>

    <div class="content-area">
      <div class="collapsed-content {isExpanded ? 'hidden-state' : 'visible-state'}">
        <span>{displayTitle}</span>
      </div>

      <div class="expanded-content {isExpanded ? 'visible-state' : 'hidden-state'}" style="width: {isGrace ? '280px' : '150px'}">
        <div class="info-group">
          <span class="label" style="color: {data.status === 'transition' ? successColor : isGrace ? warningColor : isStopwatch ? dangerColor : 'rgba(255,255,255,0.4)'}">
            {data.status === 'transition' ? 'Completed' : data.status === 'completed' ? 'Session' : displayLabel}
          </span>
          <span class="title">{displayTitle}</span>
        </div>
        
        <div class="action-buttons">
          {#if isGrace}
            <button class="btn btn-success" on:click={() => emit('widget-command', 'done')}>✓ Done</button>
            <button class="btn btn-ghost" on:click={() => emit('widget-command', 'add-15m')}>+15m</button>
            <button class="btn btn-danger" on:click={() => emit('widget-command', 'stopwatch')}>Overtime</button>
          {:else if data.status === 'completed'}
            <button class="btn btn-success" style="padding: 0 10px;" on:click={() => emit('widget-command', 'stop')}>Close</button>
          {:else if data.status === 'active' || isStopwatch}
            {#if peekIndex === 0}
              <button class="btn btn-success" style="padding: 0 10px;" title="Finish Task Early" on:click={() => emit('widget-command', 'done')}>✓</button>
              <button class="btn btn-ghost" on:click={() => emit('widget-command', 'stop')}>Stop</button>
            {/if}
          {/if}
        </div>
      </div>
    </div>
  </div>
</main>

<style>
  .theme-ocean { --w-bg: rgba(27, 34, 48, 0.95); }
  .theme-studio { --w-bg: rgba(15, 20, 30, 0.95); }
  .theme-amethyst { --w-bg: rgba(29, 26, 39, 0.95); }

  :global(body) { margin: 0; padding: 0; background: transparent !important; overflow: hidden; }

  .widget-container { 
    display: flex; justify-content: flex-end; align-items: flex-end; 
    height: 100vh; width: 100vw; box-sizing: border-box; background: transparent; 
    pointer-events: none; padding: 10px; 
  }
  
  .widget-body {
    position: relative; display: flex; align-items: center; overflow: hidden;
    background: var(--w-bg, rgba(17, 24, 39, 0.95)); 
    backdrop-filter: blur(15px); transition: all 0.4s cubic-bezier(0.23, 1, 0.32, 1); margin: 0;
    pointer-events: auto; border: 1px solid;
  }

  .expanded-normal { width: 250px; height: 3.5rem; border-radius: 16px; }
  .expanded-grace { width: 370px; height: 3.5rem; border-radius: 16px; }
  .collapsed { width: 10rem; height: 2.25rem; border-radius: 9999px; }

  .indicator-wrap { display: flex; align-items: center; justify-content: center; padding-left: 0.75rem; flex-shrink: 0; }
  .dot { width: 8px; height: 8px; border-radius: 50%; box-shadow: 0 0 8px currentColor; }
  .pulse { animation: pulse 2s cubic-bezier(0.4, 0, 0.6, 1) infinite; }
  @keyframes pulse { 0%, 100% { opacity: 1; } 50% { opacity: .4; } }

  .time-text { padding-left: 0.75rem; font-family: monospace; font-weight: 700; font-size: 0.875rem; transition: color 0.3s; flex-shrink: 0; user-select: none; }

  .content-area { flex: 1; height: 100%; position: relative; margin-left: 0.75rem; }
  
  .collapsed-content, .expanded-content { 
    position: absolute; left: 0; top: 0; bottom: 0; display: flex; align-items: center; 
    transition: opacity 0.3s ease, transform 0.3s ease, visibility 0.3s; 
  }
  .expanded-content { gap: 0.5rem; padding-right: 0.75rem; white-space: nowrap; }
  
  .hidden-state { opacity: 0; transform: translateY(0.5rem); pointer-events: none; visibility: hidden; }
  .visible-state { opacity: 1; transform: translateY(0); pointer-events: auto; visibility: visible; transition-delay: 0.1s;}

  .collapsed-content span { font-size: 0.75rem; color: rgba(255,255,255,0.7); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 90px; font-weight: 500; }

  .info-group { display: flex; flex-direction: column; justify-content: center; margin-right: auto; min-width: 70px; }
  .label { font-size: 9px; text-transform: uppercase; font-weight: 800; letter-spacing: 0.05em; transition: color 0.3s;}
  .title { font-size: 0.75rem; color: white; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 90px; }

  .action-buttons { display: flex; align-items: center; gap: 6px; }
  .btn {
    height: 1.75rem; border-radius: 6px; font-size: 10px; font-weight: 700;
    cursor: pointer; transition: all 0.2s; white-space: nowrap; font-family: inherit; border: 1px solid transparent;
  }
  .btn-ghost { background: rgba(255,255,255,0.05); border-color: rgba(255,255,255,0.1); color: rgba(255,255,255,0.9); padding: 0 0.6rem; }
  .btn-ghost:hover { background: rgba(255,255,255,0.1); }
  .btn-success { background: rgba(16, 185, 129, 0.15); border-color: rgba(16, 185, 129, 0.3); color: #10B981; padding: 0 0.6rem;}
  .btn-success:hover { background: rgba(16, 185, 129, 0.3); }
  .btn-danger { background: rgba(239, 68, 68, 0.15); border-color: rgba(239, 68, 68, 0.3); color: #ef4444; padding: 0 0.6rem;}
  .btn-danger:hover { background: rgba(239, 68, 68, 0.3); }
</style>