<script>
  import { onMount, onDestroy } from 'svelte';
  import { fly, fade, scale, slide } from 'svelte/transition';
  import Database from '@tauri-apps/plugin-sql';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { emit, listen } from '@tauri-apps/api/event';
  import { Window, currentMonitor, LogicalPosition } from '@tauri-apps/api/window';
  import { isPermissionGranted, requestPermission, sendNotification } from '@tauri-apps/plugin-notification';
  import { register } from '@tauri-apps/plugin-global-shortcut';
  import { enable as enableAutostart, disable as disableAutostart, isEnabled as checkAutostart } from '@tauri-apps/plugin-autostart';

  let currentTheme = 'ocean';
  let appView = 'tasks';
  let taskInput = "";
  let availableCategories = ["Personal", "University", "Fiverr"];
  let selectedCategory = "Personal";
  let newCategoryInput = "";
  let showCalendarModal = false;
  let showSettingsModal = false;
  let isAutostartEnabled = false;
  let pendingTaskName = "";
  let customStartDate = "";
  let customEndDate = "";
  let customRecurrence = "None";
  let addingSubtaskToId = null;
  let editingTaskId = null;
  let tasks = [];
  let db = null;
  let currentFilter = "My Day";
  let targetHours = 5;
  let schedule = Array.from({ length: 24 }, () => ({ tasks: [], totalMins: 0 }));
  let draggedTask = null;
  let activeDragSlot = null;
  let activeCalendarDragDate = null;
  let currentHour = new Date().getHours();
  let currentMinute = new Date().getMinutes();
  let clockInterval;
  let editingDurationId = null;
  let editingDurationValue = 0;
  let calendarBaseDate = new Date();
  let calendarPreselectedDate = null;
  let calViewMode = 'month';
  let showMorningReview = false;
  let overdueReviewTasks = [];
  let selectedTaskForNotes = null;
  let isSessionActive = false;
  let playlist = [];
  let currentTrackIndex = 0;
  let currentTask = null;
  let timerStatus = 'active';
  let timerInterval;
  let timeLeft = 0;
  let actualTimeSpentSeconds = 0;
  let graceTimeLeft = 30;
  let stopwatchTime = 0;
  let sessionStartTime = null;
  let sessionEndTime = null;

  function getLocalDateString(dateObj = new Date()) {
      const y = dateObj.getFullYear();
      const m = String(dateObj.getMonth() + 1).padStart(2, '0');
      const d = String(dateObj.getDate()).padStart(2, '0');
      return `${y}-${m}-${d}`;
  }

  $: todayRealDate = getLocalDateString();
  $: activeIndex = ["My Day", "Upcoming", "All Tasks", "Calendar"].indexOf(currentFilter);

  $: filteredTasks = tasks.filter(task => {
    if (currentFilter === "My Day") {
      const mainIsToday = task.start_date <= todayRealDate && task.end_date >= todayRealDate;
      const subtaskIsToday = task.subtasks && task.subtasks.some(
        sub => sub.start_date <= todayRealDate && sub.end_date >= todayRealDate
      );
      return mainIsToday || subtaskIsToday;
    } else if (currentFilter === "Upcoming") return task.start_date > todayRealDate;
    return true;
  });

  $: allItems = tasks.flatMap(t => [t, ...(t.subtasks || [])]);
  $: completedTasks = allItems.filter(item => item.completed);
  $: sortedCompleted = [...completedTasks].sort((a,b) => new Date(b.completed_at || 0) - new Date(a.completed_at || 0));
  $: totalFocusMinutes = completedTasks.reduce((acc, t) => acc + (t.actual_duration !== null ? t.actual_duration : t.duration || 0), 0);
  $: totalFocusHours = (totalFocusMinutes / 60).toFixed(1);

  $: categoryStats = completedTasks.reduce((acc, t) => {
    let dur = t.actual_duration !== null ? t.actual_duration : t.duration || 0;
    acc[t.category] = (acc[t.category] || 0) + dur;
    return acc;
  }, {});
  $: categoryPercentages = Object.entries(categoryStats).map(([cat, mins]) => ({
    category: cat, mins, pct: Math.round((mins / Math.max(totalFocusMinutes, 1)) * 100)
  })).sort((a,b) => b.mins - a.mins);

  $: sessionBacklogTasks = tasks.flatMap(task => {
    let backlogItems = [];
    if (task.subtasks && task.subtasks.length > 0) {
       backlogItems = task.subtasks.filter(sub => 
         sub.start_date === todayRealDate && sub.end_date === todayRealDate && !sub.completed && sub.session_slot == null
       ).map(sub => ({ ...sub, parentCategory: task.category, parentTitle: task.title }));
    }
    return backlogItems;
  });

  async function syncWidgetState() {
    await emit('sync-timer', {
      status: timerStatus, timeLeft, graceTimeLeft, stopwatchTime,
      title: currentTask?.title || '', queue: playlist.slice(currentTrackIndex), theme: currentTheme
    });
  }

  function formatHHMM(dateObj) { return String(dateObj.getHours()).padStart(2, '0') + ':' + String(dateObj.getMinutes()).padStart(2, '0'); }

  function formatTaskDate(start, end) {
    if (!start || !end) return "";
    const sArgs = start.split('-');
    const eArgs = end.split('-');
    const s = new Date(sArgs[0], sArgs[1]-1, sArgs[2]).toLocaleDateString('en-US', { month: 'short', day: 'numeric' });
    const e = new Date(eArgs[0], eArgs[1]-1, eArgs[2]).toLocaleDateString('en-US', { month: 'short', day: 'numeric' });
    return start === end ? s : `${s} - ${e}`;
  }

  function getRemainingState(startStr, endStr) {
    if (!startStr || !endStr) return null;
    const today = new Date(); today.setHours(0, 0, 0, 0);
    const sArgs = startStr.split('-'); const start = new Date(sArgs[0], sArgs[1]-1, sArgs[2]);
    start.setHours(0,0,0,0);
    const eArgs = endStr.split('-'); const end = new Date(eArgs[0], eArgs[1]-1, eArgs[2]); end.setHours(23,59,59,999);
    if (today < start) {
      const diff = start - today;
      const days = Math.ceil(diff / (1000 * 60 * 60 * 24));
      return { text: `Starts in ${days}d`, type: 'upcoming' };
    } else if (today > end) return { text: 'Overdue', type: 'overdue' };
    else {
      const diff = end - today;
      const days = Math.floor(diff / (1000 * 60 * 60 * 24));
      if (days === 0) return { text: 'Due Today', type: 'urgent' };
      if (days === 1) return { text: '1 day left', type: 'active' };
      return { text: `${days} days left`, type: 'active' };
    }
  }

  function focusNode(node) { node.focus(); node.select(); }

  $: now = new Date(new Date().getFullYear(), new Date().getMonth(), new Date().getDate(), currentHour, currentMinute, 0);
  $: estFinishDate = new Date(now.getTime() + (targetHours * 60 * 60 * 1000));
  $: estFinishString = formatHHMM(estFinishDate);
  $: calendarMonthDays = generateMonth(calendarBaseDate, tasks);
  $: calendarWeekDays = generateWeek(calendarBaseDate, tasks);
  $: activeDayTasks = getTasksForDay(calendarBaseDate, tasks);
  $: calendarDisplayTitle = getCalendarTitle(calendarBaseDate, calViewMode);

  function getCalendarTitle(date, mode) {
    if (mode === 'month' || mode === 'week') return date.toLocaleString('default', { month: 'long', year: 'numeric' });
    return date.toLocaleDateString('en-US', { weekday: 'long', month: 'long', day: 'numeric' });
  }

  function navigateCalendar(direction) {
    let d = new Date(calendarBaseDate);
    if (calViewMode === 'month') d.setMonth(d.getMonth() + direction);
    else if (calViewMode === 'week') d.setDate(d.getDate() + (direction * 7));
    else if (calViewMode === 'day') d.setDate(d.getDate() + direction);
    calendarBaseDate = d;
  }

  function viewDayDetails(dateString) { calendarBaseDate = new Date(dateString); calViewMode = 'day'; }

  function generateMonth(baseDate, allTasks) {
    const year = baseDate.getFullYear(); const month = baseDate.getMonth();
    const firstDay = new Date(year, month, 1).getDay();
    const daysInMonth = new Date(year, month + 1, 0).getDate();
    let days = [];
    for (let i = 0; i < firstDay; i++) days.push({ empty: true });
    for (let i = 1; i <= daysInMonth; i++) {
      const dateString = `${year}-${String(month + 1).padStart(2, '0')}-${String(i).padStart(2, '0')}`;
      days.push({ empty: false, dayNumber: i, dateString, tasks: allTasks.filter(t => t.start_date <= dateString && t.end_date >= dateString && !t.completed) });
    }
    return days;
  }

  function generateWeek(baseDate, allTasks) {
    let days = [];
    let startOfWeek = new Date(baseDate);
    startOfWeek.setDate(baseDate.getDate() - baseDate.getDay()); 
    for(let i=0; i<7; i++) {
      let d = new Date(startOfWeek);
      d.setDate(startOfWeek.getDate() + i);
      const dateString = getLocalDateString(d);
      days.push({ empty: false, dayNumber: d.getDate(), dateString, isToday: dateString === todayRealDate, tasks: allTasks.filter(t => t.start_date <= dateString && t.end_date >= dateString && !t.completed) });
    }
    return days;
  }

  function getTasksForDay(baseDate, allTasks) {
    const dateString = getLocalDateString(baseDate);
    return allTasks.filter(t => t.start_date <= dateString && t.end_date >= dateString && !t.completed);
  }

  onMount(async () => {
    const savedTheme = localStorage.getItem('planner-theme');
    if (savedTheme) currentTheme = savedTheme;
    try { isAutostartEnabled = await checkAutostart(); } catch(e){}
    clockInterval = setInterval(() => {
      const d = new Date(); currentHour = d.getHours(); currentMinute = d.getMinutes();
    }, 1000);
    try {
      db = await Database.load('sqlite:tasks.db');
      await db.execute(`
        CREATE TABLE IF NOT EXISTS tasks (
          id INTEGER PRIMARY KEY, title TEXT NOT NULL, time_label TEXT NOT NULL, 
          start_date TEXT, end_date TEXT, duration INTEGER DEFAULT 0, 
          category TEXT DEFAULT 'Personal', parent_id INTEGER, 
          session_slot INTEGER DEFAULT NULL, expanded BOOLEAN DEFAULT 1, completed BOOLEAN DEFAULT 0
        )
      `);
      try { await db.execute("ALTER TABLE tasks ADD COLUMN recurrence TEXT DEFAULT 'None'"); } catch (e) {}
      try { await db.execute("ALTER TABLE tasks ADD COLUMN completed_at TEXT DEFAULT NULL"); } catch (e) {}
      try { await db.execute("ALTER TABLE tasks ADD COLUMN actual_duration INTEGER DEFAULT NULL"); } catch (e) {}
      try { await db.execute("ALTER TABLE tasks ADD COLUMN expired BOOLEAN DEFAULT 0"); } catch (e) {}
      try { await db.execute("ALTER TABLE tasks ADD COLUMN notes TEXT DEFAULT ''"); } catch (e) {}
      await db.execute(`CREATE TABLE IF NOT EXISTS categories (name TEXT PRIMARY KEY)`);
      const catCheck = await db.select("SELECT COUNT(*) as c FROM categories");
      if (catCheck[0].c === 0) {
         await db.execute("INSERT INTO categories (name) VALUES ('Personal'), ('University'), ('Fiverr')");
      }
      await loadCategories();
      await loadTasks();
      if (!sessionStorage.getItem('morning-review-done')) {
        overdueReviewTasks = tasks.filter(t => t.end_date < todayRealDate && !t.completed && t.parent_id === null);
        if(overdueReviewTasks.length > 0) showMorningReview = true;
        sessionStorage.setItem('morning-review-done', 'true');
      }
    } catch (error) { console.error("DB Error:", error); }
    
    try {
      await register('Alt+S', async () => {
        if(isSessionActive) {
          if(timerStatus === 'active') { timerStatus = 'paused'; clearInterval(timerInterval); }
          else if(timerStatus === 'paused') { timerStatus = 'active'; startTicking(); }
          syncWidgetState();
        }
      });
      await register('Alt+X', async () => {
        const qaWin = await Window.getByLabel('quick-add');
        if(qaWin) { await qaWin.show(); await qaWin.setFocus(); }
      });
    } catch(e) { console.log("Shortcuts already registered or unavailable"); }

    await listen('widget-command', (event) => {
      if (event.payload === 'stop') stopSession();
      else if (event.payload === 'done') markTaskDoneEarlyOrLate();
      else if (event.payload === 'add-15m') add15Minutes();
      else if (event.payload === 'stopwatch') startStopwatch();
    });
    await listen('quick-add-task', async (event) => {
      let parent = tasks.find(t => t.title === "Quick Actions" && t.parent_id === null && t.start_date === todayRealDate);
      let pId = parent ? parent.id : Date.now();
      if (!parent && db) {
        await db.execute(
          'INSERT INTO tasks (id, title, time_label, start_date, end_date, duration, category, parent_id, expanded, completed) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)', 
          [pId, "Quick Actions", "Today", todayRealDate, todayRealDate, 0, selectedCategory, null, 1, 0]
        );
      }
      processSmartInput(event.payload, pId, true);
    });
  });

  onDestroy(() => { clearInterval(clockInterval); });

  $: if (typeof window !== 'undefined') {
    localStorage.setItem('planner-theme', currentTheme);
    syncWidgetState();
  }

  async function toggleAutostart() {
    try {
      if(isAutostartEnabled) { await disableAutostart(); isAutostartEnabled = false; }
      else { await enableAutostart(); isAutostartEnabled = true; }
    } catch(e){ alert("Autostart setting failed."); }
  }

  async function loadCategories() {
    if (!db) return;
    const res = await db.select('SELECT name FROM categories');
    if (res.length > 0) availableCategories = res.map(r => r.name);
    if (!availableCategories.includes(selectedCategory) && availableCategories.length > 0) {
       selectedCategory = availableCategories[0];
    }
  }

  async function addNewCategory() {
    if (!newCategoryInput.trim() || !db) return;
    const cat = newCategoryInput.trim();
    if (!availableCategories.includes(cat)) {
       await db.execute('INSERT INTO categories (name) VALUES ($1)', [cat]);
       await loadCategories();
       selectedCategory = cat;
    }
    newCategoryInput = "";
  }

  async function deleteCategory(cat) {
    if (!db) return;
    if (availableCategories.length <= 1) return alert("You must have at least one category.");
    await db.execute('DELETE FROM categories WHERE name = $1', [cat]);
    await loadCategories();
  }

  async function loadTasks() {
    if (!db) return;
    // --- NEW: BACKLOG MERGING LOGIC ---
    // Find all tasks not in a slot and merge those with the same Title + Category + Parent
    const backlogData = await db.select('SELECT * FROM tasks WHERE session_slot IS NULL AND completed = 0');
    const groups = {};
    
    backlogData.forEach(t => {
      const key = `${t.title}-${t.category}-${t.parent_id}`;
      if (!groups[key]) groups[key] = [];
      groups[key].push(t);
    });

    for (const key in groups) {
      if (groups[key].length > 1) {
        const primary = groups[key][0];
        const totalDuration = groups[key].reduce((sum, task) => sum + task.duration, 0);
        // Update the first one with the combined duration
        await db.execute('UPDATE tasks SET duration = $1 WHERE id = $2', [totalDuration, primary.id]);
        // Delete the duplicates
        const idsToDelete = groups[key].slice(1).map(t => t.id);
        for (const id of idsToDelete) {
          await db.execute('DELETE FROM tasks WHERE id = $1', [id]);
        }
      }
    }
    // --- END MERGING LOGIC ---
    const allTasks = await db.select('SELECT * FROM tasks');
    let mainTasks = allTasks.filter(t => t.parent_id === null);
    let subTasks = allTasks.filter(t => t.parent_id !== null);

    tasks = mainTasks.map(main => {
      main.expanded = main.expanded === 1 || main.expanded === true;
      main.completed = main.completed === 1 || main.completed === true;
      main.expired = main.expired === 1 || main.expired === true;
      main.newSubDuration = 30;
      main.tempActualDuration = main.duration; 
      main.subtasks = subTasks.filter(sub => sub.parent_id === main.id).map(sub => {
        sub.completed = sub.completed === 1 || sub.completed === true;
        sub.expired = sub.expired === 1 || sub.expired === true;
        sub.tempActualDuration = sub.duration; 
        return sub;
      });
      return main;
    });

    let newSchedule = Array.from({ length: 24 }, () => ({ tasks: [], totalMins: 0 }));
    const scheduled = allTasks.filter(t => t.session_slot != null && !t.completed);

    for (let t of scheduled) {
        let slot = t.session_slot;
        if (slot >= 0 && slot < 24) {
            newSchedule[slot].tasks.push({ ...t, displayDur: t.duration });
            newSchedule[slot].totalMins += t.duration;
        }
    }
    schedule = newSchedule;
  }

  async function handlePartialDelete(fragment, slotIndex) {
    if (!db) return;

    // 1. Create a new task in the backlog representing the time from the deleted card
    const newBacklogId = Date.now();
    await db.execute(
      'INSERT INTO tasks (id, title, time_label, start_date, end_date, duration, category, session_slot, parent_id) VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, $8)', 
      [newBacklogId, fragment.title, "Today", todayRealDate, todayRealDate, fragment.displayDur, fragment.category, fragment.parent_id]
    );

    // 2. Adjust the original task still on the timeline
    if (fragment.session_slot === slotIndex) {
      // If we deleted the "Head" of the task, move the start slot forward if there's duration left
      if (fragment.duration > fragment.displayDur) {
        const remainingDur = fragment.duration - fragment.displayDur;
        await db.execute(
          'UPDATE tasks SET duration = $1, session_slot = $2 WHERE id = $3', 
          [remainingDur, slotIndex + 1, fragment.id]
        );
      } else {
        // It was the whole task or the last bit
        await db.execute('DELETE FROM tasks WHERE id = $1', [fragment.id]);
      }
    } else {
      // If we deleted a "Tail" or middle fragment, just shorten the original task's duration
      const remainingDur = fragment.duration - fragment.displayDur;
      await db.execute('UPDATE tasks SET duration = $1 WHERE id = $2', [remainingDur, fragment.id]);
    }

    await loadTasks();
  }

  async function processSmartInput(text, parentId = null, forceDirectSave = false) {
    let durMatch = text.match(/(\d+)[mM]/);
    let hrMatch = text.match(/(\d+)[hH]/);
    let catMatch = text.match(/#(\w+)/);
    let isTomorrow = /tomorrow/i.test(text);
    let duration = 30;
    if(durMatch) duration = parseInt(durMatch[1]);
    if(hrMatch) duration = parseInt(hrMatch[1]) * 60;
    let category = catMatch ? catMatch[1] : selectedCategory;
    if (category && !availableCategories.includes(category)) {
       await db.execute('INSERT INTO categories (name) VALUES ($1)', [category]);
       await loadCategories();
    }
    let cleanTitle = text.replace(/(\d+)[mMhH]/g, '').replace(/#\w+/g, '').replace(/tomorrow/i, '').trim();
    if(durMatch || hrMatch || isTomorrow || forceDirectSave) {
       let sDate = todayRealDate;
       if(isTomorrow) {
         const tmrw = new Date(); tmrw.setDate(tmrw.getDate() + 1);
         sDate = getLocalDateString(tmrw);
       }
       const newId = Date.now();
       await db.execute('INSERT INTO tasks (id, title, time_label, start_date, end_date, duration, category, parent_id, recurrence, expanded, completed) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)', [newId, cleanTitle, isTomorrow ? "Tomorrow" : "Today", sDate, sDate, duration, category, parentId, "None", 1, 0]);
       await loadTasks();
    } else {
       pendingTaskName = cleanTitle; addingSubtaskToId = parentId; editingTaskId = null;
       window.__tempSubDuration = duration; selectedCategory = category;
       showCalendarModal = true;
    }
  }

  function handleCommandPillKey(event) {
    if (event.key === "Enter" && taskInput.trim() !== "") {
      processSmartInput(taskInput);
      taskInput = "";
    }
  }

  async function handleSessionPillKey(event) {
    if (event.key === "Enter" && taskInput.trim() !== "") {
      let parent = tasks.find(t => t.title === "Quick Actions" && t.parent_id === null && t.start_date === todayRealDate);
      let pId = parent ? parent.id : Date.now();
      if (!parent && db) await db.execute('INSERT INTO tasks (id, title, time_label, start_date, end_date, duration, category, parent_id, expanded, completed) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)', [pId, "Quick Actions", "Today", todayRealDate, todayRealDate, 0, selectedCategory, null, 1, 0]);
      processSmartInput(taskInput, pId, true);
      taskInput = "";
    }
  }

  function handleSubtaskKeyPress(event, parentId, inputElement) {
    if (event.key === "Enter" && inputElement.value.trim() !== "") {
      processSmartInput(inputElement.value, parentId);
      inputElement.value = "";
    }
  }

  async function rolloverTasks() {
    for(let t of overdueReviewTasks) { await db.execute('UPDATE tasks SET start_date = $1, end_date = $1, time_label = $2 WHERE id = $3', [todayRealDate, 'Rollover', t.id]); }
    showMorningReview = false; await loadTasks();
  }
  async function deleteOverdueTasks() {
    for(let t of overdueReviewTasks) { await db.execute('DELETE FROM tasks WHERE id = $1 OR parent_id = $1', [t.id]); }
    showMorningReview = false; await loadTasks();
  }

  function openNotesPanel(task) { selectedTaskForNotes = task; }
  async function saveNotes() {
    if(!selectedTaskForNotes || !db) return;
    await db.execute('UPDATE tasks SET notes = $1 WHERE id = $2', [selectedTaskForNotes.notes, selectedTaskForNotes.id]);
    await loadTasks();
    selectedTaskForNotes = null;
  }

  function startEditDuration(id, currentDuration) { editingDurationId = id; editingDurationValue = currentDuration; }
  async function saveDuration(id) {
    if (!db) return;
    await db.execute('UPDATE tasks SET duration = $1 WHERE id = $2', [editingDurationValue, id]);
    editingDurationId = null; await loadTasks();
  }

  function openEditDateModal(task) {
    pendingTaskName = task.title; customStartDate = task.start_date; customEndDate = task.end_date;
    customRecurrence = task.recurrence || 'None';
    editingTaskId = task.id; addingSubtaskToId = null; showCalendarModal = true;
  }

  async function toggleTaskExpansion(taskId) {
    if (!db) return;
    const task = tasks.find(t => t.id === taskId);
    if(task) {
        const newExpandedState = task.expanded ? 0 : 1;
        await db.execute('UPDATE tasks SET expanded = $1 WHERE id = $2', [newExpandedState, taskId]);
        await loadTasks();
    }
  }

  async function toggleComplete(taskId, currentStatus, actualMins = null) {
    if (!db) return;
    const newStatus = currentStatus ? 0 : 1;
    const completedAt = newStatus === 1 ? new Date().toISOString() : null;
    let targetTask = tasks.find(t => t.id === taskId) || tasks.flatMap(t => t.subtasks).find(s => s.id === taskId);
    let actDur = actualMins !== null ? actualMins : (newStatus === 1 ? targetTask.duration : null);
    await db.execute('UPDATE tasks SET completed = $1, completed_at = $2, actual_duration = $3, expired = 0 WHERE id = $4', [newStatus, completedAt, actDur, taskId]);
    if (newStatus === 1 && targetTask && targetTask.recurrence && targetTask.recurrence !== 'None') {
        const nextDate = new Date(targetTask.start_date);
        if (targetTask.recurrence === 'Daily') nextDate.setDate(nextDate.getDate() + 1);
        if (targetTask.recurrence === 'Weekly') nextDate.setDate(nextDate.getDate() + 7);
        if (targetTask.recurrence === 'Monthly') nextDate.setMonth(nextDate.getMonth() + 1);
        const nextDateStr = getLocalDateString(nextDate);
        await db.execute(
          'INSERT INTO tasks (id, title, time_label, start_date, end_date, duration, category, parent_id, recurrence, notes, expanded, completed) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)', 
          [Date.now(), targetTask.title, targetTask.time_label, nextDateStr, nextDateStr, targetTask.duration, targetTask.category, targetTask.parent_id, targetTask.recurrence, targetTask.notes, 1, 0]
        );
    }
    await loadTasks();
  }

  async function resolveExpiredTask(taskId, inputMins) { await toggleComplete(taskId, false, inputMins); }
  async function deleteTask(taskId) { if (!db) return; await db.execute('DELETE FROM tasks WHERE id = $1 OR parent_id = $1', [taskId]); await loadTasks(); }

  async function saveTaskDateAction(timeLabel, inputStartDate = null, inputEndDate = null) {
    if (!db) return;
    let finalStartDate = inputStartDate; let finalEndDate = inputEndDate;
    const todayObj = new Date();
    if (timeLabel === "Today") { 
        finalStartDate = todayRealDate;
        finalEndDate = todayRealDate;
    } else if (timeLabel === "Tomorrow") { 
        const tmrw = new Date();
        tmrw.setDate(tmrw.getDate() + 1);
        finalStartDate = getLocalDateString(tmrw); 
        finalEndDate = finalStartDate;
    } else if (timeLabel === "This Week") { 
        const day = todayObj.getDay() || 7;
        const startObj = new Date(); startObj.setDate(todayObj.getDate() - day + 1);
        const endObj = new Date(startObj); endObj.setDate(startObj.getDate() + 6);
        finalStartDate = getLocalDateString(startObj);
        finalEndDate = getLocalDateString(endObj);
    } else if (timeLabel === "Whole Month") { 
        const startObj = new Date(todayObj.getFullYear(), todayObj.getMonth(), 1);
        const endObj = new Date(todayObj.getFullYear(), todayObj.getMonth() + 1, 0);
        finalStartDate = getLocalDateString(startObj);
        finalEndDate = getLocalDateString(endObj);
    } else if (timeLabel === "Custom") { 
        finalStartDate = inputStartDate;
        finalEndDate = inputEndDate;
        timeLabel = "Custom Date";
    }
    try {
      if (editingTaskId) await db.execute('UPDATE tasks SET time_label = $1, start_date = $2, end_date = $3, recurrence = $4 WHERE id = $5', [timeLabel, finalStartDate, finalEndDate, customRecurrence, editingTaskId]);
      else {
         const newId = Date.now(); const taskDuration = addingSubtaskToId ? (window.__tempSubDuration || 30) : 0;
         await db.execute('INSERT INTO tasks (id, title, time_label, start_date, end_date, duration, category, parent_id, recurrence, expanded, completed) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)', [newId, pendingTaskName, timeLabel, finalStartDate, finalEndDate, taskDuration, selectedCategory, addingSubtaskToId, customRecurrence, 1, 0]);
      }
      await loadTasks(); closeCalendarModal();
    } catch (err) { console.error("Save Error:", err); }
  }

  function closeCalendarModal() { 
    showCalendarModal = false; pendingTaskName = ""; customStartDate = ""; customEndDate = "";
    customRecurrence = "None"; addingSubtaskToId = null; editingTaskId = null; window.__tempSubDuration = null; calendarPreselectedDate = null;
  }

  function handleDragStart(e, task) { 
    draggedTask = task; 
    if (e.dataTransfer) { 
      e.dataTransfer.effectAllowed = 'move'; 
      e.dataTransfer.setData('application/x-task-id', task.id.toString());
    } 
  }

  function handleDragOverStrict(e, index) { 
    e.preventDefault(); e.stopPropagation(); 
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    if (activeDragSlot !== index) activeDragSlot = index;
  }

  async function handleDrop(e, index) {
      e.preventDefault(); e.stopPropagation();
      activeDragSlot = null;
      let taskId = draggedTask ? draggedTask.id : (e.dataTransfer ? parseInt(e.dataTransfer.getData('application/x-task-id'), 10) : null);
      if (!taskId || !db) return;

      // Get the task details
      const taskToMove = allItems.find(t => t.id === taskId);
      const spaceInSlot = 60 - schedule[index].totalMins;

      if (spaceInSlot <= 0) {
          alert("This hour is fully booked.");
          draggedTask = null;
          return;
      }

      // Determine how much of the task fits in this slot
      let durationForThisSlot = Math.min(taskToMove.duration, spaceInSlot);
      let remainder = taskToMove.duration - durationForThisSlot;

      // 1. Update the current task to fit exactly in this slot and assign the slot
      await db.execute(
          'UPDATE tasks SET duration = $1, session_slot = $2 WHERE id = $3', 
          [durationForThisSlot, index, taskId]
      );

      // 2. If there is a remainder, create a NEW independent task for it in the backlog
      if (remainder > 0) {
          const newRemainderId = Date.now();
          await db.execute(
              'INSERT INTO tasks (id, title, time_label, start_date, end_date, duration, category, session_slot, parent_id) VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, $8)', 
              [newRemainderId, taskToMove.title, taskToMove.time_label, taskToMove.start_date, taskToMove.end_date, remainder, taskToMove.category, taskToMove.parent_id]
          );
      }

      draggedTask = null;
      await loadTasks();
  }

  function handleCalendarDragOver(e, dateString) { e.preventDefault(); e.stopPropagation(); if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    if (activeCalendarDragDate !== dateString) activeCalendarDragDate = dateString; }
  async function handleCalendarDrop(e, dateString) { e.preventDefault(); e.stopPropagation(); activeCalendarDragDate = null;
    let taskId = draggedTask ? draggedTask.id : (e.dataTransfer ? parseInt(e.dataTransfer.getData('application/x-task-id'), 10) : null); if (!taskId || !db) return;
    await db.execute('UPDATE tasks SET start_date = $1, end_date = $1, time_label = $2 WHERE id = $3', [dateString, 'Rescheduled', taskId]);
    draggedTask = null; await loadTasks(); }
  async function removeScheduledTask(taskId) { if (!db) return;
    await db.execute('UPDATE tasks SET session_slot = NULL WHERE id = $1', [taskId]); await loadTasks();
  }

  async function startSession() {
    let queue = [];
    for (let i = 0; i < 24; i++) { 
        if (schedule[i] && schedule[i].tasks.length > 0) {
            schedule[i].tasks.forEach(fragment => {
                if (!queue.find(q => q.id === fragment.id)) queue.push(fragment);
            });
        }
    }
    if (queue.length === 0) return alert("Timeline is empty! Drag tasks into slots first.");
    sessionStartTime = new Date(); sessionEndTime = null;
    playlist = queue.map(t => ({ ...t, expired: false, completed: false, actual_duration: null }));
    currentTrackIndex = 0; setupCurrentTask(); isSessionActive = true;
    const widgetWin = await Window.getByLabel('widget');
    if (widgetWin) await widgetWin.show();
  }
  
  function setupCurrentTask() {
    if (currentTrackIndex >= playlist.length) { 
      timerStatus = 'completed';
      timeLeft = 0; clearInterval(timerInterval);
      sessionEndTime = new Date(); syncWidgetState(); return;
    }
    currentTask = playlist[currentTrackIndex];
    timeLeft = currentTask.duration * 60;
    actualTimeSpentSeconds = 0; timerStatus = 'active'; startTicking();
  }

  function startTicking() {
    syncWidgetState(); clearInterval(timerInterval);
    timerInterval = setInterval(() => { 
      if (timerStatus === 'active') {
        actualTimeSpentSeconds++;
        if (timeLeft > 0) timeLeft--; 
        else {
          timerStatus = 'grace-period'; graceTimeLeft = 30; playAudioBeep();
          sendNotification({ title: 'Time is up!', body: 'Did you finish? Check your widget.' });
        }
      } else if (timerStatus === 'grace-period') {
        actualTimeSpentSeconds++;
        if (graceTimeLeft > 0) graceTimeLeft--; else handleTaskAutoSkip();
      } else if (timerStatus === 'stopwatch') { actualTimeSpentSeconds++; stopwatchTime++; }
      syncWidgetState(); 
    }, 1000);
  }

  async function markTaskDoneEarlyOrLate() {
    clearInterval(timerInterval); let actualMins = Math.round(actualTimeSpentSeconds / 60);
    await toggleComplete(currentTask.id, false, actualMins);
    playlist[currentTrackIndex].completed = true; playlist[currentTrackIndex].actual_duration = actualMins; playlist[currentTrackIndex].expired = false;
    playAudioBeep();
    if (currentTrackIndex < playlist.length - 1) { timerStatus = 'transition';
      setTimeout(() => { currentTrackIndex++; setupCurrentTask(); }, 3000);
    } else { timerStatus = 'completed'; sessionEndTime = new Date(); }
    syncWidgetState();
  }

  function add15Minutes() { timeLeft += 15 * 60; timerStatus = 'active'; syncWidgetState(); }
  function startStopwatch() { stopwatchTime = 0; timerStatus = 'stopwatch'; syncWidgetState(); }

  async function handleTaskAutoSkip() {
    clearInterval(timerInterval);
    await db.execute('UPDATE tasks SET expired = 1 WHERE id = $1', [currentTask.id]); await loadTasks();
    playlist[currentTrackIndex].completed = false; playlist[currentTrackIndex].expired = true;
    if (currentTrackIndex < playlist.length - 1) { timerStatus = 'transition'; setTimeout(() => { currentTrackIndex++; setupCurrentTask(); }, 3000);
    } else { timerStatus = 'completed'; sessionEndTime = new Date(); }
    syncWidgetState();
  }

  function playAudioBeep() {
    try {
      const ctx = new (window.AudioContext || window.webkitAudioContext)();
      const osc = ctx.createOscillator(); const gain = ctx.createGain();
      osc.connect(gain); gain.connect(ctx.destination); osc.frequency.value = 800; osc.type = 'sine';
      gain.gain.setValueAtTime(0.1, ctx.currentTime);
      gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 0.4);
      osc.start(); osc.stop(ctx.currentTime + 0.5);
    } catch(e) {}
  }

  async function stopSession() { isSessionActive = false;
    clearInterval(timerInterval); const widgetWin = await Window.getByLabel('widget'); if (widgetWin) await widgetWin.hide();
  }
  function formatTimerDisplay(seconds) { const m = Math.floor(seconds / 60); const s = seconds % 60;
    return `${m.toString().padStart(2, '0')}:${s.toString().padStart(2, '0')}`; }
</script>

<main class="app-wrapper theme-{currentTheme}">
  <div data-tauri-drag-region class="custom-titlebar">
    <div class="titlebar-left" data-tauri-drag-region>
       <div class="tb-logo"></div>
       <span class="tb-title" data-tauri-drag-region>Focus Planner OS</span>
    </div>
    <div class="titlebar-right">
       <div class="tb-theme-switcher">
          <button class="settings-btn" on:click={() => showSettingsModal = true}>⚙️</button>
          <select bind:value={currentTheme}>
            <option value="ocean">Ocean</option>
            <option value="studio">Studio</option>
            <option value="amethyst">Amethyst</option>
          </select>
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 2.69l5.66 5.66a8 8 0 1 1-11.31 0z"/></svg>
       </div>
       <div class="tb-btn" on:click={() => getCurrentWindow().minimize()}>—</div>
       <div class="tb-btn" on:click={() => getCurrentWindow().toggleMaximize()}>◻</div>
       <div class="tb-btn close" on:click={() => getCurrentWindow().hide()}>✕</div>
    </div>
  </div>

  <div class="main-content-wrapper">
    {#if isSessionActive}
      <div class="focus-mode-overlay" in:fade out:fade>
        <div class="focus-pulse-bg {timerStatus === 'transition' ? 'pulse-success' : timerStatus === 'grace-period' ? 'pulse-warning' : timerStatus === 'stopwatch' ? 'pulse-danger' : 'pulse-primary'}"></div>
        {#if timerStatus === 'completed'}
          <div class="session-summary-box z-10" in:scale={{start: 0.9, duration: 400}}>
            <h2 style="font-size: 2rem; font-weight: 800; margin: 0 0 5px 0;">Session Complete!</h2>
            <p style="color: var(--text-muted); font-size: 0.9rem; margin: 0 0 30px 0;">{sessionStartTime?.toLocaleTimeString([], {hour: '2-digit', minute:'2-digit'})} — {sessionEndTime?.toLocaleTimeString([], {hour: '2-digit', minute:'2-digit'})}</p>
            <div class="summary-task-list scrollbar-hide">
              {#each playlist as item, i}
                 <div class="summary-task-item">
                   <div class="sti-left">
                      <span class="sti-index">{i+1}</span>
                      <span class="sti-title">{item.title}</span>
                   </div>
                   <div class="sti-right">
                     {#if item.expired} <span class="sti-badge sti-danger">Auto-Skipped</span>
                     {:else}
                        <span class="sti-badge sti-success">Done: {item.actual_duration}m</span>
                        {#if item.actual_duration > item.duration} <span class="sti-diff" style="color: #ef4444;">+{item.actual_duration - item.duration}m</span>
                        {:else if item.actual_duration < item.duration} <span class="sti-diff" style="color: #10B981;">-{item.duration - item.actual_duration}m</span>
                        {:else} <span class="sti-diff" style="color: var(--text-muted);">On Time</span>{/if}
                     {/if}
                   </div>
                 </div>
              {/each}
            </div>
            <button on:click={stopSession} class="btn-primary-large" style="width: 100%; margin-top: 20px;">Return to Dashboard</button>
          </div>
        {:else}
          <div class="focus-content z-10 text-center space-y-6">
            <div class="focus-header">TASK {currentTrackIndex + 1} OF {playlist.length}</div>
            <h1 class="focus-title">{timerStatus === 'transition' ? `Up Next: ${playlist[currentTrackIndex+1]?.title}` : currentTask?.title}</h1>
            {#if timerStatus === 'transition'} <div class="focus-transition-icon">✓</div>
            {:else if timerStatus === 'grace-period'}
              <div class="timer-text" style="color: #f59e0b;">{formatTimerDisplay(graceTimeLeft)}</div>
              <p style="font-size: 1.2rem; margin-bottom: 20px; font-weight: bold;">Time is up! Did you finish?</p>
              <div style="display: flex; gap: 15px; justify-content: center;">
                 <button class="btn-primary-large success-btn" on:click={markTaskDoneEarlyOrLate}>✓ Yes, Done</button>
                 <button class="btn-primary-large ghost-btn" on:click={add15Minutes}>+ 15 Mins</button>
                 <button class="btn-primary-large danger-btn" on:click={startStopwatch}>Count Up</button>
              </div>
            {:else if timerStatus === 'stopwatch'}
              <div class="timer-text" style="color: #ef4444;">+{formatTimerDisplay(stopwatchTime)}</div>
              <p style="font-size: 1.2rem; margin-bottom: 20px; font-weight: bold; color: #ef4444;">Overtime Tracker Active</p>
              <button class="btn-primary-large success-btn" on:click={markTaskDoneEarlyOrLate}>✓ Finished</button>
            {:else}
              <div class="timer-text">{formatTimerDisplay(timeLeft)}</div>
              <div class="flex justify-center gap-4 mt-8">
                <button on:click={markTaskDoneEarlyOrLate} class="stop-session-btn" style="border-color: var(--accent-success); color: var(--accent-success);">✓ Done Early</button>
                <button on:click={stopSession} class="stop-session-btn">Stop Session</button>
              </div>
            {/if}
          </div>
        {/if}
      </div>
    
    {:else if appView === 'stats'}
      <div class="view-layer" in:fly={{ x: -50, duration: 400 }} out:fly={{ x: -50, duration: 400 }}>
        <nav class="pane-slim-nav">
          <div class="nav-top">
            <div class="brand-orb"></div>
            <ul class="icon-nav relative">
              <li on:click={() => {appView = 'tasks'; currentFilter = "My Day"}} title="Back to Tasks"><svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M19 12H5M12 19l-7-7 7-7"/></svg></li>
            </ul>
          </div>
        </nav>
        <div class="wide-task-view scrollbar-hide">
           <div class="wide-header-box">
             <h2>Analytics & History</h2>
             <p>Track your productivity and execution accuracy.</p>
           </div>
           <div class="heatmap-section" style="background: var(--bg-surface); padding: 30px; border-radius: 16px; border: 1px solid var(--border-color); margin-bottom: 20px;">
              <h3 style="margin:0 0 20px 0; color: var(--text-main); font-size: 1.1rem;">Time Audit by Category</h3>
              <div style="display: flex; flex-direction: column; gap: 15px;">
                 {#each categoryPercentages as cat}
                   <div class="cat-progress-wrapper">
                      <div style="display: flex; justify-content: space-between; font-size: 0.8rem; font-weight: 600; margin-bottom: 5px;">
                         <span>{cat.category} <span style="color: var(--text-muted); font-weight: normal; margin-left: 5px;">{cat.pct}%</span></span>
                         <span style="font-family: monospace; color: var(--accent-primary);">{Math.floor(cat.mins/60)}h {cat.mins%60}m</span>
                      </div>
                      <div class="cat-bar-bg"><div class="cat-bar-fill" style="width: {cat.pct}%; background: var(--accent-primary);"></div></div>
                   </div>
                 {/each}
                 {#if categoryPercentages.length === 0}
                   <p style="color: var(--text-muted); font-size: 0.85rem; font-style: italic;">No tasks completed yet.</p>
                 {/if}
              </div>
           </div>

           <div class="stats-grid" style="display: grid; grid-template-columns: 1fr 1fr; gap: 20px; margin-bottom: 40px;">
              <div class="stat-card" style="background: var(--bg-surface); padding: 30px; border-radius: 16px; border: 1px solid var(--border-color);">
                 <h3 style="margin:0 0 10px 0; color: var(--text-muted); font-size: 0.9rem; text-transform: uppercase;">Real Focus Time</h3>
                 <p style="margin:0; font-size: 3rem; font-weight: 800; color: var(--accent-primary);">{totalFocusHours} <span style="font-size: 1rem; color: var(--text-main)">Hours</span></p>
              </div>
              <div class="stat-card" style="background: var(--bg-surface); padding: 30px; border-radius: 16px; border: 1px solid var(--border-color);">
                 <h3 style="margin:0 0 10px 0; color: var(--text-muted); font-size: 0.9rem; text-transform: uppercase;">Tasks Completed</h3>
                 <p style="margin:0; font-size: 3rem; font-weight: 800; color: var(--accent-success);">{completedTasks.length}</p>
              </div>
           </div>
           
           <h3 style="font-size: 1.2rem; margin-bottom: 5px;">Detailed Task History</h3>
           <div class="history-container">
             <div class="history-header"><span>Task Name</span><span>Date Finished</span><span>Estimated</span><span>Actual Time</span><span>Performance</span></div>
             {#each sortedCompleted as task}
                {@const actDur = task.actual_duration !== null ? task.actual_duration : task.duration}
                {@const diff = actDur - task.duration}
                <div class="history-row">
                   <span class="hr-title">{task.title}</span>
                   <span style="color: var(--text-muted);">{task.completed_at ? new Date(task.completed_at).toLocaleDateString(undefined, {month: 'short', day: 'numeric', year: 'numeric'}) : 'Unknown Date'}</span>
                   <span style="font-family: monospace;">{task.duration}m</span>
                   <span style="font-family: monospace; font-weight: bold; color: var(--text-main);">{actDur}m</span>
                   <span>
                     {#if diff > 0} <span style="color: #ef4444; font-weight: 600; font-size: 0.8rem;">+{diff}m Overdue</span>
                     {:else if diff < 0} <span style="color: #10B981; font-weight: 600; font-size: 0.8rem;">{Math.abs(diff)}m Early</span>
                     {:else} <span style="color: var(--text-muted); font-size: 0.8rem;">On Time</span>{/if}
                   </span>
                </div>
             {/each}
             {#if sortedCompleted.length === 0} <div style="padding: 30px; text-align: center; color: var(--text-muted); font-style: italic;">No completed tasks yet. Run a session!</div> {/if}
           </div>
        </div>
      </div>

    {:else if appView === 'tasks'}
      <div class="view-layer" in:fly={{ x: -50, duration: 400 }} out:fly={{ x: -50, duration: 400 }}>
        <nav class="pane-slim-nav">
          <div class="nav-top">
            <div class="brand-orb"></div>
            <ul class="icon-nav relative">
              <div class="nav-indicator" style="transform: translateY({activeIndex * 68}px);"></div>
              <li class={currentFilter === "My Day" ? "active" : ""} on:click={() => currentFilter = "My Day"} title="My Day"><svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="5"/><path d="M12 1v2M12 21v2M4.22 4.22l1.42 1.42M18.36 18.36l1.42 1.42M1 12h2M21 12h2M4.22 19.78l1.42-1.42M18.36 5.64l1.42-1.42"/></svg></li>
              <li class={currentFilter === "Upcoming" ? "active" : ""} on:click={() => currentFilter = "Upcoming"} title="Upcoming"><svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="4" width="18" height="18" rx="2" ry="2"/><line x1="16" y1="2" x2="16" y2="6"/><line x1="8" y1="2" x2="8" y2="6"/><line x1="3" y1="10" x2="21" y2="10"/></svg></li>
              <li class={currentFilter === "All Tasks" ? "active" : ""} on:click={() => currentFilter = "All Tasks"} title="All Tasks"><svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg></li>
              <li class={currentFilter === "Calendar" ? "active" : ""} on:click={() => currentFilter = "Calendar"} title="Calendar"><svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="4" width="18" height="18" rx="2" ry="2"/><line x1="16" y1="2" x2="16" y2="6"/><line x1="8" y1="2" x2="8" y2="6"/><line x1="3" y1="10" x2="21" y2="10"/></svg></li>
              <li on:click={() => appView = 'stats'} title="Stats Dashboard" style="margin-top: 20px;"><svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M18 20V10M12 20V4M6 20v-6"/></svg></li>
            </ul>
          </div>
          <div class="nav-bottom">
            <button class="nav-action-btn" on:click={() => appView = 'session'} title="Open Session Planner"><svg viewBox="0 0 24 24" fill="currentColor"><polygon points="5 3 19 12 5 21 5 3"/></svg></button>
          </div>
        </nav>

        {#if currentFilter === 'Calendar'}
          <section class="pane-task-pool scrollbar-hide">
            <div class="pool-header"><h2 class="pool-title">All Tasks</h2><span class="pool-count">{filteredTasks.length} items</span></div>
            <div class="pool-content">
              {#each filteredTasks as task (task.id)}
                <div class="parent-card">
                  <div class="parent-card-header" on:dblclick={() => openNotesPanel(task)}>
                    <div class="checkbox {task.completed ? 'checked' : ''}" on:click|stopPropagation={() => toggleComplete(task.id, task.completed)}></div>
                    <span class="title {task.completed ? 'completed-text' : ''}">
                      {task.title}
                      {#if task.notes} <span class="has-notes-indicator">📝</span> {/if}
                      {#if task.recurrence && task.recurrence !== 'None'} <span style="font-size:0.6rem; color: var(--accent-primary);">↻</span> {/if}
                    </span>
                    <button class="task-action-icon expand" on:click|stopPropagation={() => toggleTaskExpansion(task.id)}>{task.expanded ? '▼' : '▶'}</button>
                    <button class="task-action-icon delete" on:click|stopPropagation={() => deleteTask(task.id)}>×</button>
                  </div>
                  {#if task.expanded && !task.completed}
                    <div class="subtasks-list">
                      {#each task.subtasks as subtask (subtask.id)}
                        <div class="subtask-card" draggable="true" on:dragstart={(e) => handleDragStart(e, subtask)} on:dblclick={() => openNotesPanel(subtask)}>
                          <div class="sub-info">
                            <div class="checkbox sub-checkbox {subtask.completed ? 'checked' : ''}" on:click|stopPropagation={() => toggleComplete(subtask.id, subtask.completed)}></div>
                            <span class="sub-title">{subtask.title} {#if subtask.notes} <span class="has-notes-indicator">📝</span> {/if}</span>
                          </div>
                          <button class="task-action-icon delete" on:click|stopPropagation={() => deleteTask(subtask.id)}>×</button>
                        </div>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          </section>
        {/if}

        <section class="pane-main-content">
          {#if currentFilter === 'Calendar'}
             <div class="actionable-calendar scrollbar-hide">
               <div class="calendar-header-nav">
                  <div class="cal-nav-group">
                     <button class="cal-nav-btn" on:click={() => navigateCalendar(-1)}>‹</button>
                     <h2>{calendarDisplayTitle}</h2>
                     <button class="cal-nav-btn" on:click={() => navigateCalendar(1)}>›</button>
                  </div>
                  <div class="cal-view-toggles">
                     <button class={calViewMode === 'month' ? 'active' : ''} on:click={() => calViewMode = 'month'}>Month</button>
                     <button class={calViewMode === 'week' ? 'active' : ''} on:click={() => calViewMode = 'week'}>Week</button>
                     <button class={calViewMode === 'day' ? 'active' : ''} on:click={() => calViewMode = 'day'}>Day</button>
                  </div>
               </div>
               {#if calViewMode === 'month'}
                 <div class="calendar-grid-layout">
                    <div class="weekday-header">Sun</div><div class="weekday-header">Mon</div><div class="weekday-header">Tue</div><div class="weekday-header">Wed</div><div class="weekday-header">Thu</div><div class="weekday-header">Fri</div><div class="weekday-header">Sat</div>
                    {#each calendarMonthDays as day}
                      <div class="cal-day-cell {day.empty ? 'empty' : ''} {activeCalendarDragDate === day.dateString ? 'drag-target' : ''} {calendarPreselectedDate === day.dateString ? 'selected-day' : ''}"
                           on:dragenter|preventDefault|stopPropagation on:dragover|preventDefault={(e) => !day.empty && handleCalendarDragOver(e, day.dateString)} on:dragleave={() => activeCalendarDragDate = null} on:drop|preventDefault={(e) => !day.empty && handleCalendarDrop(e, day.dateString)} on:click={() => !day.empty && viewDayDetails(day.dateString)}>
                        {#if !day.empty}
                          <span class="day-num {day.dateString === todayRealDate ? 'is-today' : ''}">{day.dayNumber}</span>
                          <div class="day-tasks-mini">
                             {#each day.tasks as t} <div class="mini-task-chip">{t.title}</div> {/each}
                          </div>
                        {/if}
                      </div>
                    {/each}
                 </div>
               {:else if calViewMode === 'week'}
                 <div class="calendar-grid-layout week-layout">
                    <div class="weekday-header">Sun</div><div class="weekday-header">Mon</div><div class="weekday-header">Tue</div><div class="weekday-header">Wed</div><div class="weekday-header">Thu</div><div class="weekday-header">Fri</div><div class="weekday-header">Sat</div>
                    {#each calendarWeekDays as day}
                      <div class="cal-day-cell tall-cell {activeCalendarDragDate === day.dateString ? 'drag-target' : ''} {calendarPreselectedDate === day.dateString ? 'selected-day' : ''}"
                           on:dragenter|preventDefault|stopPropagation on:dragover|preventDefault={(e) => handleCalendarDragOver(e, day.dateString)} on:dragleave={() => activeCalendarDragDate = null} on:drop|preventDefault={(e) => !day.empty && handleCalendarDrop(e, day.dateString)} on:click={() => viewDayDetails(day.dateString)}>
                          <span class="day-num {day.isToday ? 'is-today' : ''}">{day.dayNumber}</span>
                          <div class="day-tasks-mini week-tasks-expanded">
                             {#each day.tasks as t} <div class="mini-task-chip expanded">{t.title}</div> {/each}
                          </div>
                       </div>
                    {/each}
                 </div>
               {:else if calViewMode === 'day'}
                 <div class="day-view-layout">
                    {#if activeDayTasks.length === 0}
                       <div class="day-empty-state"><h3>Free Day!</h3><p>You have no active tasks planned for this day.</p></div>
                    {:else}
                       <div class="day-task-list">
                          {#each activeDayTasks as task}
                           <div class="day-task-card">
                             <div class="dt-info"><h4>{task.title}</h4><span class="dt-meta">{task.category}</span></div>
                             <button class="btn-outline" style="padding: 6px 12px; font-size: 0.7rem;" on:click={() => openEditDateModal(task)}>Edit</button>
                           </div>
                         {/each}
                       </div>
                    {/if}
                 </div>
               {/if}
             </div>
          {:else}
             <div class="wide-task-view scrollbar-hide">
                <div class="wide-header-box"><h2>{currentFilter} Overview</h2><p>You have {filteredTasks.length} active tasks.</p></div>
                <div class="wide-task-list">
                  {#each filteredTasks as task (task.id)}
                    <div class="parent-card wide-parent">
                      <div class="parent-card-header" on:dblclick={() => openNotesPanel(task)}>
                        <div class="checkbox {task.completed ? 'checked' : ''}" on:click|stopPropagation={() => toggleComplete(task.id, task.completed)}></div>
                        <span class="title {task.completed ? 'completed-text' : ''}">
                          {task.title}
                          {#if task.notes} <span class="has-notes-indicator">📝</span> {/if}
                          {#if task.recurrence && task.recurrence !== 'None'} <span style="font-size:0.6rem; color: var(--accent-primary); margin-left: 5px;">↻ {task.recurrence}</span> {/if}
                        </span>
                        <div class="task-date-badges" on:click|stopPropagation={() => openEditDateModal(task)}>
                          {#if task.time_label === "Custom Date"}
                            <span class="wide-meta-badge">{formatTaskDate(task.start_date, task.end_date)}</span>
                            {@const remaining = getRemainingState(task.start_date, task.end_date)}
                            {#if remaining} <span class="remaining-badge {remaining.type}">{remaining.text}</span> {/if}
                          {:else}
                            <span class="wide-meta-badge">{task.time_label}</span>
                          {/if}
                        </div>
                        <button class="task-action-icon expand" on:click|stopPropagation={() => toggleTaskExpansion(task.id)}>{task.expanded ? '▼' : '▶'}</button>
                        <button class="task-action-icon delete" on:click|stopPropagation={() => deleteTask(task.id)}>×</button>
                      </div>
                      {#if task.expired && !task.completed}
                        <div class="expired-prompt">
                          <span>⏱️ <strong>Time Expired!</strong> How long did this actually take?</span>
                          <div style="display: flex; align-items: center; gap: 10px;">
                            <input type="number" bind:value={task.tempActualDuration} /> mins
                            <button on:click={() => resolveExpiredTask(task.id, task.tempActualDuration)}>Save & Complete</button>
                          </div>
                        </div>
                      {/if}
                      {#if task.expanded && !task.completed}
                        <div class="subtasks-list wide-subtasks">
                          {#each task.subtasks as subtask (subtask.id)}
                            <div class="subtask-card" draggable="true" on:dragstart={(e) => handleDragStart(e, subtask)} on:dblclick={() => openNotesPanel(subtask)}>
                              <div class="sub-info">
                                <div class="checkbox sub-checkbox {subtask.completed ? 'checked' : ''}" on:click|stopPropagation={() => toggleComplete(subtask.id, subtask.completed)}></div>
                                <span class="sub-title">{subtask.title} {#if subtask.notes} <span class="has-notes-indicator">📝</span> {/if}</span>
                              </div>
                              <div class="sub-meta">
                                   <span class="sub-date-badge" on:click|stopPropagation={() => openEditDateModal(subtask)}>{subtask.time_label === "Custom Date" ? formatTaskDate(subtask.start_date, subtask.end_date) : subtask.time_label}</span>
                                   {#if editingDurationId === subtask.id}
                                     <div class="inline-dur-wrap"><input type="number" bind:value={editingDurationValue} on:blur={() => saveDuration(subtask.id)} on:keydown={(e) => e.key === 'Enter' && saveDuration(subtask.id)} class="inline-dur-input" use:focusNode /><span>m</span></div>
                                   {:else}
                                     <button class="dur-pill" on:click|stopPropagation={() => startEditDuration(subtask.id, subtask.duration)}>{subtask.duration}m</button>
                                   {/if}
                                   <button class="task-action-icon delete" style="margin-left: 8px;" on:click|stopPropagation={() => deleteTask(subtask.id)}>×</button>
                              </div>
                            </div>
                            {#if subtask.expired && !subtask.completed}
                               <div class="expired-prompt subtask-expired">
                                <span>⏱️ How long did this actually take?</span>
                                <div><input type="number" bind:value={subtask.tempActualDuration} /> mins <button on:click={() => resolveExpiredTask(subtask.id, subtask.tempActualDuration)}>Complete</button></div>
                               </div>
                            {/if}
                          {/each}
                          <div class="quick-add-subtask">
                            <span class="add-icon">+</span>
                            <input type="text" placeholder="Type specific action, or 'Review docs for 20m'..." on:keydown={(e) => handleSubtaskKeyPress(e, task.id, e.target)}/>
                          </div>
                        </div>
                      {/if}
                    </div>
                  {/each}
                </div>
             </div>
          {/if}

          {#if selectedTaskForNotes}
            <div class="notes-side-panel" in:fly={{ x: 400, duration: 300 }} out:fly={{ x: 400, duration: 300 }}>
               <div class="nsp-header">
                 <h3>{selectedTaskForNotes.title} Context</h3>
                 <button class="nsp-close" on:click={() => {saveNotes(); selectedTaskForNotes = null;}}>✕</button>
               </div>
               <div class="nsp-body">
                 <label style="font-size: 0.75rem; color: var(--text-muted); text-transform: uppercase; font-weight: 800; letter-spacing: 1px;">Markdown Notes & Links</label>
                 <textarea class="nsp-textarea scrollbar-hide" bind:value={selectedTaskForNotes.notes} placeholder="Paste zoom links, meeting agendas, or brain dumps here..."></textarea>
                 <button class="btn-primary-large" style="width: 100%; margin-top: 15px; padding: 12px;" on:click={() => saveNotes()}>Save Notes</button>
               </div>
            </div>
          {/if}

          <div class="command-pill-wrapper">
            <div class="command-pill">
              {#if currentFilter === 'Calendar' && calViewMode === 'day'}<div class="pill-date-badge">Add to {calendarDisplayTitle}</div>
              {:else if currentFilter === 'Calendar' && calendarPreselectedDate}<div class="pill-date-badge">{calendarPreselectedDate}</div>{/if}
              <span class="cmd-icon">+</span>
              <select bind:value={selectedCategory} class="cmd-select">
                {#each availableCategories as cat}
                  <option value={cat}>{cat}</option>
                {/each}
              </select>
              <input type="text" bind:value={taskInput} on:keydown={handleCommandPillKey} placeholder="Type naturally: 'Review math chapter for 45m tomorrow'..." class="cmd-input" />
            </div>
          </div>
        </section>
      </div>

    {:else if appView === 'session'}
      <div class="view-layer" in:fly={{ x: 50, duration: 400 }} out:fly={{ x: 50, duration: 400 }}>
        <nav class="pane-session-sidebar">
          <button class="back-to-flow-btn" on:click={() => appView = 'tasks'}><span class="arr">←</span> Back to Planning</button>
          <div class="session-sidebar-header"><h3>Today's Actions</h3><p>Drag tasks into the timeline</p></div>
          <div class="session-backlog-list scrollbar-hide">
             {#each sessionBacklogTasks as task}
                <div class="session-card" draggable="true" on:dragstart={(e) => handleDragStart(e, task)}>
                   <div class="sc-content">
                     {#if task.parentTitle} <span class="sc-parent">{task.parentCategory} • {task.parentTitle}</span> {/if}
                     <span class="sc-title">{task.title}</span>
                   </div>
                   <div style="display: flex; align-items: center; gap: 8px;">
                       {#if editingDurationId === task.id}
                          <div class="inline-dur-wrap" on:click|stopPropagation on:mousedown|stopPropagation on:dragstart|preventDefault><input type="number" bind:value={editingDurationValue} on:blur={() => saveDuration(task.id)} on:keydown={(e) => e.key === 'Enter' && saveDuration(task.id)} class="inline-dur-input" use:focusNode /><span>m</span></div>
                       {:else} <span class="sc-dur" title="Click to edit duration" on:click|stopPropagation={() => startEditDuration(task.id, task.duration)}>{task.duration}m</span> {/if}
                       <button class="task-action-icon delete" on:click|stopPropagation={() => deleteTask(task.id)}>×</button>
                   </div>
                </div>
             {/each}
             {#if sessionBacklogTasks.length === 0} <div class="empty-state">No pending actions for today.</div> {/if}
          </div>
        </nav>

        <section class="pane-session-canvas">
           <div class="canvas-top-bar">
             <div class="canvas-branding"><h1>Session Plan</h1><p>Target Finish: <span>{estFinishString}</span></p></div>
             <div class="canvas-actions">
                 <div class="hrs-input"><span>Dur</span><input type="number" bind:value={targetHours} min="1" max="12" /><span>Hr</span></div>
                 <button class="btn-primary" on:click={startSession}>Start Focus <span class="btn-icon">▶</span></button>
             </div>
          </div>
          <div class="canvas-timeline scrollbar-hide">
             {#each Array(Number(targetHours) || 1) as _, index}
              {@const slotDate = new Date(now.getTime() + (index * 60 * 60 * 1000))}
              {@const slotTimeString = formatHHMM(slotDate)}
              {@const slotData = schedule[index]}

              <div class="time-block {activeDragSlot === index ? 'drag-active' : ''}">
                <div class="time-label">
                  <span class="time-primary">{slotTimeString}</span>
                  <div class="time-node"></div>
                </div>

                <div class="block-dropzone" 
                     on:dragover|preventDefault|stopPropagation={(e) => handleDragOverStrict(e, index)}
                     on:drop|preventDefault|stopPropagation={(e) => handleDrop(e, index)}>
                    {#each slotData.tasks as fragment}
                        <div class="canvas-task fluid-card" 
                             draggable="true" 
                             on:dragstart={(e) => handleDragStart(e, fragment)}
                             style="height: {(fragment.displayDur / 60) * 100}%; min-height: 40px; margin-bottom: 2px;">
                          <div class="task-content">
                            <span class="task-name">{fragment.title}</span>
                            <span class="task-dur">{fragment.displayDur}m</span>
                          </div>
                          <button class="task-remove" on:click={() => handlePartialDelete(fragment, index)}>×</button>
                        </div>
                    {/each}
                    {#if slotData.totalMins < 60}
                      <div class="empty-drop-hint" style="height: {(60 - slotData.totalMins) / 60 * 100}%; opacity: {activeDragSlot === index ? 1 : 0.3}">
                        {60 - slotData.totalMins}m free
                      </div>
                    {/if}
                </div>
              </div>
            {/each}
             <div class="canvas-spacer" style="height:120px;"></div>
          </div>
          <div class="command-pill-wrapper">
            <div class="command-pill">
              <div class="pill-date-badge">TODAY</div><span class="cmd-icon">+</span>
              <select bind:value={selectedCategory} class="cmd-select">
                {#each availableCategories as cat}
                  <option value={cat}>{cat}</option>
                {/each}
              </select>
              <input type="text" bind:value={taskInput} on:keydown={handleSessionPillKey} placeholder="Type specific action for today..." class="cmd-input" />
            </div>
          </div>
        </section>
      </div>
    {/if}
  </div>

  {#if showSettingsModal}
    <div class="modal-backdrop" on:click={() => showSettingsModal = false} in:fade={{duration: 200}} out:fade={{duration: 150}}>
      <div class="modal-card-sleek" style="width: 500px;" on:click|stopPropagation in:scale={{start: 0.95, duration: 200, opacity: 0}}>
         <div class="modal-header-sleek">
           <div class="modal-icon-badge">⚙️</div>
           <div><h3>System Settings</h3><p class="pending-task-highlight">Manage application behavior</p></div>
         </div>
         <div class="settings-list">
            <div class="setting-row">
               <div>
                  <h4 style="margin: 0 0 5px 0;">Launch on Startup</h4>
                  <p style="margin: 0; font-size: 0.75rem; color: var(--text-muted);">Automatically start Focus Planner in the background when your computer boots.</p>
               </div>
               <label class="switch">
                  <input type="checkbox" bind:checked={isAutostartEnabled} on:change={toggleAutostart}>
                  <span class="slider round"></span>
               </label>
            </div>
            <div class="setting-row" style="flex-direction: column; align-items: flex-start; gap: 15px;">
               <div style="width: 100%;">
                  <h4 style="margin: 0 0 5px 0;">Manage Categories</h4>
                  <p style="margin: 0; font-size: 0.75rem; color: var(--text-muted);">Add or remove task categories.</p>
               </div>
               <div style="display: flex; gap: 10px; width: 100%;">
                   <input type="text" bind:value={newCategoryInput} placeholder="New Category Name" class="sleek-input" style="flex: 1;" on:keydown={(e) => e.key === 'Enter' && addNewCategory()} />
                   <button class="btn-primary" style="padding: 8px 16px; font-size: 0.8rem; border-radius: 6px;" on:click={addNewCategory}>Add</button>
               </div>
               <div style="display: flex; flex-wrap: wrap; gap: 8px; width: 100%;">
                   {#each availableCategories as cat}
                      <div class="cat-chip">
                         {cat}
                         {#if availableCategories.length > 1}
                           <button class="cat-del" on:click={() => deleteCategory(cat)}>×</button>
                         {/if}
                      </div>
                   {/each}
               </div>
            </div>
            <div class="setting-row">
               <div>
                  <h4 style="margin: 0 0 5px 0;">Global Hotkeys</h4>
                  <p style="margin: 0; font-size: 0.75rem; color: var(--text-muted);"><kbd>Alt+S</kbd> : Play/Pause Timer<br><kbd>Alt+X</kbd> : Quick Add Task</p>
               </div>
            </div>
         </div>
      </div>
    </div>
  {/if}

  {#if showMorningReview}
    <div class="modal-backdrop" in:fade={{duration: 200}} out:fade={{duration: 150}}>
      <div class="modal-card-sleek review-modal" in:scale={{start: 0.95, duration: 200, opacity: 0}}>
         <h2 style="font-size: 1.8rem; margin: 0 0 10px 0;">Good Morning! 🌅</h2>
         <p style="color: var(--text-muted); font-size: 0.9rem; margin: 0 0 20px 0;">You left {overdueReviewTasks.length} tasks unfinished yesterday. Do you want to roll them over to today?</p>
         <div class="review-task-list scrollbar-hide">
            {#each overdueReviewTasks as task}
               <div class="review-item"><span class="ri-cat">{task.category}</span> {task.title}</div>
            {/each}
         </div>
         <div style="display: flex; gap: 15px; margin-top: 20px;">
           <button class="btn-primary-large success-btn" style="flex: 1;" on:click={rolloverTasks}>Move to Today</button>
           <button class="btn-primary-large danger-btn" style="flex: 1;" on:click={deleteOverdueTasks}>Delete Them</button>
         </div>
      </div>
    </div>
  {/if}

  {#if showCalendarModal}
    <div class="modal-backdrop" on:click={closeCalendarModal} in:fade={{duration: 200}} out:fade={{duration: 150}}>
      <div class="modal-card-sleek" on:click|stopPropagation in:scale={{start: 0.95, duration: 200, opacity: 0}}>
        <div class="modal-header-sleek">
           <div class="modal-icon-badge">🗓️</div>
           <div><h3>{editingTaskId ? "Edit Schedule" : "Schedule Task"}</h3><p class="pending-task-highlight">"{pendingTaskName}"</p></div>
        </div>
        <div style="margin-bottom: 20px;">
           <label style="font-size: 0.8rem; color: var(--text-muted); font-weight: bold; text-transform: uppercase;">Recurrence</label>
           <select bind:value={customRecurrence} style="width: 100%; padding: 10px; margin-top: 5px; background: var(--bg-base); border: 1px solid var(--border-color); color: var(--text-main); border-radius: 6px; outline: none;">
             <option value="None">Does not repeat</option> <option value="Daily">Daily</option> <option value="Weekly">Weekly</option> <option value="Monthly">Monthly</option>
           </select>
        </div>
        <div class="date-grid-options">
          <button class="date-option-card" on:click={() => saveTaskDateAction("Today")}><span class="card-icon">☀️</span><span class="card-label">Today</span></button>
          <button class="date-option-card" on:click={() => saveTaskDateAction("Tomorrow")}><span class="card-icon">🌅</span><span class="card-label">Tomorrow</span></button>
          <button class="date-option-card" on:click={() => saveTaskDateAction("This Week")}><span class="card-icon">📅</span><span class="card-label">This Week</span></button>
          <button class="date-option-card" on:click={() => saveTaskDateAction("Whole Month")}><span class="card-icon">📆</span><span class="card-label">Whole Month</span></button>
        </div>
        <div class="modal-divider-sleek"><span>OR CUSTOM RANGE</span></div>
        <div class="custom-range-sleek">
          <div class="date-range-pill"><input type="date" class="sleek-date-input" bind:value={customStartDate} /><span class="date-arrow">→</span><input type="date" class="sleek-date-input" bind:value={customEndDate} min={customStartDate} /></div>
          <button class="btn-primary-large" on:click={() => { 
             if (!customStartDate || !customEndDate) alert("Please select both dates.");
             else if (customEndDate < customStartDate) alert("Invalid Range: The end date cannot be earlier than the start date!");
             else saveTaskDateAction("Custom", customStartDate, customEndDate);
          }}>{editingTaskId ? "Update Schedule" : "Confirm & Add"}</button>
        </div>
      </div>
    </div>
  {/if}
</main>

<style>
  :root {
    --ocean-bg: #0f141e;
    --ocean-surface: #1b2230; --ocean-accent: #6495ED; --ocean-success: #10B981;
    --studio-bg: #0f141e; --studio-surface: #1b2230; --studio-accent: #E11D48; --studio-success: #10B981;
    --amethyst-bg: #13111C; --amethyst-surface: #1D1A27; --amethyst-accent: #C084FC;
    --amethyst-success: #2DD4BF;
    --radius-sm: 6px; --radius-md: 12px; --radius-lg: 20px; --radius-pill: 9999px;
    --transition: all 0.25s cubic-bezier(0.4, 0, 0.2, 1);
  }
  .theme-ocean { --bg-base: var(--ocean-bg); --bg-surface: var(--ocean-surface); --bg-surface-hover: #232b3d; --accent-primary: var(--ocean-accent); --accent-success: var(--ocean-success); --text-main: #f8fafc; --text-muted: #94a3b8;
    --border-color: rgba(255, 255, 255, 0.06); }
  .theme-studio { --bg-base: var(--studio-bg); --bg-surface: var(--studio-surface); --bg-surface-hover: #232b3d; --accent-primary: var(--studio-accent); --accent-success: var(--studio-success);
    --text-main: #f8fafc; --text-muted: #94a3b8; --border-color: rgba(255, 255, 255, 0.06); }
  .theme-amethyst { --bg-base: var(--amethyst-bg); --bg-surface: var(--amethyst-surface); --bg-surface-hover: #262233;
    --accent-primary: var(--amethyst-accent); --accent-success: var(--amethyst-success); --text-main: #f8fafc; --text-muted: #a7a2b9; --border-color: rgba(255, 255, 255, 0.06); }

  :global(body) { margin: 0; font-family: 'Inter', system-ui, sans-serif; background-color: var(--bg-base); color: var(--text-main); overflow: hidden; }
  .app-wrapper { position: relative; height: 100vh; width: 100vw; background-color: var(--bg-base); color: var(--text-main); overflow: hidden; display: flex; flex-direction: column;}
  
  .custom-titlebar { height: 38px; background: rgba(0,0,0,0.2); border-bottom: 1px solid var(--border-color); display: flex; justify-content: space-between; align-items: center; padding: 0 10px; user-select: none; flex-shrink: 0;}
  .titlebar-left { display: flex; align-items: center; gap: 10px; height: 100%; flex: 1;}
  .tb-logo { width: 14px; height: 14px; border-radius: 50%; background: var(--accent-primary); box-shadow: 0 0 8px var(--accent-primary);}
  .tb-title { font-size: 0.75rem; font-weight: 600; color: var(--text-muted); letter-spacing: 0.5px;}
  .titlebar-right { display: flex; align-items: center; height: 100%; gap: 4px; pointer-events: auto;}
  .tb-btn { width: 40px; height: 100%; display: flex; justify-content: center; align-items: center; color: var(--text-muted); cursor: pointer; transition: 0.2s; font-size: 0.9rem;}
  .tb-btn:hover { background: rgba(255,255,255,0.1); color: var(--text-main);}
  .tb-btn.close:hover { background: #ef4444; color: white;}
  .settings-btn { background: none; border: none; font-size: 1rem; cursor: pointer; opacity: 0.7; transition: var(--transition); padding-right: 15px; border-right: 1px solid var(--border-color); margin-right: 10px;}
  .settings-btn:hover { opacity: 1; transform: rotate(45deg);}
  
  .tb-theme-switcher { background: transparent; display: flex; align-items: center; gap: 6px; padding-right: 15px; border-right: 1px solid var(--border-color); margin-right: 5px; height: 20px;}
  .tb-theme-switcher select { background: transparent; border: none; color: var(--text-muted); font-size: 0.7rem; font-weight: 600; outline: none; cursor: pointer; appearance: none; -webkit-appearance: none; padding-right: 5px;}
  .tb-theme-switcher select option { background: var(--bg-surface); }
  .tb-theme-switcher svg { width: 12px; height: 12px; color: var(--accent-primary); pointer-events: none;}

  .main-content-wrapper { flex: 1; position: relative; overflow: hidden; display: flex; }
  .view-layer { position: absolute; inset: 0; display: flex; width: 100%; height: 100%; }

  .pane-slim-nav { width: 72px; background-color: var(--bg-base); border-right: 1px solid var(--border-color); display: flex; flex-direction: column; align-items: center; justify-content: space-between; padding: 24px 0; z-index: 20; flex-shrink: 0;}
  .pane-task-pool { width: 340px; background-color: var(--bg-surface); border-right: 1px solid var(--border-color); display: flex; flex-direction: column; flex-shrink: 0;}
  .pane-main-content { flex: 1; position: relative; display: flex; flex-direction: column; background: radial-gradient(circle at top center, rgba(255,255,255,0.02), transparent 50%);}
  .pane-session-sidebar { width: 340px; background-color: var(--bg-surface); border-right: 1px solid var(--border-color); display: flex; flex-direction: column; flex-shrink: 0;}
  .pane-session-canvas { flex: 1; background-color: var(--bg-base); display: flex; flex-direction: column; position: relative; }

  .brand-orb { width: 32px; height: 32px; border-radius: 50%; background: linear-gradient(135deg, var(--accent-primary), transparent); box-shadow: 0 0 15px rgba(var(--accent-primary), 0.3); margin-bottom: 40px; }
  .icon-nav { position: relative; list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 24px; }
  .nav-indicator { position: absolute; left: 0; top: 0; width: 44px; height: 44px; background-color: var(--bg-surface); border-radius: var(--radius-md); box-shadow: inset 3px 0 0 var(--accent-primary); transition: transform 0.3s cubic-bezier(0.4, 0, 0.2, 1); z-index: 1; pointer-events: none;}
  .icon-nav li { width: 44px; height: 44px; border-radius: var(--radius-md); display: flex; justify-content: center; align-items: center; color: var(--text-muted); cursor: pointer; transition: var(--transition); position: relative; z-index: 2;}
  .icon-nav li:hover { color: var(--text-main); }
  .icon-nav li.active { color: var(--accent-primary); }
  .nav-icon { width: 22px; height: 22px; }
  .nav-action-btn { width: 48px; height: 48px; border-radius: 50%; background: rgba(var(--accent-primary), 0.1); border: 1px solid var(--accent-primary); color: var(--accent-primary); cursor: pointer; display: flex; align-items: center; justify-content: center; transition: var(--transition); box-shadow: 0 0 15px rgba(var(--accent-primary), 0.2);}
  .nav-action-btn:hover { background: var(--accent-primary); color: white; transform: scale(1.05); box-shadow: 0 0 25px rgba(var(--accent-primary), 0.5);}
  .nav-action-btn svg { width: 20px; height: 20px; margin-left: 3px; }

  .pool-header { padding: 30px 24px 20px 24px; display: flex; justify-content: space-between; align-items: flex-end; border-bottom: 1px solid var(--border-color); }
  .pool-title { margin: 0; font-size: 1.25rem; font-weight: 700; letter-spacing: -0.5px; }
  .pool-count { font-size: 0.75rem; color: var(--text-muted); font-weight: 600; text-transform: uppercase; }
  .pool-content { flex: 1; overflow-y: auto; padding: 20px; padding-bottom: 120px;}
  .parent-card { margin-bottom: 12px; }
  .parent-card-header { display: flex; align-items: center; padding: 12px 16px; gap: 12px; background: var(--bg-base); border: 1px solid var(--border-color); border-radius: var(--radius-md); cursor: pointer; transition: var(--transition); }
  .parent-card-header:hover { border-color: rgba(255,255,255,0.15); }
  .checkbox { width: 18px; height: 18px; border: 2px solid var(--text-muted); border-radius: 4px; cursor: pointer; transition: var(--transition); flex-shrink: 0;}
  .checkbox.checked { background: var(--accent-success); border-color: var(--accent-success); }
  .title { font-size: 0.95rem; font-weight: 500; flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis;}
  .has-notes-indicator { font-size: 0.7rem; opacity: 0.7; margin-left: 5px; }
  .completed-text { text-decoration: line-through; color: var(--text-muted); }
  .task-action-icon { background: none; border: none; color: var(--text-muted); font-size: 1rem; cursor: pointer; opacity: 0.4; transition: var(--transition); padding: 0 4px;}
  .task-action-icon:hover { opacity: 1;}
  .task-action-icon.delete:hover { color: #ef4444;}
  .task-action-icon.expand { font-size: 0.6rem; margin-right: 6px;}

  .block-dropzone { display: flex; flex-direction: column; padding: 0 0 0 30px; height: 140px; gap: 2px; }
  .canvas-task.fluid-card { width: 100%; margin: 0; box-sizing: border-box; border-bottom: 1px solid rgba(0,0,0,0.1); }
  .empty-drop-hint { border: 1px dashed var(--border-color); border-radius: 4px; display: flex; align-items: center; justify-content: center; font-size: 0.7rem; color: var(--text-muted); transition: var(--transition); }
  .expired-prompt { background: rgba(245, 158, 11, 0.08); border: 1px dashed rgba(245, 158, 11, 0.4); border-radius: var(--radius-sm); padding: 12px 16px; margin: 8px 0 8px 16px; display: flex; flex-direction: column; gap: 10px; }
  .expired-prompt span { color: #fcd34d; font-size: 0.8rem; font-weight: 500; }
  .expired-prompt input { background: var(--bg-surface); border: 1px solid var(--border-color); color: var(--text-main); font-family: monospace; width: 60px; padding: 4px 8px; border-radius: 4px; outline: none; }
  .expired-prompt button { background: #f59e0b; color: #fff; border: none; padding: 4px 12px; border-radius: 4px; font-weight: 600; cursor: pointer; font-size: 0.75rem;}
  .subtask-expired { margin-left: 24px; padding: 8px 12px; flex-direction: row; justify-content: space-between; align-items: center; }

  .notes-side-panel { position: absolute; right: 0; top: 0; bottom: 0; width: 450px; max-width: 100%; background: var(--bg-surface); z-index: 40; border-left: 1px solid var(--border-color); box-shadow: -10px 0 30px rgba(0,0,0,0.5); display: flex; flex-direction: column;}
  .nsp-header { padding: 25px 30px; border-bottom: 1px solid var(--border-color); display: flex; justify-content: space-between; align-items: center;}
  .nsp-header h3 { margin: 0; font-size: 1.2rem; white-space: nowrap; overflow: hidden; text-overflow: ellipsis;}
  .nsp-close { background: none; border: none; color: var(--text-muted); font-size: 1.2rem; cursor: pointer; transition: var(--transition);}
  .nsp-close:hover { color: var(--text-main);}
  .nsp-body { padding: 30px; flex: 1; display: flex; flex-direction: column;}
  .nsp-textarea { flex: 1; width: 100%; background: rgba(0,0,0,0.2); border: 1px solid var(--border-color); border-radius: 12px; margin-top: 15px; padding: 20px; color: var(--text-main); font-size: 0.95rem; outline: none; resize: none; line-height: 1.5;}
  .nsp-textarea:focus { border-color: var(--accent-primary);}

  .subtasks-list { padding: 10px 0 10px 24px; display: flex; flex-direction: column; gap: 8px;}
  .subtask-card { display: flex; justify-content: space-between; align-items: center; padding: 10px 14px; background: rgba(255,255,255,0.02); border: 1px solid var(--border-color); border-radius: var(--radius-sm); cursor: grab; transition: var(--transition); user-select: none; }
  .subtask-card:hover { background: var(--bg-surface-hover); border-color: rgba(255,255,255,0.1);}
  .subtask-card:active { cursor: grabbing; border-color: var(--accent-primary); }
  .sub-info { display: flex; align-items: center; gap: 12px; flex: 1; min-width: 0; }
  .sub-title { font-size: 0.85rem; color: var(--text-main); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .dur-pill { background: var(--bg-base); border: 1px solid var(--border-color); color: var(--text-muted); padding: 4px 8px; border-radius: 4px; font-size: 0.7rem; font-family: monospace; cursor: pointer;}

  .wide-task-view { width: 100%; max-width: 900px; margin: 0 auto; padding: 40px; padding-bottom: 120px; overflow-y: auto;}
  .wide-header-box { margin-bottom: 30px; border-bottom: 1px solid var(--border-color); padding-bottom: 20px;}
  .wide-header-box h2 { font-size: 2rem; margin: 0 0 10px 0; font-weight: 800;}
  .wide-header-box p { margin: 0; color: var(--text-muted); font-size: 0.9rem;}
  .wide-parent .parent-card-header { padding: 16px 20px; }
  .wide-parent .title { font-size: 1.05rem; }
  .wide-subtasks { padding-left: 40px; }
  .task-date-badges { display: flex; align-items: center; gap: 8px; cursor: pointer; margin-right: 15px;}
  .wide-meta-badge { background: var(--bg-surface); border: 1px solid var(--border-color); color: var(--accent-primary); padding: 4px 10px; border-radius: var(--radius-pill); font-size: 0.75rem; font-weight: 600; font-family: monospace; transition: var(--transition);}
  .task-date-badges:hover .wide-meta-badge { background: rgba(var(--accent-primary), 0.1); border-color: var(--accent-primary);}

  .remaining-badge { padding: 4px 10px; border-radius: var(--radius-pill); font-size: 0.7rem; font-weight: bold; font-family: monospace; transition: var(--transition);}
  .remaining-badge.upcoming { background: rgba(255,255,255,0.05); color: var(--text-muted); border: 1px solid var(--border-color); }
  .remaining-badge.active { background: rgba(16, 185, 129, 0.1); color: #10B981; border: 1px solid rgba(16, 185, 129, 0.3); } 
  .remaining-badge.urgent { background: rgba(245, 158, 11, 0.1); color: #f59e0b; border: 1px solid rgba(245, 158, 11, 0.3); } 
  .remaining-badge.overdue { background: rgba(239, 68, 68, 0.1); color: #ef4444; border: 1px solid rgba(239, 68, 68, 0.3); } 

  .sub-meta { display: flex; align-items: center; gap: 10px;}
  .sub-date-badge { font-size: 0.7rem; color: var(--text-muted); cursor: pointer; border-bottom: 1px dashed var(--border-color); transition: var(--transition);}
  .sub-date-badge:hover { color: var(--accent-primary); border-color: var(--accent-primary);}
  .inline-dur-wrap { display: flex; align-items: center; background: var(--bg-surface); border: 1px solid var(--accent-primary); border-radius: 4px; padding: 2px 6px; box-shadow: 0 0 8px rgba(var(--accent-primary), 0.2);}
  .inline-dur-input { width: 35px; background: transparent; border: none; color: var(--accent-primary); text-align: center; font-family: monospace; outline: none; font-weight: bold;}
  .inline-dur-wrap span { color: var(--accent-primary); font-size: 0.7rem; font-family: monospace; font-weight: bold;}

  .quick-add-subtask { display: flex; align-items: center; gap: 12px; padding: 10px 16px; margin-top: 8px; border-radius: var(--radius-md); background: transparent; border: 1px dashed var(--border-color); transition: var(--transition); opacity: 0.5; }
  .quick-add-subtask:focus-within { opacity: 1; border-color: var(--accent-primary); background: rgba(255,255,255,0.02); }
  .add-icon { color: var(--text-muted); font-weight: bold; font-size: 1.2rem; transition: var(--transition);}
  .quick-add-subtask:focus-within .add-icon { color: var(--accent-primary); }
  .quick-add-subtask input[type="text"] { flex: 1; background: transparent !important; border: none !important; color: var(--text-main); font-size: 0.9rem; outline: none; box-shadow: none !important;}
  .quick-add-subtask input[type="text"]::placeholder { color: var(--text-muted); }

  .cat-progress-wrapper { background: rgba(0,0,0,0.1); padding: 12px 16px; border-radius: 8px; border: 1px solid rgba(255,255,255,0.02);}
  .cat-bar-bg { width: 100%; height: 8px; background: rgba(255,255,255,0.05); border-radius: 4px; overflow: hidden; margin-top: 8px; }
  .cat-bar-fill { height: 100%; border-radius: 4px; transition: width 1s ease-out; }

  .history-container { background: rgba(0,0,0,0.1); border: 1px solid var(--border-color); border-radius: 12px; margin-top: 10px; overflow: hidden; }
  .history-header { display: grid; grid-template-columns: 2fr 1fr 1fr 1fr 1fr; padding: 12px 20px; border-bottom: 1px solid var(--border-color); font-size: 0.75rem; text-transform: uppercase; font-weight: 800; color: var(--text-muted); background: rgba(255,255,255,0.02);}
  .history-row { display: grid; grid-template-columns: 2fr 1fr 1fr 1fr 1fr; padding: 16px 20px; border-bottom: 1px solid rgba(255,255,255,0.02); font-size: 0.85rem; align-items: center; transition: var(--transition);}
  .history-row:last-child { border-bottom: none; }
  .history-row:hover { background: rgba(255,255,255,0.03); }
  .hr-title { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; padding-right: 15px;}

  .actionable-calendar { width: 100%; height: 100%; padding: 40px; box-sizing: border-box; display: flex; flex-direction: column; padding-bottom: 120px; max-width: 1200px; margin: 0 auto;}
  .calendar-header-nav { display: flex; align-items: center; justify-content: space-between; margin-bottom: 30px; padding: 0 20px;}
  .cal-nav-group { display: flex; align-items: center; gap: 20px;}
  .cal-nav-group h2 { font-size: 1.5rem; font-weight: 800; margin: 0; color: var(--text-main); min-width: 250px; text-align: center;}
  .cal-nav-btn { background: var(--bg-surface); border: 1px solid var(--border-color); color: var(--text-main); width: 40px; height: 40px; border-radius: 50%; cursor: pointer; font-size: 1.2rem; transition: var(--transition);}
  .cal-nav-btn:hover { background: var(--accent-primary); border-color: var(--accent-primary); color: white;}
  .cal-view-toggles { display: flex; background: var(--bg-surface); border: 1px solid var(--border-color); border-radius: var(--radius-pill); overflow: hidden; padding: 4px;}
  .cal-view-toggles button { background: transparent; border: none; color: var(--text-muted); padding: 6px 16px; font-size: 0.8rem; font-weight: 600; cursor: pointer; border-radius: var(--radius-pill); transition: var(--transition);}
  .cal-view-toggles button.active { background: var(--accent-primary); color: white;}

  .calendar-grid-layout { display: grid; grid-template-columns: repeat(7, 1fr); gap: 10px; flex: 1; }
  .calendar-grid-layout.week-layout { flex: none; height: 350px; }
  .weekday-header { text-align: center; font-size: 0.75rem; text-transform: uppercase; font-weight: 700; color: var(--text-muted); padding-bottom: 10px;}
  .cal-day-cell { background: rgba(255,255,255,0.01); border: 1px solid var(--border-color); border-radius: var(--radius-md); padding: 12px; display: flex; flex-direction: column; transition: var(--transition); min-height: 100px; cursor: pointer;}
  .cal-day-cell.tall-cell { height: 100%; }
  .cal-day-cell.empty { background: transparent; border-color: transparent; pointer-events: none;}
  .cal-day-cell:hover:not(.empty) { background: var(--bg-surface); border-color: rgba(255,255,255,0.1); transform: translateY(-2px); box-shadow: 0 10px 20px rgba(0,0,0,0.2);}
  .cal-day-cell.drag-target { border-color: var(--accent-primary); background: rgba(var(--accent-primary), 0.05); box-shadow: 0 0 15px rgba(var(--accent-primary), 0.2);}
  .cal-day-cell.selected-day { border: 1px solid var(--accent-primary); box-shadow: inset 0 0 0 1px var(--accent-primary);}
  .day-num { font-size: 0.9rem; font-weight: 600; color: var(--text-muted); margin-bottom: 8px; display: inline-block; width: 24px; height: 24px; line-height: 24px; text-align: center; border-radius: 50%;}
  .day-num.is-today { background: var(--accent-primary); color: white; box-shadow: 0 0 10px rgba(var(--accent-primary), 0.5);}
  .day-tasks-mini { display: flex; flex-direction: column; gap: 4px; overflow-y: auto;}
  .mini-task-chip { background: var(--bg-surface); border-left: 2px solid var(--accent-primary); font-size: 0.7rem; padding: 4px 6px; border-radius: 4px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: var(--text-main);}

  .day-view-layout { flex: 1; display: flex; flex-direction: column; align-items: center; padding-top: 20px;}
  .day-empty-state { text-align: center; opacity: 0.4; margin-top: 50px; }
  .day-empty-state h3 { font-size: 2rem; margin-bottom: 10px;}
  .day-task-list { width: 100%; max-width: 600px; display: flex; flex-direction: column; gap: 12px; }
  .day-task-card { background: var(--bg-surface); border: 1px solid var(--border-color); border-left: 4px solid var(--accent-primary); padding: 20px; border-radius: var(--radius-md); display: flex; justify-content: space-between; align-items: center;}
  .dt-info h4 { margin: 0 0 5px 0; font-size: 1.1rem;}
  .dt-meta { font-size: 0.75rem; color: var(--text-muted); text-transform: uppercase; font-weight: bold; letter-spacing: 1px;}

  .command-pill-wrapper { position: absolute; bottom: 40px; left: 0; right: 0; display: flex; justify-content: center; pointer-events: none; z-index: 20;}
  .command-pill { pointer-events: auto; background: rgba(15, 20, 30, 0.85); backdrop-filter: blur(20px); border: 1px solid var(--border-color); padding: 10px 24px; border-radius: var(--radius-pill); display: flex; align-items: center; gap: 16px; width: 60%; max-width: 700px; box-shadow: 0 20px 40px rgba(0,0,0,0.5); transition: var(--transition);}
  .command-pill:focus-within { border-color: var(--accent-primary); box-shadow: 0 20px 40px rgba(0,0,0,0.7), 0 0 0 1px var(--accent-primary); transform: translateY(-2px);}
  .pill-date-badge { background: var(--accent-primary); color: white; font-size: 0.7rem; padding: 4px 10px; border-radius: var(--radius-pill); font-weight: bold; font-family: monospace;}
  .cmd-icon { color: var(--accent-primary); font-size: 1.5rem; font-weight: 300;}
  .cmd-select { background: transparent; border: none; color: var(--text-muted); outline: none; font-weight: 600; cursor: pointer;}
  .cmd-select option { background: var(--bg-surface); color: var(--text-main); }
  .cmd-input { flex: 1; background: transparent; border: none; color: var(--text-main); font-size: 1rem; outline: none; padding: 10px 0;}

  .back-to-flow-btn { background: none; border: none; border-bottom: 1px solid var(--border-color); padding: 24px 20px; color: var(--text-muted); font-size: 0.85rem; font-weight: 600; text-align: left; cursor: pointer; display: flex; align-items: center; gap: 10px; transition: var(--transition);}
  .back-to-flow-btn:hover { color: var(--text-main); background: rgba(255,255,255,0.02); padding-left: 25px;}
  .back-to-flow-btn .arr { color: var(--accent-primary); font-size: 1.2rem; }
  .session-sidebar-header { padding: 30px 20px 10px 20px; }
  .session-sidebar-header h3 { margin: 0; font-size: 1.1rem; color: var(--accent-primary); font-weight: 800;}
  .session-sidebar-header p { margin: 4px 0 0 0; font-size: 0.75rem; color: var(--text-muted);}
  .session-backlog-list { flex: 1; overflow-y: auto; padding: 10px 20px; display: flex; flex-direction: column; gap: 10px;}
  .session-card { background: var(--bg-base); border: 1px solid var(--border-color); border-radius: var(--radius-md); padding: 14px; display: flex; justify-content: space-between; align-items: center; cursor: grab; transition: var(--transition);}
  .session-card:hover { border-color: rgba(255,255,255,0.2); transform: translateX(2px);}
  .session-card:active { border-color: var(--accent-primary); cursor: grabbing;}
  .sc-content { display: flex; flex-direction: column; gap: 4px; overflow: hidden;}
  .sc-parent { font-size: 0.65rem; text-transform: uppercase; color: var(--text-muted); font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis;}
  .sc-title { font-size: 0.9rem; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis;}
  .sc-dur { background: rgba(255,255,255,0.05); padding: 4px 8px; border-radius: 4px; font-size: 0.7rem; font-family: monospace; color: var(--text-muted); cursor: pointer; transition: var(--transition);}
  .sc-dur:hover { background: rgba(var(--accent-primary), 0.1); color: var(--accent-primary); border: 1px solid var(--accent-primary); padding: 3px 7px; }
  .empty-state { padding: 30px 10px; text-align: center; color: var(--text-muted); font-size: 0.85rem; font-style: italic;}

  .canvas-top-bar { height: 90px; padding: 0 50px; display: flex; justify-content: space-between; align-items: center; border-bottom: 1px solid var(--border-color); background: rgba(15, 20, 30, 0.4); backdrop-filter: blur(10px); z-index: 10; padding-right: 180px; }
  .canvas-branding h1 { margin: 0; font-size: 1.5rem; font-weight: 800; color: var(--accent-primary); letter-spacing: -0.5px;}
  .canvas-branding p { margin: 4px 0 0 0; font-size: 0.75rem; color: var(--text-muted); font-family: monospace; }
  .canvas-actions { display: flex; align-items: center; gap: 20px;}
  .hrs-input { display: flex; align-items: center; gap: 8px; background: var(--bg-surface); padding: 8px 14px; border-radius: var(--radius-pill); border: 1px solid var(--border-color);}
  .hrs-input input { width: 24px; background: transparent; border: none; color: var(--text-main); font-weight: bold; text-align: center; outline: none; font-size: 0.9rem;}
  .btn-primary { background: var(--accent-primary); color: #fff; border: none; padding: 10px 24px; border-radius: var(--radius-pill); font-weight: 700; cursor: pointer; display: flex; align-items: center; gap: 8px; box-shadow: 0 4px 15px rgba(0,0,0,0.2);}
  
  .canvas-timeline { flex: 1; overflow-y: auto; padding: 40px 60px 40px 100px; position: relative; }
  .time-block { position: relative; min-height: 140px; margin-left: 20px; border-left: 1px solid var(--border-color); padding-bottom: 30px; transition: var(--transition); }
  .time-block.drag-active { background: rgba(255,255,255,0.01); border-left-color: var(--accent-primary); }
  .time-label { position: absolute; left: -85px; top: -10px; width: 65px; text-align: right; display: flex; align-items: center; gap: 15px;}
  .time-primary { font-family: monospace; font-weight: 700; color: var(--text-main); font-size: 0.85rem;}
  .time-node { width: 9px; height: 9px; border-radius: 50%; background: var(--bg-base); border: 2px solid var(--border-color); transition: var(--transition); margin-right: -25px; z-index: 2;}
  .canvas-task { background: var(--bg-surface); border: 1px solid var(--border-color); border-left: 4px solid var(--accent-primary); padding: 16px 20px; border-radius: var(--radius-md); display: flex; justify-content: space-between; align-items: center; cursor: grab; position: relative; box-shadow: 0 4px 12px rgba(0,0,0,0.1); transition: var(--transition);}
  .canvas-task:hover { border-color: rgba(255,255,255,0.15); transform: translateY(-1px); }
  .task-content { display: flex; flex-direction: column; gap: 6px; }
  .task-name { font-weight: 500; font-size: 0.95rem; }
  .task-dur { color: var(--text-muted); font-size: 0.75rem; font-family: monospace; cursor: pointer; transition: var(--transition); border-radius: 4px; padding: 2px 6px; margin-left: -6px;}
  .task-dur:hover { background: rgba(var(--accent-primary), 0.1); color: var(--accent-primary); }
  .task-remove { background: none; border: none; color: #ef4444; font-size: 1.5rem; cursor: pointer; opacity: 0.4; padding: 0 10px; transition: var(--transition); }
  .canvas-task:hover .task-remove { opacity: 1; transform: scale(1.1); }
  .time-block * { pointer-events: none; }
  .time-block .canvas-task, .time-block .canvas-task *, .time-block .block-dropzone { pointer-events: auto; }

  .focus-mode-overlay { position: fixed; inset: 0; background-color: var(--bg-base); z-index: 100; display: flex; flex-direction: column; align-items: center; justify-content: center; backdrop-filter: blur(30px);}
  .focus-pulse-bg { position: absolute; width: 800px; height: 800px; border-radius: 50%; filter: blur(150px); opacity: 0.1; animation: pulse 4s infinite alternate; }
  .pulse-primary { background-color: var(--accent-primary); }
  .pulse-success { background-color: var(--accent-success); }
  .pulse-warning { background-color: #f59e0b; opacity: 0.2; }
  .pulse-danger { background-color: #ef4444; opacity: 0.2; }
  
  @keyframes pulse { 0% { transform: scale(0.9); } 100% { transform: scale(1.1); } }
  .focus-content { z-index: 10; display: flex; flex-direction: column; align-items: center; }
  .focus-header { text-transform: uppercase; letter-spacing: 0.4em; color: var(--text-muted); font-size: 0.85rem; font-weight: 700; margin-bottom: 20px;}
  .focus-title { font-size: 3.5rem; font-weight: 800; letter-spacing: -1px; text-align: center; margin: 20px 0;}
  .timer-text { font-size: 10rem; line-height: 1; font-weight: 800; font-family: monospace; margin: 20px 0;}
  .stop-session-btn { padding: 14px 30px; border-radius: var(--radius-pill); border: 1px solid var(--border-color); background: var(--bg-surface); color: var(--text-main); cursor: pointer; font-weight: 600; text-transform: uppercase; letter-spacing: 1px; transition: var(--transition);}
  .success-btn { background: rgba(16, 185, 129, 0.2); color: #10B981; border: 1px solid #10B981; }
  .success-btn:hover { background: #10B981; color: white; box-shadow: 0 10px 20px rgba(16, 185, 129, 0.3);}
  .danger-btn { background: rgba(239, 68, 68, 0.2); color: #ef4444; border: 1px solid #ef4444; }
  .danger-btn:hover { background: #ef4444; color: white; box-shadow: 0 10px 20px rgba(239, 68, 68, 0.3);}
  .ghost-btn { background: transparent; border: 1px solid var(--text-muted); color: var(--text-muted); }
  .ghost-btn:hover { background: rgba(255,255,255,0.1); color: white;}

  .session-summary-box { background: var(--bg-surface); border: 1px solid var(--border-color); padding: 40px; border-radius: var(--radius-lg); width: 600px; max-width: 90%; text-align: left; box-shadow: 0 25px 50px rgba(0,0,0,0.5);}
  .summary-task-list { max-height: 400px; overflow-y: auto; display: flex; flex-direction: column; gap: 10px; margin: 20px 0;}
  .summary-task-item { display: flex; justify-content: space-between; align-items: center; background: rgba(255,255,255,0.02); border: 1px solid var(--border-color); padding: 15px 20px; border-radius: var(--radius-md);}
  .sti-left { display: flex; align-items: center; gap: 15px; overflow: hidden;}
  .sti-index { background: rgba(255,255,255,0.1); width: 24px; height: 24px; display: flex; align-items: center; justify-content: center; border-radius: 50%; font-size: 0.7rem; font-weight: bold; flex-shrink: 0;}
  .sti-title { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis;}
  .sti-right { display: flex; align-items: center; gap: 15px; flex-shrink: 0;}
  .sti-badge { font-size: 0.7rem; padding: 4px 8px; border-radius: 4px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.5px;}
  .sti-badge.sti-success { background: rgba(16, 185, 129, 0.1); color: #10B981; border: 1px solid rgba(16, 185, 129, 0.2);}
  .sti-badge.sti-danger { background: rgba(245, 158, 11, 0.1); color: #f59e0b; border: 1px solid rgba(245, 158, 11, 0.2);}
  .sti-diff { font-family: monospace; font-size: 0.8rem; font-weight: bold; width: 60px; text-align: right;}

  .modal-backdrop { position: fixed; inset: 0; background-color: rgba(0, 0, 0, 0.8); display: flex; justify-content: center; align-items: center; backdrop-filter: blur(15px); z-index: 50;}
  .modal-card-sleek { background: var(--bg-base); border: 1px solid var(--border-color); padding: 35px 40px; border-radius: var(--radius-lg); width: 480px; box-shadow: 0 40px 80px rgba(0,0,0,0.8), inset 0 1px 0 rgba(255,255,255,0.05); }
  .review-modal { width: 550px; }
  .review-task-list { display: flex; flex-direction: column; gap: 8px; max-height: 250px; overflow-y: auto;}
  .review-item { padding: 12px 16px; background: rgba(255,255,255,0.05); border-radius: var(--radius-sm); font-size: 0.9rem; font-weight: 500;}
  .ri-cat { font-size: 0.65rem; background: var(--accent-primary); color: white; padding: 2px 6px; border-radius: 4px; text-transform: uppercase; margin-right: 8px;}

  .settings-list { display: flex; flex-direction: column; gap: 20px;}
  .setting-row { display: flex; justify-content: space-between; align-items: center; padding: 15px; background: rgba(255,255,255,0.02); border: 1px solid var(--border-color); border-radius: var(--radius-md);}
  .sleek-input { background: rgba(0,0,0,0.2); border: 1px solid var(--border-color); color: var(--text-main); padding: 8px 12px; border-radius: 6px; outline: none; font-size: 0.85rem;}
  .cat-chip { background: rgba(255,255,255,0.05); padding: 4px 10px; border-radius: var(--radius-pill); font-size: 0.75rem; display: flex; align-items: center; gap: 6px;}
  .cat-del { background: none; border: none; color: #ef4444; cursor: pointer; opacity: 0.7; padding: 0; font-size: 1rem; line-height: 1;}

  .switch { position: relative; display: inline-block; width: 44px; height: 24px; flex-shrink: 0;}
  .slider { position: absolute; cursor: pointer; top: 0; left: 0; right: 0; bottom: 0; background-color: rgba(255,255,255,0.1); transition: .4s; }
  .slider:before { position: absolute; content: ""; height: 16px; width: 16px; left: 4px; bottom: 4px; background-color: white; transition: .4s; }
  input:checked + .slider { background-color: var(--accent-primary); }
  input:checked + .slider:before { transform: translateX(20px); }
  .slider.round { border-radius: 34px; }
  .slider.round:before { border-radius: 50%; }

  kbd { background: rgba(255,255,255,0.1); padding: 2px 6px; border-radius: 4px; font-family: monospace; font-size: 0.7rem; color: var(--text-main);}

  .modal-header-sleek { display: flex; align-items: center; gap: 20px; margin-bottom: 30px; }
  .modal-icon-badge { width: 50px; height: 50px; border-radius: 14px; background: rgba(var(--accent-primary), 0.1); border: 1px solid rgba(var(--accent-primary), 0.2); display: flex; align-items: center; justify-content: center; font-size: 1.5rem; color: var(--accent-primary); box-shadow: 0 0 20px rgba(var(--accent-primary), 0.15);}
  .modal-header-sleek h3 { margin: 0 0 6px 0; font-size: 1.4rem; font-weight: 800; color: var(--text-main); letter-spacing: -0.5px;}
  .pending-task-highlight { color: var(--text-muted); font-size: 0.95rem; margin: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 300px;}
  
  .date-grid-options { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; margin-bottom: 30px;}
  .date-option-card { background: var(--bg-surface); border: 1px solid var(--border-color); border-radius: var(--radius-md); padding: 16px; display: flex; align-items: center; gap: 12px; cursor: pointer; transition: var(--transition); text-align: left;}
  .date-option-card:hover { background: rgba(255,255,255,0.03); border-color: rgba(255,255,255,0.15); transform: translateY(-2px); box-shadow: 0 10px 20px rgba(0,0,0,0.2);}
  .card-label { color: var(--text-main); font-weight: 600; font-size: 0.95rem;}

  .modal-divider-sleek { display: flex; align-items: center; text-align: center; margin: 25px 0; color: var(--text-muted); }
  .modal-divider-sleek::before, .modal-divider-sleek::after { content: ''; flex: 1; border-bottom: 1px solid var(--border-color); }
  .modal-divider-sleek span { padding: 0 15px; font-size: 0.65rem; font-weight: 800; letter-spacing: 1.5px; opacity: 0.5; }

  .custom-range-sleek { display: flex; flex-direction: column; gap: 20px; }
  .date-range-pill { display: flex; align-items: center; justify-content: space-between; background: var(--bg-surface); padding: 8px 12px; border-radius: var(--radius-pill); border: 1px solid var(--border-color); transition: var(--transition);}
  .date-range-pill:focus-within { border-color: var(--accent-primary); box-shadow: 0 0 0 1px var(--accent-primary);}
  .sleek-date-input { background: transparent; border: none; color: var(--text-main); color-scheme: dark; outline: none; font-family: monospace; font-size: 0.95rem; padding: 8px; cursor: pointer;}
  .date-arrow { color: var(--text-muted); font-size: 1.2rem; font-weight: bold; opacity: 0.5;}
  
  .btn-primary-large { background: var(--accent-primary); color: white; border: none; padding: 16px; border-radius: var(--radius-pill); font-weight: 800; cursor: pointer; transition: var(--transition); text-transform: uppercase; letter-spacing: 1px; font-size: 0.9rem; box-shadow: 0 10px 20px rgba(0,0,0,0.2);}
  .btn-primary-large:hover { filter: brightness(1.15); transform: translateY(-2px); box-shadow: 0 15px 30px rgba(var(--accent-primary), 0.3);}

  .scrollbar-hide::-webkit-scrollbar { display: none; }
  .scrollbar-hide { -ms-overflow-style: none; scrollbar-width: none; }
</style>