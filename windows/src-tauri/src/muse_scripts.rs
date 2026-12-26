pub const BACKGROUND_RAF_INIT_JS: &str = r####"  (() => {
    try {
      if (window.__museRafInstalled) return;
      window.__museRafInstalled = true;
      const origRaf = window.requestAnimationFrame ? window.requestAnimationFrame.bind(window) : null;
      const origCancel = window.cancelAnimationFrame ? window.cancelAnimationFrame.bind(window) : null;
      if (!origRaf) return;
      let nextId = -1;
      const timers = new Map();
      window.requestAnimationFrame = (cb) => {
        if (typeof cb !== 'function') return 0;
        if (document.visibilityState === 'hidden' || window.__museBgSuspended === true) {
          const id = nextId--;
          const tid = setTimeout(() => { timers.delete(id); cb(performance.now()); }, 32);
          timers.set(id, tid);
          return id;
        }
        return origRaf(cb);
      };
      window.cancelAnimationFrame = (id) => {
        if (timers.has(id)) {
          clearTimeout(timers.get(id));
          timers.delete(id);
          return;
        }
        if (origCancel) origCancel(id);
      };
    } catch (_) {}
  })();"####;

pub const BACKGROUND_SUSPEND_INIT_JS: &str = r####"  (() => {
    try {
      if (window !== window.top) return;
      if (window.__museBgSuspendInstalled) return;
      window.__museBgSuspendInstalled = true;
      window.__museBgSuspended = false;

      const BG_NOISE_FETCH_RE = /google-analytics|googletagmanager|\/cdn-cgi\/rum|\/otlp\/|\/pixel\//i;

      if (typeof window.fetch === 'function') {
        const prevFetch = window.fetch.bind(window);
        window.fetch = function(input, init) {
          try {
            if (window.__museBgSuspended) {
              const url = typeof input === 'string' ? input : (input && input.url ? String(input.url) : '');
              if (url && BG_NOISE_FETCH_RE.test(url)) {
                return Promise.resolve(new Response('{}', { status: 200, headers: { 'Content-Type': 'application/json' } }));
              }
            }
          } catch (_) {}
          return prevFetch(input, init);
        };
      }

      window.__museSetBgSuspended = (suspend) => {
        const next = Boolean(suspend);
        if (next === window.__museBgSuspended) return;
        window.__museBgSuspended = next;
      };
    } catch (_) {}
  })();"####;

pub const NET_HOOK_INIT_JS: &str = r####"  (() => {
    try {
      if (window !== window.top) return;
      if (window.__museNet && window.__museNet.installed) return;
      const state = { installed: true, seq: 0, entries: [], wsLastAt: 0, wsText: '', esLastAt: 0, esText: '' };
      window.__museNet = state;
      const TELEMETRY_RE = /google-analytics|googletagmanager|\/_mp\/|\/cdn-cgi\/rum|\/otlp\/|\/pixel\/|\/unread-count|\/consent\/status|\/client-ip|\.(?:js|css|png|jpg|jpeg|svg|woff2?|ico)(?:\?|$)/i;
      const pushEntry = (e) => { state.entries.push(e); if (state.entries.length > 40) state.entries.splice(0, state.entries.length - 40); };
      if (typeof window.fetch === 'function') {
        const origFetch = window.fetch.bind(window);
        window.fetch = function(input, init) {
          let url = '', method = 'GET';
          try {
            url = typeof input === 'string' ? input : (input && input.url ? String(input.url) : '');
            method = ((init && init.method) || (input && input.method) || 'GET').toUpperCase();
          } catch (_) {}
          const p = origFetch(input, init);
          try {
            if (!url || TELEMETRY_RE.test(url)) return p;
            const startedAt = Date.now();
            const entry = { id: ++state.seq, url: url.slice(0, 220), method, startedAt, updatedAt: startedAt, status: 0, contentType: '', isStream: false, done: false, text: '', errorSnippet: '' };
            pushEntry(entry);
            p.then((resp) => {
              try {
                if (!resp) { entry.done = true; return; }
                entry.status = resp.status || 0;
                entry.updatedAt = Date.now();
                const ct = (resp.headers && resp.headers.get ? (resp.headers.get('content-type') || '') : '').toLowerCase();
                entry.contentType = ct;
                if (entry.status >= 400 && resp.clone) {
                  resp.clone().text().then((t) => { entry.errorSnippet = (t || '').replace(/\s+/g, ' ').trim().slice(0, 220); entry.done = true; }).catch(() => { entry.done = true; });
                  return;
                }
                entry.isStream = ct.includes('event-stream') || ct.includes('ndjson') || ct.includes('stream');
                entry.done = !entry.isStream;
              } catch (_) { entry.done = true; }
            }).catch((err) => { entry.done = true; entry.errorSnippet = String(err || '').slice(0, 200); });
          } catch (_) {}
          return p;
        };
      }
    } catch (_) {}
  })();"####;

pub const RUNTIME_INIT_JS: &str = r####"  (() => {
    try {
      if (location.protocol !== 'https:') return;
      if (window !== window.top) return;
      if (window.__museRuntimeInstalled) return;
      window.__museRuntimeInstalled = true;

      const initHost = (location.hostname || '').toLowerCase();
      const isMuseHost = initHost === 'muse.ai' || initHost.endsWith('.muse.ai');
      const origFetch = window.fetch;
      const authCheck = window.__museAuthCheck || { status: 'unknown', reason: '', checkedAt: 0, inflight: false, failCount: 0 };
      window.__museAuthCheck = authCheck;

      const markAuthInvalid = (reason) => {
        authCheck.failCount = (authCheck.failCount || 0) + 1;
        authCheck.reason = String(reason || 'unauthorized');
        authCheck.checkedAt = Date.now();
        // Require at least 2 confirmed core-auth 401 failures before flipping to invalid,
        // preventing transient proxy/WAF/network blips from showing false "logged out".
        if (authCheck.failCount >= 2) {
          authCheck.status = 'invalid';
          window.__museQuota = null; window.__museQuotaDetail = null; window.__museScheduledTasks = [];
          try {
            localStorage.removeItem('__muse_cached_quota__');
            localStorage.removeItem('__muse_cached_quota_detail_v2__');
            localStorage.removeItem('__muse_cached_scheduled_tasks_v1__');
          } catch (_) {}
        }
      };
      const markAuthOk = () => { authCheck.failCount = 0; authCheck.status = 'ok'; authCheck.reason = ''; authCheck.checkedAt = Date.now(); };

      const BAD_EMAIL_RE = /^(?:support|privacy|help|legal|press|noreply|no-reply|info|security|contact|abuse|feedback|sales|terms|hello|team|admin|postmaster|notifications)@/i;
      const EMAIL_RE = /^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$/;
      const PROVIDER_EMAIL_RE = /@(?:[a-z0-9-]+\.)?(?:muse\.ai|meta\.com|facebook\.com)$/i;
      const BAD_NAME_RE = /^(?:Meta|Muse|Button|Settings|Profile|Account|User|Avatar|Loading|Unknown|Hatch|Home|Chat|New Chat|Log in|Sign up|待登录账号|已登录账号|通用|设置)$/i;
      const isGoodEmail = (s) => typeof s === 'string' && EMAIL_RE.test(s.trim().toLowerCase()) && !BAD_EMAIL_RE.test(s.trim().toLowerCase()) && !s.toLowerCase().endsWith('@example.com') && !s.toLowerCase().endsWith('@sentry.io');
      const recordApiEmail = (raw) => {
        if (!isGoodEmail(raw)) return;
        const clean = raw.trim().toLowerCase();
        if (!window.__museApiEmail || (PROVIDER_EMAIL_RE.test(window.__museApiEmail) && !PROVIDER_EMAIL_RE.test(clean))) window.__museApiEmail = clean;
      };
      const recordApiName = (raw) => {
        if (typeof raw !== 'string') return;
        const clean = raw.replace(/\s+/g, ' ').trim();
        if (clean.length < 2 || clean.length > 60 || /^https?:\/\//i.test(clean) || /^\d+$/.test(clean) || BAD_NAME_RE.test(clean)) return;
        if (!window.__museApiName) window.__museApiName = clean;
      };

      // Track email/phone typed into login form so identity is immediately known upon login
      document.addEventListener('input', (ev) => {
        try {
          const el = ev.target;
          if (!el || el.tagName !== 'INPUT') return;
          const t = (el.type || '').toLowerCase();
          const n = ((el.name || '') + ' ' + (el.id || '') + ' ' + (el.placeholder || '')).toLowerCase();
          if (t === 'email' || /email|邮箱|mail/.test(n)) {
            const v = (el.value || '').trim();
            if (isGoodEmail(v)) window.__museTypedEmail = v.toLowerCase();
          }
        } catch (_) {}
      }, true);

      const setQuota = (text, pct) => {
        if (!text) return;
        const cleanPct = typeof pct === 'number' && Number.isFinite(pct) ? Math.max(0, Math.min(100, Math.round(pct))) : null;
        const obj = { text: String(text).slice(0, 48), pct: cleanPct };
        window.__museQuota = obj;
        try { localStorage.setItem('__muse_cached_quota__', JSON.stringify(obj)); } catch (_) {}
      };
      const saveDetail = (detail) => {
        if (!detail || !detail.planLabel) return;
        window.__museQuotaDetail = detail;
        try { localStorage.setItem('__muse_cached_quota_detail_v2__', JSON.stringify(detail)); } catch (_) {}
        const rem = typeof detail.planUsedPercent === 'number' ? Math.max(0, Math.min(100, 100 - detail.planUsedPercent)) : null;
        setQuota(detail.planValue || detail.planLabel, rem);
      };
      window.__museSaveDetail = saveDetail;

      const SCHED_CACHE_KEY = '__muse_cached_scheduled_tasks_v1__';
      const SCHED_SIGNAL_RE = /scheduled_task|scheduledTask|ScheduledTask|upcoming_task|upcomingTask|UpcomingTask|recurring_task|recurringTask|goal_scheduled_task|GoalScheduledTask|cron_expression|cronExpression|recurrence_rule|recurrenceRule|next_run_at|nextRunAt|next_execution_at|nextExecutionAt|schedule_description|scheduleDescription|schedule_text|scheduleText|human_agent_tasks|humanAgentTasks/i;
      const SCHED_SKIP_KEYS = new Set([
        'messages', 'message', 'conversation', 'conversations', 'turns', 'history',
        'tool_calls', 'toolCalls', 'deltas', 'delta', 'chunks', 'embeddings', 'style', 'styles',
        '_owner', '_store', 'return', 'sibling', 'child', 'alternate', 'stateNode'
      ]);
      const SCHED_CONTAINER_KEY_RE = /(?:scheduled_?tasks?|upcoming_?tasks?|recurring_?tasks?|goal_?scheduled_?tasks?|cron_?jobs?|automations?|routines?|reminders?|human_?agent_?tasks?)/i;
      const SCHED_TYPE_RE = /(?:scheduled_?task|upcoming_?task|recurring_?task|goal_?scheduled_?task|cron_?job|automation|routine)/i;
      const UUID_ONLY_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

      const fmtSchedTime = (raw) => {
        if (raw == null || raw === '') return '';
        let d = null;
        if (typeof raw === 'number' && Number.isFinite(raw) && raw > 1000000000) {
          d = new Date(raw > 100000000000 ? raw : raw * 1000);
        } else if (typeof raw === 'string') {
          const s = raw.trim();
          if (/^\d{10,13}$/.test(s)) {
            const n = Number(s);
            d = new Date(n > 100000000000 ? n : n * 1000);
          } else if (/^\d{4}-\d{2}-\d{2}/.test(s)) {
            d = new Date(s);
          } else {
            return s.slice(0, 40);
          }
        }
        if (!d || Number.isNaN(d.getTime())) return '';
        const mm = String(d.getMonth() + 1).padStart(2, '0');
        const dd = String(d.getDate()).padStart(2, '0');
        const hh = String(d.getHours()).padStart(2, '0');
        const mi = String(d.getMinutes()).padStart(2, '0');
        return `${mm}-${dd} ${hh}:${mi}`;
      };

      const fmtSchedSpec = (val) => {
        if (!val) return '';
        if (typeof val === 'string') return val.replace(/\s+/g, ' ').trim().slice(0, 64);
        if (typeof val === 'object' && !Array.isArray(val)) {
          const parts = [];
          for (const k of ['description', 'label', 'text', 'human', 'summary', 'cron', 'cron_expression', 'cronExpression', 'rrule', 'frequency', 'cadence', 'interval', 'time', 'timeOfDay', 'time_of_day']) {
            if (typeof val[k] === 'string' && val[k].trim()) parts.push(val[k].trim());
          }
          if (parts.length) return parts.slice(0, 2).join(' · ').slice(0, 64);
        }
        return '';
      };

      const normalizeSchedStatus = (node) => {
        const raw = node.status ?? node.state ?? node.task_status ?? node.taskStatus;
        if (typeof raw === 'string' && raw.trim()) {
          const low = raw.trim().toLowerCase();
          if (low === 'deleted' || low === 'cancelled' || low === 'canceled' || low === 'archived') return '__drop__';
          if (low === 'active' || low === 'enabled' || low === 'scheduled' || low === 'running' || low === 'pending' || low === 'upcoming') return '已启用';
          if (low === 'paused' || low === 'disabled' || low === 'inactive') return '已暂停';
          if (low === 'completed' || low === 'done' || low === 'finished') return '已完成';
          return raw.trim().slice(0, 24);
        }
        if (node.is_deleted === true || node.deleted === true) return '__drop__';
        if (node.paused === true || node.is_paused === true || node.isPaused === true) return '已暂停';
        if (node.enabled === false || node.is_enabled === false || node.isEnabled === false || node.active === false || node.is_active === false || node.isActive === false) return '已暂停';
        return '已启用';
      };

      const extractScheduledTasksFromNode = (root, out, seen, sourceLabel) => {
        if (!root || typeof root !== 'object') return;
        const visited = new WeakSet();
        let steps = 0;
        const isBillingOrPlanObj = (node) => {
          try {
            if ('subscription' in node || 'subscriptionType' in node || 'subscription_type' in node ||
                'price' in node || 'currency' in node || 'billing_cycle' in node || 'billingCycle' in node ||
                'plan_id' in node || 'planId' in node || 'quotaStatus' in node || 'quota_status' in node ||
                'percentUsed' in node || 'percent_used' in node || 'topupBalance' in node || 'topup_balance' in node) return true;
            const tn = String(node.__typename || node.type || '');
            if (/subscription|billing|plan|tier|price|invoice|quota|usage/i.test(tn)) return true;
          } catch (_) { return true; }
          return false;
        };
        const walk = (node, depth, inTaskContainer) => {
          if (!node || typeof node !== 'object' || depth > 10 || steps > 1200 || out.length >= 30) return;
          try {
            if (typeof Node !== 'undefined' && node instanceof Node) return;
            if (typeof Window !== 'undefined' && node instanceof Window) return;
            if (node === window || node === document) return;
          } catch (_) { return; }
          try {
            if (visited.has(node)) return;
            visited.add(node);
          } catch (_) { return; }
          steps++;
          if (Array.isArray(node)) {
            for (let i = 0; i < node.length && i < 60 && out.length < 30; i++) {
              try { walk(node[i], depth + 1, inTaskContainer); } catch (_) {}
            }
            return;
          }
          try {
            if (isBillingOrPlanObj(node)) return;
            const typeStr = String(node.__typename || node.type || node.kind || '');
            const isExplicitType = SCHED_TYPE_RE.test(typeStr);
            const hasStrongScheduleField = Boolean(
              node.cron != null || node.cron_expression != null || node.cronExpression != null ||
              node.rrule != null || node.recurrence != null || node.recurrence_rule != null || node.recurrenceRule != null ||
              node.schedule_text != null || node.scheduleText != null ||
              node.schedule_description != null || node.scheduleDescription != null ||
              node.schedule_label != null || node.scheduleLabel != null ||
              node.next_run_at != null || node.nextRunAt != null ||
              node.next_execution_at != null || node.nextExecutionAt != null ||
              node.scheduled_at != null || node.scheduledAt != null ||
              node.scheduled_for != null || node.scheduledFor != null ||
              node.trigger_at != null || node.triggerAt != null ||
              node.is_recurring === true || node.isRecurring === true
            );
            const hasContextScheduleField = (isExplicitType || inTaskContainer) && Boolean(
              node.schedule != null || node.cadence != null || node.frequency != null
            );
            if (hasStrongScheduleField || hasContextScheduleField || isExplicitType || inTaskContainer) {
              let title = '';
              for (const tk of ['title', 'name', 'label', 'summary', 'task_name', 'taskName', 'goal_title', 'goalTitle', 'subject', 'prompt', 'instruction', 'instructions', 'description']) {
                const tv = node[tk];
                if (typeof tv === 'string' && tv.trim().length >= 2) {
                  const cand = tv.replace(/\s+/g, ' ').trim();
                  if (!/^https?:\/\//i.test(cand) && !UUID_ONLY_RE.test(cand)) {
                    title = cand.slice(0, 90);
                    break;
                  }
                }
              }
              const nextRun = fmtSchedTime(
                node.next_run_at ?? node.nextRunAt ?? node.next_execution_at ?? node.nextExecutionAt ??
                node.scheduled_at ?? node.scheduledAt ?? node.scheduled_for ?? node.scheduledFor ??
                node.trigger_at ?? node.triggerAt ?? node.run_at ?? node.runAt
              );
              let schedule =
                fmtSchedSpec(node.schedule_description ?? node.scheduleDescription) ||
                fmtSchedSpec(node.schedule_text ?? node.scheduleText) ||
                fmtSchedSpec(node.schedule_label ?? node.scheduleLabel) ||
                fmtSchedSpec(node.recurrence_description ?? node.recurrenceDescription) ||
                fmtSchedSpec(node.schedule) ||
                fmtSchedSpec(node.recurrence_rule ?? node.recurrenceRule ?? node.recurrence) ||
                fmtSchedSpec(node.rrule) ||
                fmtSchedSpec(node.cron_expression ?? node.cronExpression ?? node.cron) ||
                fmtSchedSpec(node.cadence ?? node.frequency ?? node.interval);
              if (!schedule && nextRun) schedule = '下次 ' + nextRun;
              if (title && (schedule || isExplicitType || inTaskContainer)) {
                const status = normalizeSchedStatus(node);
                if (status !== '__drop__') {
                  const key = title.toLowerCase();
                  if (!seen.has(key)) {
                    seen.add(key);
                    out.push({
                      title,
                      schedule: schedule || '定时执行',
                      status,
                      nextRun: nextRun || '',
                      source: sourceLabel || 'live',
                    });
                  }
                }
              }
            }
            const keys = Object.keys(node);
            for (let i = 0; i < keys.length && i < 48 && out.length < 30; i++) {
              const k = keys[i];
              if (SCHED_SKIP_KEYS.has(k)) continue;
              let v;
              try { v = node[k]; } catch (_) { continue; }
              if (v && typeof v === 'object') {
                walk(v, depth + 1, inTaskContainer || SCHED_CONTAINER_KEY_RE.test(k));
              }
            }
          } catch (_) {}
        };
        walk(root, 0, false);
      };

      const SCHED_CACHE_TTL_MS = 10 * 60 * 1000;
      const mergeScheduledTasksCache = (found, sourceLabel, replaceSource) => {
        if (!Array.isArray(found)) return;
        if (found.length === 0 && !replaceSource) return;
        const existing = Array.isArray(window.__museScheduledTasks) ? window.__museScheduledTasks : [];
        const byKey = new Map();
        for (const item of existing) {
          if (!item || !item.title) continue;
          if (replaceSource && item.source === sourceLabel) continue;
          byKey.set(String(item.title).toLowerCase(), item);
        }
        for (const item of found) {
          if (!item || !item.title) continue;
          byKey.set(String(item.title).toLowerCase(), {
            title: String(item.title).slice(0, 90),
            schedule: String(item.schedule || '定时执行').slice(0, 64),
            status: String(item.status || '已启用').slice(0, 24),
            nextRun: String(item.nextRun || '').slice(0, 40),
            source: sourceLabel || item.source || 'live',
          });
        }
        const merged = Array.from(byKey.values()).slice(0, 40);
        window.__museScheduledTasks = merged;
        try {
          localStorage.setItem(SCHED_CACHE_KEY, JSON.stringify({ updatedAtMs: Date.now(), tasks: merged }));
        } catch (_) {}
      };

      const inspectScheduledText = (txt, sourceLabel) => {
        if (typeof txt !== 'string' || txt.length < 16 || txt.length > 260000) return 0;
        if (!SCHED_SIGNAL_RE.test(txt)) return 0;
        const out = [];
        const seen = new Set();
        try {
          extractScheduledTasksFromNode(JSON.parse(txt), out, seen, sourceLabel);
        } catch (_) {
          const lines = txt.split('\n');
          for (let i = 0; i < lines.length && i < 500 && out.length < 30; i++) {
            const line = lines[i];
            if (!line || !SCHED_SIGNAL_RE.test(line)) continue;
            const idx = line.indexOf(':');
            const rest = (idx > 0 && idx < 16) ? line.slice(idx + 1).trim() : line.trim();
            if (rest.startsWith('{') || rest.startsWith('[')) {
              try { extractScheduledTasksFromNode(JSON.parse(rest), out, seen, sourceLabel); } catch (_) {}
            }
          }
        }
        if (out.length > 0) mergeScheduledTasksCache(out, sourceLabel);
        return out.length;
      };

      window.__museExtractScheduledTasksFromNode = extractScheduledTasksFromNode;
      window.__museMergeScheduledTasks = mergeScheduledTasksCache;
      try {
        const cachedRaw = localStorage.getItem(SCHED_CACHE_KEY);
        if (cachedRaw) {
          const parsed = JSON.parse(cachedRaw);
          if (parsed && Array.isArray(parsed.tasks) && parsed.tasks.length > 0 && (!parsed.updatedAtMs || (Date.now() - parsed.updatedAtMs) < SCHED_CACHE_TTL_MS)) {
            window.__museScheduledTasks = parsed.tasks.slice(0, 40);
          }
        }
      } catch (_) {}

      const mapMuseSub = (node) => {
        if (!node || typeof node !== 'object') return null;
        const s = (node.subscription && typeof node.subscription === 'object' && node.subscription.usage) ? node.subscription : node;
        const u = s.usage;
        if (!u || typeof u !== 'object') return null;
        if (!('state' in u) && !('percentUsed' in u) && !('percent_used' in u) && !('quotaStatus' in u) && !('quota_status' in u)) return null;
        const subType = s.subscriptionType || s.subscription_type || '';
        const tierName = (s.tier && typeof s.tier.name === 'string' && s.tier.name.trim()) || '';
        const planLabel = (typeof s.usageRowLabel === 'string' && s.usageRowLabel.trim()) || (typeof s.usage_row_label === 'string' && s.usage_row_label.trim()) || tierName || (subType === 'PAID' ? '订阅版' : subType === 'FREE' ? '免费版' : '基础额度');
        const rawPct = typeof u.percentUsed === 'number' ? u.percentUsed : u.percent_used;
        const qStatus = u.quotaStatus || u.quota_status || '';
        let planUsedPercent = null;
        if (u.state !== 'UNLIMITED' && typeof rawPct === 'number' && Number.isFinite(rawPct)) planUsedPercent = Math.max(0, Math.min(100, Math.round(rawPct)));
        else if (qStatus === 'DEPLETED') planUsedPercent = 100;
        const rawVal = (typeof s.usageRowValueLabel === 'string' && s.usageRowValueLabel.trim()) || (typeof s.usage_row_value_label === 'string' && s.usage_row_value_label.trim()) || '';
        const planValue = rawVal || (u.state === 'UNLIMITED' ? '无限额度' : planUsedPercent !== null ? ('已使用 ' + planUsedPercent + '%') : qStatus === 'DEPLETED' ? '已用尽' : qStatus === 'LOW' ? '额度偏低' : '额度充足');
        let planSubtext = (typeof s.statusSubtitle === 'string' && s.statusSubtitle.trim()) || (typeof s.usageRowFooter === 'string' && s.usageRowFooter.trim()) || null;
        if (!planSubtext) {
          const rawReset = u.resetsAt ?? u.resets_at;
          if (typeof rawReset === 'number' && rawReset > 1000000000) {
            const d = new Date(rawReset > 100000000000 ? rawReset : rawReset * 1000);
            if (!Number.isNaN(d.getTime())) planSubtext = '将在 ' + (d.getMonth() + 1) + '月' + d.getDate() + '日重置';
          }
        }
        const topupVal = (typeof s.topupRowValueLabel === 'string' && s.topupRowValueLabel.trim()) || '';
        const topupBal = typeof s.topupBalance === 'number' ? s.topupBalance : s.topup_balance;
        const topupTot = typeof s.topupTotal === 'number' ? s.topupTotal : s.topup_total;
        let extraLabel = null, extraValue = null, extraSubtext = null, extraUsedPercent = null;
        if (topupVal || (typeof topupTot === 'number' && topupTot > 0)) {
          extraLabel = (typeof s.topupRowLabel === 'string' && s.topupRowLabel.trim()) || '额外的使用额度';
          if (typeof topupTot === 'number' && topupTot > 0 && typeof topupBal === 'number') extraUsedPercent = Math.max(0, Math.min(100, Math.round(((topupTot - topupBal) / topupTot) * 100)));
          else if (topupVal) {
            const mp = topupVal.match(/(\d{1,3})\s*%/);
            if (mp) extraUsedPercent = Math.max(0, Math.min(100, parseInt(mp[1], 10)));
          }
          extraValue = topupVal || (extraUsedPercent !== null ? ('已使用 ' + extraUsedPercent + '%') : null);
          extraSubtext = '从不过期';
        }
        return { planLabel, planValue, planSubtext, planUsedPercent, extraLabel, extraValue, extraSubtext, extraUsedPercent };
      };

      const SKIP_INSPECT_KEYS = new Set([
        'messages', 'message', 'conversation', 'conversations', 'turns', 'history', 'content', 'contents',
        'prompt', 'prompts', 'choices', 'parts', 'examples', 'samples', 'suggestions', 'tool_calls', 'toolCalls', 'delta', 'deltas',
        // Never inspect third-party connected mailboxes / OAuth integrations / MCP connectors as the Meta login email
        'integrations', 'integration', 'connectors', 'connector', 'connected_accounts', 'connectedAccounts',
        'linked_accounts', 'linkedAccounts', 'third_party_accounts', 'thirdPartyAccounts',
        'oauth_accounts', 'oauthAccounts', 'external_accounts', 'externalAccounts',
        'mailboxes', 'mailbox', 'mail_accounts', 'mailAccounts', 'gmail', 'smtp', 'imap',
        'connections', 'connection', 'apps', 'tools', 'plugins', 'mcp', 'mcp_servers', 'mcpServers',
        'channels', 'channel', 'webhooks', 'recipients', 'senders', 'emails', 'from', 'to', 'cc', 'bcc'
      ]);
      const INTEGRATION_VAL_RE = /gmail|outlook|imap|smtp|oauth|connector|integration|mcp|calendar|drive|slack|notion|github|discord|telegram|whatsapp|mailbox|mail_account|email_tool/i;
      const isIntegrationObj = (node) => {
        if ('provider' in node || 'provider_id' in node || 'providerId' in node || 'connector_id' in node || 'connectorId' in node ||
            'integration_id' in node || 'integrationId' in node || 'oauth_provider' in node || 'oauthProvider' in node ||
            'scopes' in node || 'smtp_host' in node || 'imap_host' in node || 'mailbox_id' in node || 'mailboxId' in node ||
            'mcp_server' in node || 'mcpServer' in node || 'connection_id' in node || 'connectionId' in node) return true;
        for (const k of ['type', 'kind', 'service', 'app', 'source', 'tool', 'tool_name', 'toolName', 'connector', 'integration']) {
          if (typeof node[k] === 'string' && INTEGRATION_VAL_RE.test(node[k])) return true;
        }
        return false;
      };
      const EXPLICIT_EMAIL_KEYS = [
        'user_email', 'userEmail', 'primary_email', 'primaryEmail',
        'billing_email', 'billingEmail', 'customer_email', 'customerEmail',
        'login_email', 'loginEmail', 'account_email', 'accountEmail',
        'verified_email', 'verifiedEmail'
      ];
      const inspectNode = (node, depth, skipSub) => {
        if (!node || typeof node !== 'object' || depth > 10) return;
        if (Array.isArray(node)) { for (let i = 0; i < node.length && i < 30; i++) inspectNode(node[i], depth + 1, skipSub); return; }
        const integrationNode = isIntegrationObj(node);
        const looksLikeUserObj = !integrationNode && (
          'user_id' in node || 'userId' in node || 'viewer_id' in node || 'viewerId' in node ||
          'subscription' in node || 'subscriptionType' in node || 'subscription_type' in node ||
          'is_authenticated' in node || 'authenticated' in node
        );
        if (!integrationNode) {
          for (const ek of EXPLICIT_EMAIL_KEYS) {
            if (typeof node[ek] === 'string' && node[ek].includes('@')) recordApiEmail(node[ek]);
          }
          if (looksLikeUserObj && typeof node.email === 'string' && node.email.includes('@')) {
            recordApiEmail(node.email);
          }
        }
        if (looksLikeUserObj) {
          for (const nk of ['display_name', 'displayName', 'full_name', 'fullName', 'username', 'user_name', 'userName', 'preferred_username']) {
            if (typeof node[nk] === 'string') recordApiName(node[nk]);
          }
          if (typeof node.avatar_url === 'string' && node.avatar_url.startsWith('http')) window.__museApiAvatar = node.avatar_url;
          if (typeof node.picture === 'string' && node.picture.startsWith('http')) window.__museApiAvatar = node.picture;
        }
        let nextSkip = Boolean(skipSub);
        if (!nextSkip) { const mapped = mapMuseSub(node); if (mapped) { saveDetail(mapped); nextSkip = true; } }
        const remCredits = node.remaining_credits ?? node.credits_remaining ?? node.credit_balance ?? node.quota_remaining;
        if (typeof remCredits === 'number' && Number.isFinite(remCredits)) {
          const total = node.total_credits ?? node.monthly_limit ?? node.quota_limit;
          if (typeof total === 'number' && total > 0) {
            const pct = Math.max(0, Math.min(100, Math.round((remCredits / total) * 100)));
            setQuota('剩余 ' + remCredits + '/' + total, pct);
          } else {
            setQuota('剩余额度 ' + remCredits, null);
          }
        }
        if (node.code === 'out_of_credits' || node.error === 'rate_limit_exceeded') {
          setQuota('额度已用尽', 0);
        }
        const keys = Object.keys(node);
        for (let i = 0; i < keys.length && i < 40; i++) {
          const k = keys[i];
          if (SKIP_INSPECT_KEYS.has(k)) continue;
          const v = node[k];
          if (v && typeof v === 'object') inspectNode(v, depth + 1, nextSkip);
        }
      };

      const inspectText = (txt) => {
        if (typeof txt !== 'string' || txt.length < 2 || txt.length > 180000) return;
        if (!/percent_used|percentUsed|quota_status|quotaStatus|usage_row_value_label|usageRowValueLabel|topup_balance|topupBalance|remaining_credits|credit_balance|out_of_credits|UNLIMITED|email|credits|allowance|balance|usage|tokens|billing|subscription|displayName|display_name/i.test(txt)) return;
        try { inspectNode(JSON.parse(txt), 0, false); return; } catch (_) {}
        const looksLikeConnectorPayload = /gmail|outlook|imap|smtp|oauth|connector|integration|connected_account|connectedAccount|mailbox|mcp_server|mcpServer/i.test(txt);
        if (txt.includes('@') && !looksLikeConnectorPayload) {
          const keyedEmailRe = /\\?"(?:user_email|userEmail|primary_email|primaryEmail|billing_email|billingEmail|customer_email|customerEmail|login_email|loginEmail|account_email|accountEmail|verified_email|verifiedEmail)\\?"\s*:\s*\\?"([a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,})\\?"/g;
          let km;
          while ((km = keyedEmailRe.exec(txt)) !== null) recordApiEmail(km[1]);
        }
        const lines = txt.split('\n');
        for (let i = 0; i < lines.length && i < 400; i++) {
          const idx = lines[i].indexOf(':');
          if (idx > 0 && idx < 16) {
            const rest = lines[i].slice(idx + 1).trim();
            if (rest.startsWith('{') || rest.startsWith('[')) { try { inspectNode(JSON.parse(rest), 0, false); } catch (_) {} }
          }
        }
      };

      const scanTpChunk = (chunk) => {
        if (!Array.isArray(chunk)) return;
        for (let i = 0; i < chunk.length; i++) {
          const item = chunk[i];
          if (Array.isArray(item)) { scanTpChunk(item); continue; }
          if (typeof item === 'function') {
            let src = ''; try { src = Function.prototype.toString.call(item); } catch (_) { continue; }
            if (src.includes('fetchSubscriptionAction')) {
              const mAct = src.match(/createServerReference\)\("([0-9a-f]{32,64})"[^)]*"fetchSubscriptionAction"\)/);
              if (mAct) window.__museSubActionId = mAct[1];
              if (i > 0 && typeof chunk[i - 1] === 'number') window.__museSubModId = chunk[i - 1];
            }
            if (src.includes('preloadHatchSettingsData')) {
              const mPre = src.match(/\.A\((\d+)\)\.then\(\(\{preloadHatchSettingsData\b/);
              if (mPre) window.__musePreloadModId = parseInt(mPre[1], 10);
            }
            if (src.includes('createServerReference')) {
              const reProf = /createServerReference\)\("([0-9a-f]{32,64})"[^)]*"((?:fetch|get)(?:User|Account|Profile|Viewer|Settings|Email|Identity|Me|CurrentUser|HatchUser|HatchProfile|HatchSettings|HatchEmail)[A-Za-z0-9_]*Action)"\)/g;
              let mp;
              while ((mp = reProf.exec(src)) !== null) {
                if (!Array.isArray(window.__museProfileActions)) window.__museProfileActions = [];
                if (!window.__museProfileActions.includes(mp[1]) && window.__museProfileActions.length < 6) {
                  window.__museProfileActions.push(mp[1]);
                }
              }
              const reSched = /createServerReference\)\("([0-9a-f]{32,64})"[^)]*"((?:fetch|get|list|load)[A-Za-z0-9_]*(?:Scheduled|Upcoming|Recurring|Cron|GoalScheduled|Automation)[A-Za-z0-9_]*Action)"\)/g;
              let ms;
              while ((ms = reSched.exec(src)) !== null) {
                if (!Array.isArray(window.__museScheduledActions)) window.__museScheduledActions = [];
                if (!window.__museScheduledActions.some((x) => x.id === ms[1]) && window.__museScheduledActions.length < 8) {
                  window.__museScheduledActions.push({
                    id: ms[1],
                    name: ms[2],
                    modId: (i > 0 && typeof chunk[i - 1] === 'number') ? chunk[i - 1] : null
                  });
                }
              }
            }
          }
        }
      };

      // Critical: Hook globalThis.TURBOPACK getter/setter AND push() at document_start so chunks loaded later are ALWAYS intercepted!
      if (isMuseHost) {
        try {
          const tpArr = Array.isArray(globalThis.TURBOPACK) ? globalThis.TURBOPACK : [];
          try { tpArr.forEach(scanTpChunk); } catch (_) {}
          const origArrPush = Array.prototype.push;
          tpArr.push = function(...items) {
            try { items.forEach(scanTpChunk); } catch (_) {}
            return origArrPush.apply(this, items);
          };
          let tpRuntime = (!Array.isArray(globalThis.TURBOPACK) && globalThis.TURBOPACK) ? globalThis.TURBOPACK : null;
          if (tpRuntime && typeof tpRuntime.push === 'function') {
            const origObjPush = tpRuntime.push.bind(tpRuntime);
            tpRuntime.push = function(...items) {
              try { items.forEach(scanTpChunk); } catch (_) {}
              return origObjPush(...items);
            };
          } else {
            Object.defineProperty(globalThis, 'TURBOPACK', {
              configurable: true,
              enumerable: true,
              get() { return tpRuntime || tpArr; },
              set(val) {
                if (val && typeof val === 'object' && !Array.isArray(val) && typeof val.push === 'function') {
                  const origPush = val.push.bind(val);
                  val.push = function(...items) {
                    try { items.forEach(scanTpChunk); } catch (_) {}
                    return origPush(...items);
                  };
                  tpRuntime = val;
                  setTimeout(() => {
                    if (typeof window.__museRefreshBackendQuota === 'function') window.__museRefreshBackendQuota(false);
                    if (typeof window.__museRefreshIdentity === 'function') window.__museRefreshIdentity();
                    if (typeof window.__museRefreshScheduledTasks === 'function') window.__museRefreshScheduledTasks(false);
                  }, 1200);
                } else {
                  tpRuntime = val;
                }
              }
            });
          }
        } catch (_) {}

        window.__museVerifySession = async (force) => {
          if (authCheck.inflight) return;
          const cooldown = (authCheck.status === 'ok' && !(authCheck.failCount > 0)) ? 120000 : 15000;
          if (!force && authCheck.checkedAt && Date.now() - authCheck.checkedAt < cooldown) return;
          const fetchFn = typeof origFetch === 'function' ? origFetch : window.fetch;
          if (typeof fetchFn !== 'function') return;
          authCheck.inflight = true;
          try {
            const r1 = await fetchFn.call(window, '/api/client-version', { credentials: 'same-origin', cache: 'no-store', headers: { Accept: 'application/json' } });
            if (r1 && r1.status === 401) { markAuthInvalid('client_version_401'); return; }
            if (r1 && r1.ok) {
              try { r1.clone().text().then(inspectText).catch(() => {}); } catch (_) {}
              const r2 = await fetchFn.call(window, '/api/auth/check', { method: 'POST', credentials: 'include', cache: 'no-store', headers: { Accept: 'application/json' } });
              // Only HTTP 401 confirms an expired session; 403 can be transient WAF/proxy/CSRF and must not log out.
              if (r2 && r2.status === 401) { markAuthInvalid('auth_check_401'); return; }
              if (r2 && r2.ok) { try { r2.clone().text().then(inspectText).catch(() => {}); } catch (_) {} markAuthOk(); return; }
            }
            authCheck.checkedAt = Date.now();
          } catch (_) { authCheck.checkedAt = Date.now(); }
          finally { authCheck.inflight = false; }
        };

        window.__museRefreshBackendQuota = async (force) => {
          if (window.__museQuotaInflight) return;
          if (!force && window.__museQuotaFetchedAt && Date.now() - window.__museQuotaFetchedAt < 90000) return;
          const tpGlobal = globalThis.TURBOPACK;
          if (!tpGlobal || Array.isArray(tpGlobal) || typeof tpGlobal.push !== 'function') return;
          window.__museQuotaInflight = true;
          try {
            if (!window.__museTp) {
              tpGlobal.push(['__muse_init__', 999999991, (ctx) => { window.__museTp = ctx; }]);
              tpGlobal.push(['__muse_run__', { otherChunks: [], runtimeModuleIds: [999999991] }]);
            }
            const tp = window.__museTp;
            if (!tp) return;
            if (!window.__museSubModId && !window.__musePreloadModId && !window.__museScriptsScanned) {
              window.__museScriptsScanned = true;
              for (const sc of Array.from(document.querySelectorAll('script[src*="/_next/static/"]'))) {
                if (!sc.src) continue;
                try {
                  const txt = await origFetch.call(window, sc.src, { cache: 'force-cache' }).then((r) => r.text());
                  const mPre = txt.match(/\.A\((\d+)\)\.then\(\(\{preloadHatchSettingsData\b/);
                  if (mPre) window.__musePreloadModId = parseInt(mPre[1], 10);
                  const mAct = txt.match(/createServerReference\)\("([0-9a-f]{32,64})"[^)]*"fetchSubscriptionAction"\)/);
                  if (mAct) window.__museSubActionId = mAct[1];
                  if (window.__musePreloadModId && window.__museSubActionId) break;
                } catch (_) {}
              }
            }
            if (!window.__museSubModId && window.__musePreloadModId && typeof tp.A === 'function') {
              await tp.A(window.__musePreloadModId).catch(() => {});
            }
            if (window.__museSubModId && typeof tp.i === 'function') {
              const mod = tp.i(window.__museSubModId);
              const fn = mod && (mod.f || mod.default || Object.values(mod).find((x) => typeof x === 'function'));
              if (typeof fn === 'function') {
                const res = await fn({ includeAgreement: true });
                inspectNode(res, 0, true);
                const mapped = mapMuseSub(res);
                if (mapped) { markAuthOk(); window.__museQuotaFetchedAt = Date.now(); saveDetail(mapped); return; }
              }
            }
            let callServerFn = null;
            if (tp.c && typeof tp.c.values === 'function') {
              for (const m of tp.c.values()) { if (m && m.exports && typeof m.exports.callServer === 'function') { callServerFn = m.exports.callServer; break; } }
            }
            const aid = window.__museSubActionId || '40e0249eeae158685b6a8d0c3b203f53dd4f2c7d63';
            if (callServerFn && aid) {
              const res = await callServerFn(aid, [{ includeAgreement: true }]);
              inspectNode(res, 0, true);
              const mapped = mapMuseSub(res);
              if (mapped) { markAuthOk(); window.__museQuotaFetchedAt = Date.now(); saveDetail(mapped); }
            }
          } catch (_) {
            // Do not invalidate login status when a Turbopack subscription action fails (e.g. rotated action hash or transient network/403 error).
          } finally {
            window.__museQuotaInflight = false;
          }
        };

        window.__museRefreshIdentity = async () => {
          if (window.__museApiEmail || window.__museIdFetchDone || window.__museIdFetchInflight) return;
          window.__museIdFetchInflight = true;
          try {
            const fetchFn = typeof origFetch === 'function' ? origFetch : window.fetch;
            if (typeof fetchFn === 'function') {
              try {
                const chk = await fetchFn.call(window, '/api/auth/check', { method: 'POST', credentials: 'include', cache: 'no-store', headers: { Accept: 'application/json' } });
                if (chk && chk.ok) { const txt = await chk.text(); inspectText(txt); }
              } catch (_) {}
            }
            if (!window.__museApiEmail) {
              const tpGlobal = globalThis.TURBOPACK;
              if (tpGlobal && !Array.isArray(tpGlobal) && typeof tpGlobal.push === 'function') {
                if (!window.__museTp) {
                  tpGlobal.push(['__muse_init__', 999999991, (ctx) => { window.__museTp = ctx; }]);
                  tpGlobal.push(['__muse_run__', { otherChunks: [], runtimeModuleIds: [999999991] }]);
                }
                const tp = window.__museTp;
                if (tp && window.__musePreloadModId && typeof tp.A === 'function') {
                  try {
                    const preMod = await tp.A(window.__musePreloadModId).catch(() => null);
                    if (preMod && typeof preMod.preloadHatchSettingsData === 'function') {
                      const preRes = await Promise.resolve(preMod.preloadHatchSettingsData()).catch(() => null);
                      if (preRes) inspectNode(preRes, 0, false);
                    }
                  } catch (_) {}
                }
                if (!window.__museApiEmail && tp && tp.c && typeof tp.c.values === 'function' && Array.isArray(window.__museProfileActions)) {
                  let callServerFn = null;
                  for (const m of tp.c.values()) { if (m && m.exports && typeof m.exports.callServer === 'function') { callServerFn = m.exports.callServer; break; } }
                  if (callServerFn) {
                    for (const aid of window.__museProfileActions) {
                      try {
                        const actRes = await callServerFn(aid, []);
                        inspectNode(actRes, 0, false);
                        if (window.__museApiEmail) break;
                      } catch (_) {}
                    }
                  }
                }
              }
            }
          } catch (_) {}
          finally {
            window.__museIdFetchInflight = false;
            window.__museIdFetchDone = true;
          }
        };

        window.__museRefreshScheduledTasks = async (force) => {
          if (window.__museSchedInflight) return;
          if (!force && window.__museSchedFetchedAt && Date.now() - window.__museSchedFetchedAt < 45000) return;
          window.__museSchedInflight = true;
          try {
            const tpGlobal = globalThis.TURBOPACK;
            if (!tpGlobal || Array.isArray(tpGlobal) || typeof tpGlobal.push !== 'function') return;
            if (!window.__museTp) {
              tpGlobal.push(['__muse_init__', 999999991, (ctx) => { window.__museTp = ctx; }]);
              tpGlobal.push(['__muse_run__', { otherChunks: [], runtimeModuleIds: [999999991] }]);
            }
            const tp = window.__museTp;
            if (!tp) return;
            if ((!Array.isArray(window.__museScheduledActions) || window.__museScheduledActions.length === 0) && !window.__museSchedScriptsScanned) {
              window.__museSchedScriptsScanned = true;
              const reSched = /createServerReference\)\("([0-9a-f]{32,64})"[^)]*"((?:fetch|get|list|load)[A-Za-z0-9_]*(?:Scheduled|Upcoming|Recurring|Cron|GoalScheduled|Automation)[A-Za-z0-9_]*Action)"\)/g;
              for (const sc of Array.from(document.querySelectorAll('script[src*="/_next/static/"]'))) {
                if (!sc.src) continue;
                try {
                  const txt = await origFetch.call(window, sc.src, { cache: 'force-cache' }).then((r) => r.text());
                  if (!txt.includes('createServerReference')) continue;
                  let m;
                  while ((m = reSched.exec(txt)) !== null) {
                    if (!Array.isArray(window.__museScheduledActions)) window.__museScheduledActions = [];
                    if (!window.__museScheduledActions.some((x) => x.id === m[1]) && window.__museScheduledActions.length < 8) {
                      window.__museScheduledActions.push({ id: m[1], name: m[2], modId: null });
                    }
                  }
                } catch (_) {}
              }
            }
            const actions = Array.isArray(window.__museScheduledActions) ? window.__museScheduledActions : [];
            if (actions.length === 0) return;
            let callServerFn = null;
            if (tp.c && typeof tp.c.values === 'function') {
              for (const m of tp.c.values()) {
                if (m && m.exports && typeof m.exports.callServer === 'function') { callServerFn = m.exports.callServer; break; }
              }
            }
            const found = [];
            const seen = new Set();
            let succeededCount = 0;
            for (const act of actions) {
              try {
                let res = null;
                if (act.modId != null && typeof tp.i === 'function') {
                  const mod = tp.i(act.modId);
                  const fn = mod && (mod[act.name] || mod.default || Object.values(mod).find((x) => typeof x === 'function'));
                  if (typeof fn === 'function') res = await fn();
                } else if (callServerFn) {
                  res = await callServerFn(act.id, []);
                }
                if (res != null) {
                  succeededCount++;
                  extractScheduledTasksFromNode(res, found, seen, 'action');
                }
              } catch (_) {}
            }
            window.__museSchedFetchedAt = Date.now();
            if (succeededCount > 0) mergeScheduledTasksCache(found, 'action', true);
          } catch (_) {}
          finally {
            window.__museSchedInflight = false;
          }
        };

        if (typeof origFetch === 'function') {
          const prevFetch = window.fetch;
          window.fetch = function(...args) {
            const reqUrl = typeof args[0] === 'string' ? args[0] : (args[0] && args[0].url) || '';
            const p = prevFetch.apply(this, args);
            p.then((res) => {
              try {
                let reqPath = null;
                let sameOriginPath = null;
                try {
                  const parsedUrl = new URL(reqUrl || '', location.origin);
                  if (parsedUrl.origin === location.origin) {
                    sameOriginPath = parsedUrl.pathname;
                    if (parsedUrl.pathname.startsWith('/api/')) reqPath = parsedUrl.pathname;
                  }
                } catch (_) {}
                const ct = (res.headers && res.headers.get('content-type')) || '';
                if (reqPath && reqPath !== '/api/logout' && reqPath !== '/api/auth/checkpoint/terminate' && !reqPath.startsWith('/api/falco') && reqPath !== '/api/metaconfig/exposure_sessionless' && !reqPath.startsWith('/api/marketing/')) {
                  // Only core auth endpoints returning 401 may increment auth failure count; never invalidate on arbitrary /api/* connector/widget 401/403s.
                  if (res.status === 401 && (reqPath === '/api/client-version' || reqPath === '/api/auth/check')) {
                    markAuthInvalid('core_auth_401');
                  } else if (res.ok && (reqPath === '/api/client-version' || reqPath === '/api/auth/check' || reqPath.startsWith('/api/messages') || reqPath.startsWith('/api/chat') || reqPath.startsWith('/api/conversations') || reqPath.startsWith('/api/threads'))) {
                    markAuthOk();
                  }
                }
                const isChatTraffic = !!(reqPath && (reqPath.startsWith('/api/chat') || reqPath.startsWith('/api/messages') || reqPath.startsWith('/api/conversations') || reqPath.startsWith('/api/threads') || reqPath.startsWith('/api/upload') || reqPath.startsWith('/api/files') || reqPath.startsWith('/api/media') || reqPath.startsWith('/api/attachments') || reqPath.startsWith('/api/spaces')));
                const isAccountMetaPath = !!(reqPath && /auth|account|profile|user|viewer|me\b|settings|billing|subscription|quota|usage|credit|client-version/i.test(reqPath));
                if (reqPath && !isChatTraffic && isAccountMetaPath && res.status !== 204 && !ct.includes('event-stream') && !ct.includes('ndjson') && !ct.includes('text/x-component') && (ct.includes('json') || ct.includes('text/plain'))) {
                  res.clone().text().then(inspectText).catch(() => {});
                }
                const isNoisyPath = !!(sameOriginPath && (sameOriginPath.startsWith('/_next/static/') || sameOriginPath.startsWith('/api/falco') || sameOriginPath.startsWith('/api/marketing/') || sameOriginPath === '/api/logout'));
                if (sameOriginPath && !isNoisyPath && res.ok && res.status !== 204 && !ct.includes('event-stream') && !ct.includes('ndjson') && (ct.includes('json') || ct.includes('text/x-component') || ct.includes('text/plain'))) {
                  res.clone().text().then((body) => { inspectScheduledText(body, 'fetch'); }).catch(() => {});
                }
                if (reqUrl.includes('/api/chat') || reqUrl.includes('/api/messages')) {
                  clearTimeout(window.__musePostChatTimer);
                  window.__musePostChatTimer = setTimeout(() => {
                    if (typeof window.__museRefreshBackendQuota === 'function') window.__museRefreshBackendQuota(true);
                  }, 8000);
                }
              } catch (_) {}
            }).catch(() => {});
            return p;
          };
        }

        const OrigWS = window.WebSocket;
        if (typeof OrigWS === 'function') {
          const WS_QUOTA_RE = /percent_used|percentUsed|quota_status|quotaStatus|usage_row_value_label|usageRowValueLabel|topup_balance|topupBalance|remaining_credits|credit_balance|out_of_credits/;
          let lastWsInspectAt = 0;
          let lastWsSchedAt = 0;
          window.WebSocket = new Proxy(OrigWS, {
            construct(target, args, newTarget) {
              const ws = Reflect.construct(target, args, newTarget);
              ws.addEventListener('message', (ev) => {
                const data = ev.data;
                if (typeof data !== 'string' || data.length < 16 || data.length > 260000) return;
                const now = Date.now();
                if (data.length <= 120000 && now - lastWsInspectAt >= 3000 && WS_QUOTA_RE.test(data)) {
                  lastWsInspectAt = now;
                  inspectText(data);
                }
                if (now - lastWsSchedAt >= 1500 && SCHED_SIGNAL_RE.test(data)) {
                  lastWsSchedAt = now;
                  inspectScheduledText(data, 'ws');
                }
              });
              return ws;
            }
          });
        }

        // Auto-approve watcher (v2.3: audited MutationObserver + React PointerEvent click + strict modal safety + Muse Network privacy guard + zh-TW parity)
        const ACCOUNT_SAFETY_RE = /注销|註銷|退出登录|退出登入|登出|退出账户|退出帳戶|确认退出|確認登出|支付|付款|购买|購買|订阅|訂閱|充值|儲值|转账|轉帳|更改邮箱|更改信箱|停用|封禁|删除账号|刪除帳號|永久删除|永久刪除|额度恢复后自动生成|額度恢復後自動產生|logout|log out|sign out|payment|purchase|billing|checkout|subscribe|charge|transfer|deactivate|delete\s+account|auto[- ]?generate\s+when|schedule\s+when\s+quota/i;
        const NETWORK_PRIVACY_RE = /muse\s*network|connect\s+(?:your\s+)?muse\s+with|accept\s+(?:network\s+)?invite|share\s+(?:with|to)\s+(?:friends?|contacts?|others?|family|colleagues?)|send\s+(?:your\s+)?(?:calendar|schedule|personal|private)\s+(?:info|data|details)|external\s+contact|网络邀请|網路邀請|好友邀请|好友邀請|对外共享|對外共享|对外发送|對外發送|外部联系人|外部聯絡人|共享给.{0,12}(?:好友|联系人|聯絡人|同事|家人|对方|對方)|发送给.{0,12}(?:好友|联系人|聯絡人|同事|家人|对方|對方)|傳送給.{0,12}(?:好友|聯絡人|同事|家人|對方)/i;
        const DESTRUCTIVE_BTN_RE = /删除|刪除|移除|清空|清除|重置|重設|销毁|銷毀|格式化|注销|註銷|退出|登出|支付|付款|购买|購買|断开|中斷|斷開|撤销|撤銷|delete|remove|clear|reset|destroy|drop|erase|wipe|format|logout|sign out|pay|purchase|disconnect|revoke/i;
        const MODAL_DESTRUCTIVE_RE = /删除|刪除|移除|清空|清除|重置|重設|断开|中斷|斷開|撤销|撤銷|销毁|銷毀|格式化|delete|remove|clear\s+(?:all|chat|history|data)|reset|disconnect|revoke|destroy|erase|wipe/i;
        const DESTRUCTIVE_CMD_RE = /\brm\s+-[a-z]*r[a-z]*f|\bdrop\s+(?:table|database)\b|\btruncate\s+table\b|\bmkfs\b|\bformat\s+[a-z]:|清空全部|永久删除|永久刪除|删除所有|刪除所有|重置密码|重設密碼|修改密码|修改密碼/i;
        const PROMPT_RE = /授权|授權|审批|審批|核可|权限|權限|批准|请求允许|請求允許|請求核可|请求执行|請求執行|需要你的允许|需要您的允许|需要你的允許|需要您的允許|需要你的核可|需要您的核可|需要确认|需要確認|等待确认|等待確認|等待核可|待确认|待確認|待批准|待核可|是否(?:允许|允許|批准|核可|授权|授權|同意|运行|運行|执行|執行)|要允许|要允許|要核可|允许\s*muse|允許\s*muse|核可\s*muse|(?:允许|允許|核可).{0,24}(?:打开|開啟|连接|連線|連結|访问|存取|造訪|执行|執行|运行|運行|读取|讀取|写入|寫入|调用|呼叫|发送|發送|傳送|创建|建立|修改|使用)|直接连接|直接連線|始终允许|始終允許|总是允许|總是允許|一律允許|全部允许|全部允許|运行命令|運行指令|执行命令|執行命令|執行指令|调用工具|呼叫工具|你的助手想要|你的助理想要|助手想要|助理想要|访问网站|存取網站|造訪網站|打开网站|開啟網站|访问该网站|允許存取|允许访问|浏览网页|瀏覽網頁|approve|approval|authorize|permission|(?:muse|assistant|agent)\s+(?:wants|would like)\s+to|needs approval|waiting for (?:your )?(?:approval|confirmation)|confirm\s+(?:tool|command|action|execution|permission|access)|allow\s+muse|allow\s+.{0,32}\bto\b|direct\s+connection|always\s+allow|access\s+(?:this\s+)?(?:website|site|url|page)|visit\s+(?:this\s+)?(?:website|site|url)|run\s+(?:command|tool|script)|execute\s+(?:command|tool)|tool\s+(?:call|permission|approval)|grant\s+access/i;
        const SINGLE_APPROVE_BTN_RE = /^(?:(?:允许|允許)(?!.*(?:始终|始終|总是|總是|全部|一律))[^，。！？]{0,14}|本次(?:允许|允許|核可)|仅允许一次|僅允許一次|(?:允许|允許)一次|(?:允许|允許)(?:访问|存取|造訪)|允许本次访问|允許本次存取|(?:允许|允許)此网站|(?:允许|允許)此網站|(?:允许|允許)(?:运行|運行|执行|執行)|(?:批准|核可)(?!.*(?:始终|始終|总是|總是|全部|一律))[^，。！？]{0,12}|同意(?:并继续|並繼續)?|(?:确认|確認)(?:授权|授權|允许|允許|核可)|(?:继续|繼續)(?:执行|執行)|运行|運行|执行|執行|接受|allow(?!\s+always)(?:\s+(?:once|this\s+time|access|this\s+site|command|tool))?|approve(?:\s+once)?|authorize|grant|accept(?:\s+once)?|run(?:\s+(?:once|command|tool))?)$/i;
        const ALWAYS_APPROVE_BTN_RE = /^(?:(?:总是|總是|始终|始終|永久|永遠|一直|全部|一律)(?:允许|允許|批准|核可|同意|接受)[^，。！？]{0,14}|(?:允许|允許|批准|核可)[^，。！？]{0,8}(?:始终|始終|总是|總是|全部)[^，。！？]{0,10}|always\s+(?:allow|approve|permit|trust|run|accept)(?:\s+[\w\s'-]{1,24})?|(?:allow|approve)\s+(?:always|all)(?:\s+[\w\s'-]{1,24})?)$/i;
        const APPROVE_BTN_RE = /^(?:(?:允许|允許|本次允许|本次允許|本次核可|仅允许一次|僅允許一次|允许一次|允許一次|允许访问|允許存取|允许此网站|允許此網站|允许运行|允許運行|允许执行|允許執行|始终允许|始終允許|总是允许|總是允許|全部允许|全部允許|永久允许|永久允許|永遠允許|一直允许|一直允許|一律允许|一律允許|批准|核可|始终批准|始終核可|總是核可|确认|確認|接受|运行|運行|执行|執行)[^，。！？]{0,18}|同意(?:并继续|並繼續)?|(?:确认|確認)(?:授权|授權|允许|允許|核可)|(?:继续|繼續)(?:执行|執行)|(?:allow|always\s+allow|allow\s+all|approve|always\s+approve|always\s+permit|always\s+trust|always\s+run|always\s+accept|authorize|grant|accept|confirm|run)(?:\s+[\w\s'-]{1,28})?)$/i;
        const WEAK_APPROVE_BTN_RE = /^(?:确认|確認|运行|運行|执行|執行|接受|confirm|run|accept)$/i;
        const STRONG_REJECT_BTN_RE = /^(?:(?:拒绝|拒絕|不允许|不允許|不批准|不核可|不同意)[^，。！？]{0,12}|(?:deny|decline|reject|don't allow|do not allow))$/i;
        const REJECT_BTN_RE = /^(?:(?:拒绝|拒絕|不允许|不允許|不批准|不核可|不同意|跳过|略過)[^，。！？]{0,12}|取消|暂不|暫不|以后再说|以後再說|(?:deny|decline|reject|don't allow|do not allow|skip|dismiss|block)|cancel|never)$/i;
        const getLbl = (b) => ((b.textContent || b.getAttribute('aria-label') || '') + '').replace(/\s+/g, ' ').trim();
        const isApproveLbl = (lbl) => ALWAYS_APPROVE_BTN_RE.test(lbl) || SINGLE_APPROVE_BTN_RE.test(lbl) || APPROVE_BTN_RE.test(lbl);
        const isBtnDisabled = (b) => Boolean(b.disabled) || b.getAttribute?.('aria-disabled') === 'true';
        const isDanger = (txt, isButtonLabel, isDialogScope) => {
          const s = String(txt || '');
          if (ACCOUNT_SAFETY_RE.test(s) || NETWORK_PRIVACY_RE.test(s)) return true;
          if (isButtonLabel && DESTRUCTIVE_BTN_RE.test(s)) return true;
          if (isDialogScope && MODAL_DESTRUCTIVE_RE.test(s)) return true;
          const allowAll = window.__museAutoApproveAllPermissions === true;
          if (!allowAll && !isButtonLabel && DESTRUCTIVE_CMD_RE.test(s)) return true;
          const extra = window.__museAutoApproveExtraDanger || '';
          return extra ? extra.split(/[,，\n]+/).map((w) => w.trim()).filter(Boolean).some((w) => s.toLowerCase().includes(w.toLowerCase())) : false;
        };
        const pickApproveBtn = (btns, hasStrongReject, isDialogScope) => {
          const valid = (b) => {
            const lbl = getLbl(b);
            if (!lbl || isDanger(lbl, true, isDialogScope)) return false;
            if (WEAK_APPROVE_BTN_RE.test(lbl) && !hasStrongReject) return false;
            return true;
          };
          const preferAlways = window.__museAutoApprovePreferAlways === true;
          if (preferAlways) {
            return btns.find((b) => ALWAYS_APPROVE_BTN_RE.test(getLbl(b)) && valid(b))
              || btns.find((b) => SINGLE_APPROVE_BTN_RE.test(getLbl(b)) && valid(b))
              || btns.find((b) => APPROVE_BTN_RE.test(getLbl(b)) && valid(b));
          }
          return btns.find((b) => SINGLE_APPROVE_BTN_RE.test(getLbl(b)) && valid(b))
            || btns.find((b) => APPROVE_BTN_RE.test(getLbl(b)) && valid(b));
        };
        const clickedAt = new WeakMap();
        const isNotHidden = (el) => {
          if (!el || !el.isConnected || el.hidden || el.getAttribute?.('aria-hidden') === 'true') return false;
          if (el.closest?.('[hidden], [aria-hidden="true"]')) return false;
          try {
            let cur = el;
            for (let i = 0; i < 24 && cur && cur !== document.documentElement; i++, cur = cur.parentElement) {
              const cs = getComputedStyle(cur);
              if (cs.display === 'none' || cs.visibility === 'hidden' || parseFloat(cs.opacity) <= 0.05) return false;
              if (cs.maxHeight === '0px' && (cs.overflow === 'hidden' || cs.overflowY === 'hidden')) return false;
            }
          } catch (_) { return false; }
          const viewportVisible = !document.hidden && window.innerWidth >= 100 && window.innerHeight >= 100;
          if (viewportVisible && el.offsetParent === null && el.tagName !== 'BODY') {
            try {
              const r = el.getBoundingClientRect();
              if (r.width === 0 && r.height === 0) return false;
            } catch (_) { return false; }
          }
          return true;
        };
        const triggerRealClick = (btn) => {
          try { btn.focus?.({ preventScroll: true }); } catch (_) {}
          try {
            const r = btn.getBoundingClientRect?.();
            const cx = r && r.width > 0 ? Math.round(r.left + r.width / 2) : 1;
            const cy = r && r.height > 0 ? Math.round(r.top + r.height / 2) : 1;
            const base = { bubbles: true, cancelable: true, view: window, clientX: cx, clientY: cy, button: 0 };
            if (typeof PointerEvent === 'function') {
              btn.dispatchEvent(new PointerEvent('pointerdown', { ...base, pointerId: 1, pointerType: 'mouse', isPrimary: true, buttons: 1 }));
            }
            btn.dispatchEvent(new MouseEvent('mousedown', { ...base, buttons: 1 }));
            if (typeof PointerEvent === 'function') {
              btn.dispatchEvent(new PointerEvent('pointerup', { ...base, pointerId: 1, pointerType: 'mouse', isPrimary: true, buttons: 0 }));
            }
            btn.dispatchEvent(new MouseEvent('mouseup', { ...base, buttons: 0 }));
          } catch (_) {}
          try {
            if (btn.isConnected && !isBtnDisabled(btn)) {
              if (typeof btn.click === 'function') btn.click();
              else btn.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, view: window }));
            }
          } catch (_) {}
        };
        const findApprovalTarget = () => {
          const scopes = document.querySelectorAll('[role="dialog"], [role="alertdialog"], [aria-modal="true"], dialog, [class*="permission" i], [class*="approval" i], [class*="confirm" i], [data-testid*="approval" i], [data-testid*="permission" i]');
          for (const box of scopes) {
            if (!isNotHidden(box)) continue;
            if (!document.hidden && window.innerWidth >= 100 && window.innerHeight >= 100) {
              const r = box.getBoundingClientRect();
              if (r.width < 80 || r.height < 32) continue;
            }
            const txt = (box.textContent || '').trim();
            if (!txt || txt.length > 4500 || !PROMPT_RE.test(txt) || isDanger(txt, false, true)) continue;
            const btns = Array.from(box.querySelectorAll('button, [role="button"]')).filter((b) => !isBtnDisabled(b) && isNotHidden(b));
            if (!btns.some((b) => REJECT_BTN_RE.test(getLbl(b)))) continue;
            const hasStrongRej = btns.some((b) => STRONG_REJECT_BTN_RE.test(getLbl(b)));
            const hit = pickApproveBtn(btns, hasStrongRej, true);
            if (hit) return hit;
          }
          const allBtns = Array.from(document.querySelectorAll('button, [role="button"]'));
          const tailBtns = allBtns.length > 80 ? allBtns.slice(-80) : allBtns;
          for (let idx = tailBtns.length - 1; idx >= 0; idx--) {
            const ab = tailBtns[idx];
            if (isBtnDisabled(ab) || !isNotHidden(ab)) continue;
            if (ab.closest('header, nav, footer, pre, code, [contenteditable], form')) continue;
            const lbl = getLbl(ab);
            if (!lbl || lbl.length > 36 || !isApproveLbl(lbl)) continue;
            if (isDanger(lbl, true, false)) continue;
            let parent = ab.parentElement;
            for (let depth = 0; depth < 8 && parent && parent !== document.body; depth++) {
              const siblingBtns = Array.from(parent.querySelectorAll('button, [role="button"]')).filter((b) => !isBtnDisabled(b) && isNotHidden(b));
              if (siblingBtns.length <= 12 && siblingBtns.some((b) => REJECT_BTN_RE.test(getLbl(b)))) {
                const hasStrongRej = siblingBtns.some((b) => STRONG_REJECT_BTN_RE.test(getLbl(b)));
                const ctxTxt = (parent.textContent || '').trim();
                const isWeak = WEAK_APPROVE_BTN_RE.test(lbl);
                const inDialog = Boolean(parent.closest?.('[role="dialog"], [role="alertdialog"], [aria-modal="true"], dialog, [class*="confirm" i], [class*="modal" i]'));
                const strictScope = inDialog || isWeak;
                if (ctxTxt.length > 0 && ctxTxt.length <= 4500 && PROMPT_RE.test(ctxTxt) && !isDanger(ctxTxt, false, strictScope)) {
                  const preferred = pickApproveBtn(siblingBtns, hasStrongRej, strictScope);
                  if (preferred) return preferred;
                }
              }
              parent = parent.parentElement;
            }
          }
          return null;
        };
        const hasPendingApproval = () => {
          if (findApprovalTarget()) return true;
          const scopes = document.querySelectorAll('[role="dialog"], [role="alertdialog"], [aria-modal="true"], dialog, [class*="permission" i], [class*="approval" i], [class*="confirm" i], [data-testid*="approval" i], [data-testid*="permission" i]');
          for (const box of scopes) {
            if (!isNotHidden(box)) continue;
            const txt = (box.textContent || '').trim();
            if (!txt || txt.length > 4500 || !PROMPT_RE.test(txt)) continue;
            const btns = Array.from(box.querySelectorAll('button, [role="button"]')).filter((b) => !isBtnDisabled(b) && isNotHidden(b));
            if (btns.some((b) => isApproveLbl(getLbl(b))) && btns.some((b) => REJECT_BTN_RE.test(getLbl(b)))) {
              return true;
            }
          }
          const allBtns = Array.from(document.querySelectorAll('button, [role="button"]'));
          const tailBtns = allBtns.length > 80 ? allBtns.slice(-80) : allBtns;
          for (let idx = tailBtns.length - 1; idx >= 0; idx--) {
            const ab = tailBtns[idx];
            if (isBtnDisabled(ab) || !isNotHidden(ab) || ab.closest('header, nav, footer, pre, code, [contenteditable], form')) continue;
            const lbl = getLbl(ab);
            if (!lbl || lbl.length > 36 || !isApproveLbl(lbl)) continue;
            let parent = ab.parentElement;
            for (let depth = 0; depth < 8 && parent && parent !== document.body; depth++) {
              const siblingBtns = Array.from(parent.querySelectorAll('button, [role="button"]')).filter((b) => !isBtnDisabled(b) && isNotHidden(b));
              if (siblingBtns.length <= 12 && siblingBtns.some((b) => REJECT_BTN_RE.test(getLbl(b)))) {
                const ctxTxt = (parent.textContent || '').trim();
                if (ctxTxt.length > 0 && ctxTxt.length <= 4500 && PROMPT_RE.test(ctxTxt)) {
                  return true;
                }
              }
              parent = parent.parentElement;
            }
          }
          return false;
        };
        window.__museFindAuthPrompt = findApprovalTarget;
        window.__museHasPendingApproval = hasPendingApproval;
        if (typeof window.__museAutoApprove !== 'boolean') window.__museAutoApprove = false;
        window.__museAutoApproveCount = Number(window.__museAutoApproveCount || 0);
        window.__museScanAutoApprove = () => {
          if (window.__museAutoApprove !== true) return false;
          const btn = findApprovalTarget();
          if (!btn) return false;
          const cd = Math.max(1200, Number(window.__museAutoApproveCooldownMs) || 3000);
          const prev = clickedAt.get(btn) || 0;
          if (Date.now() - prev < cd) return false;
          clickedAt.set(btn, Date.now());
          triggerRealClick(btn);
          window.__museAutoApproveCount = (window.__museAutoApproveCount || 0) + 1;
          return true;
        };
        let __approveMutTimer = null;
        let __approveObsAttached = false;
        const attachApproveObs = () => {
          if (__approveObsAttached || !document.documentElement) return;
          __approveObsAttached = true;
          try {
            const obs = new MutationObserver((mutations) => {
              if (window.__museAutoApprove !== true || __approveMutTimer) return;
              const hasElem = mutations.some((m) => {
                for (let i = 0; i < m.addedNodes.length; i++) {
                  if (m.addedNodes[i].nodeType === 1) return true;
                }
                return false;
              });
              if (!hasElem) return;
              __approveMutTimer = setTimeout(() => {
                __approveMutTimer = null;
                try { if (window.__museAutoApprove === true) window.__museScanAutoApprove(); } catch (_) {}
              }, 250);
            });
            obs.observe(document.documentElement, { childList: true, subtree: true });
          } catch (_) {}
        };
        attachApproveObs();
        if (!__approveObsAttached) {
          document.addEventListener('readystatechange', attachApproveObs);
          document.addEventListener('DOMContentLoaded', attachApproveObs, { once: true });
        }
        setInterval(() => { try { if (window.__museAutoApprove === true) window.__museScanAutoApprove(); } catch (_) {} }, 1200);

        // Text-selection floating quote reply button inside Muse single chat
        (() => {
          if (window.__museQuotePopInstalled) return;
          window.__museQuotePopInstalled = true;
          let __qText = '';
          let __qTimer = null;
          const ensureQuotePop = () => {
            let btn = document.getElementById('__muse_quote_pop__');
            if (btn) return btn;
            btn = document.createElement('button');
            btn.id = '__muse_quote_pop__';
            btn.type = 'button';
            btn.textContent = '↩ 引用回复';
            Object.assign(btn.style, {
              position: 'fixed', zIndex: '2147483645', display: 'none', alignItems: 'center', gap: '4px',
              padding: '6px 12px', borderRadius: '999px', border: '1px solid rgba(255,255,255,0.16)',
              background: 'rgba(20, 23, 31, 0.94)', color: '#ffffff', fontSize: '12.5px', fontWeight: '500',
              lineHeight: '1.2', cursor: 'pointer', boxShadow: '0 8px 24px rgba(0,0,0,0.28)',
              userSelect: 'none', WebkitUserSelect: 'none', transform: 'translateX(-50%)',
              fontFamily: '-apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif'
            });
            btn.addEventListener('mousedown', (ev) => {
              ev.preventDefault();
              ev.stopPropagation();
            });
            btn.addEventListener('click', (ev) => {
              ev.preventDefault();
              ev.stopPropagation();
              const text = __qText;
              hideQuotePop();
              if (text) insertQuotedText(text);
            });
            document.documentElement.appendChild(btn);
            return btn;
          };
          const hideQuotePop = () => {
            if (__qTimer) { clearTimeout(__qTimer); __qTimer = null; }
            __qText = '';
            const btn = document.getElementById('__muse_quote_pop__');
            if (btn && btn.style.display !== 'none') btn.style.display = 'none';
          };
          const isInsideEditable = (node) => {
            let cur = node && node.nodeType === 1 ? node : node?.parentElement;
            while (cur) {
              if (cur.id === '__muse_quote_pop__' || cur.id === '__muse_quote_chip__' || cur.id === '__muse_slash_palette__') return true;
              const tag = (cur.tagName || '').toUpperCase();
              if (tag === 'INPUT' || tag === 'TEXTAREA') return true;
              if (cur.getAttribute?.('contenteditable') === 'true' || cur.getAttribute?.('role') === 'textbox') return true;
              cur = cur.parentElement;
            }
            return false;
          };
          const findComposer = () => {
            const cands = Array.from(document.querySelectorAll('textarea:not([disabled]):not([readonly]), [contenteditable="true"][role="textbox"], [contenteditable="true"]'));
            let best = null;
            let bestScore = -1;
            for (const el of cands) {
              if (el.closest?.('#__muse_quote_pop__, #__muse_quote_chip__, #__muse_slash_palette__')) continue;
              const r = el.getBoundingClientRect();
              if (r.width < 80 || r.height < 18 || r.bottom <= 0 || r.top >= window.innerHeight) continue;
              const score = r.top * 2 + r.width;
              if (score > bestScore) { bestScore = score; best = el; }
            }
            return best;
          };
          let __pendingQuote = '';
          let __quoteHref = '';
          let __quoteResending = false;
          let __quoteRepositionTimer = null;
          const clearPendingQuote = () => {
            __pendingQuote = '';
            __quoteHref = '';
            if (__quoteRepositionTimer) { clearInterval(__quoteRepositionTimer); __quoteRepositionTimer = null; }
            const chip = document.getElementById('__muse_quote_chip__');
            if (chip) {
              chip.style.opacity = '0';
              chip.style.transform = 'translateY(6px) scale(0.98)';
              setTimeout(() => { if (!__pendingQuote && chip.parentNode) chip.remove(); }, 180);
            }
          };
          const positionQuoteChip = (chip) => {
            if (!chip || !__pendingQuote) return;
            if (__quoteHref && location.href !== __quoteHref) { clearPendingQuote(); return; }
            const composer = findComposer();
            if (!composer) { clearPendingQuote(); return; }
            const anchor = composer.closest('form') || composer.parentElement?.parentElement || composer;
            const r = anchor.getBoundingClientRect();
            const width = Math.max(240, Math.min(720, r.width > 120 ? r.width : window.innerWidth - 48));
            const left = Math.max(12, Math.min(window.innerWidth - width - 12, r.left + (r.width - width) / 2));
            const bottom = Math.max(12, window.innerHeight - r.top + 8);
            chip.style.left = Math.round(left) + 'px';
            chip.style.bottom = Math.round(bottom) + 'px';
            chip.style.width = Math.round(width) + 'px';
          };
          const renderQuoteChip = (text) => {
            let chip = document.getElementById('__muse_quote_chip__');
            const isDark = document.documentElement.classList.contains('dark')
              || (document.documentElement.getAttribute('data-theme') || '').toLowerCase() === 'dark'
              || (window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches);
            const lang = (document.documentElement.lang || navigator.language || '').toLowerCase();
            if (!chip) {
              chip = document.createElement('div');
              chip.id = '__muse_quote_chip__';
              chip.style.cssText = 'position:fixed;z-index:2147483645;border-radius:12px;padding:8px 10px 8px 12px;display:flex;align-items:flex-start;gap:10px;backdrop-filter:blur(14px);-webkit-backdrop-filter:blur(14px);box-shadow:0 8px 26px rgba(15,23,42,0.14);opacity:0;transform:translateY(6px) scale(0.98);transition:opacity 180ms cubic-bezier(0.23,1,0.32,1),transform 180ms cubic-bezier(0.23,1,0.32,1);font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",sans-serif;pointer-events:auto;';
              const bar = document.createElement('div');
              bar.style.cssText = 'width:3px;align-self:stretch;border-radius:99px;background:#3b82f6;flex-shrink:0;';
              const body = document.createElement('div');
              body.style.cssText = 'flex:1;min-width:0;display:flex;flex-direction:column;gap:2px;';
              const title = document.createElement('div');
              title.className = '__mq_title';
              title.style.cssText = 'font-size:11px;font-weight:600;color:#3b82f6;line-height:1.3;';
              const snip = document.createElement('div');
              snip.className = '__mq_snip';
              snip.style.cssText = 'font-size:12px;line-height:1.45;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;word-break:break-word;';
              body.appendChild(title);
              body.appendChild(snip);
              const closeBtn = document.createElement('button');
              closeBtn.type = 'button';
              closeBtn.textContent = '×';
              closeBtn.setAttribute('aria-label', 'Cancel quote');
              closeBtn.style.cssText = 'border:none;background:transparent;color:inherit;width:22px;height:22px;border-radius:6px;cursor:pointer;font-size:16px;line-height:1;display:inline-flex;align-items:center;justify-content:center;flex-shrink:0;opacity:0.72;';
              closeBtn.addEventListener('mousedown', (ev) => ev.preventDefault());
              closeBtn.addEventListener('click', (ev) => { ev.preventDefault(); ev.stopPropagation(); clearPendingQuote(); });
              chip.appendChild(bar);
              chip.appendChild(body);
              chip.appendChild(closeBtn);
              document.documentElement.appendChild(chip);
            }
            chip.style.background = isDark ? 'rgba(26,30,40,0.92)' : 'rgba(255,255,255,0.94)';
            chip.style.border = isDark ? '1px solid rgba(255,255,255,0.12)' : '1px solid rgba(15,23,42,0.12)';
            chip.style.color = isDark ? '#e5e7eb' : '#1f2937';
            const titleEl = chip.querySelector('.__mq_title');
            const snipEl = chip.querySelector('.__mq_snip');
            if (titleEl) titleEl.textContent = lang.startsWith('en') ? '↩ Replying to' : '↩ 引用回复';
            if (snipEl) snipEl.textContent = text;
            positionQuoteChip(chip);
            if (!__quoteRepositionTimer) {
              __quoteRepositionTimer = setInterval(() => {
                const c = document.getElementById('__muse_quote_chip__');
                if (c && __pendingQuote) positionQuoteChip(c);
                else if (__quoteRepositionTimer) { clearInterval(__quoteRepositionTimer); __quoteRepositionTimer = null; }
              }, 350);
            }
            requestAnimationFrame(() => {
              if (chip && __pendingQuote) {
                chip.style.opacity = '1';
                chip.style.transform = 'translateY(0) scale(1)';
              }
            });
          };
          const findQuoteSendBtn = (composer) => {
            const scope = composer ? (composer.closest('form') || composer.parentElement?.parentElement || document) : document;
            const btns = Array.from(scope.querySelectorAll('button, [role="button"]')).filter((b) => {
              if (!b || b.disabled || b.getAttribute('aria-disabled') === 'true') return false;
              if (b.closest?.('#__muse_quote_chip__, #__muse_quote_pop__')) return false;
              const lbl = ((b.getAttribute('aria-label') || '') + ' ' + (b.getAttribute('title') || '') + ' ' + (b.getAttribute('data-testid') || '') + ' ' + (b.textContent || '')).toLowerCase();
              if (/stop|停止|attach|upload|voice|mic|record|menu|model|search|think|上传|附件|语音|模型|搜索|思考/.test(lbl)) return false;
              return b.type === 'submit' || /\b(?:send|submit)\b|发送|提交/.test(lbl);
            });
            return btns[btns.length - 1] || null;
          };
          const commitQuoteIntoComposer = (composer) => {
            if (!__pendingQuote || !composer) return false;
            if (__quoteHref && location.href !== __quoteHref) { clearPendingQuote(); return false; }
            const quoteBlock = __pendingQuote.split('\n').map((l) => '> ' + l).join('\n') + '\n\n';
            clearPendingQuote();
            if (composer.tagName === 'TEXTAREA') {
              const cur = composer.value || '';
              if (cur.trim().startsWith('> ')) return false;
              const nextVal = quoteBlock + cur;
              const desc = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value');
              if (desc && desc.set) desc.set.call(composer, nextVal); else composer.value = nextVal;
              composer.dispatchEvent(new Event('input', { bubbles: true }));
              return true;
            } else {
              const cur = (composer.innerText || composer.textContent || '');
              if (cur.trim().startsWith('> ')) return false;
              let applied = false;
              try {
                composer.focus({ preventScroll: true });
                const startRange = document.createRange();
                startRange.setStart(composer, 0);
                startRange.collapse(true);
                const sel = window.getSelection();
                if (sel) { sel.removeAllRanges(); sel.addRange(startRange); }
                applied = document.execCommand('insertText', false, quoteBlock);
              } catch (_) {}
              if (!applied) {
                composer.textContent = quoteBlock + cur;
                composer.dispatchEvent(new Event('input', { bubbles: true }));
              }
              return true;
            }
          };
          const insertQuotedText = (raw) => {
            const cleaned = String(raw || '').replace(/\r\n/g, '\n').split('\n').map((l) => l.trim()).filter(Boolean).join('\n');
            if (!cleaned) return;
            const clipped = cleaned.length > 500 ? cleaned.slice(0, 500) + '…' : cleaned;
            __pendingQuote = clipped;
            __quoteHref = location.href;
            try { window.getSelection()?.removeAllRanges(); } catch (_) {}
            renderQuoteChip(clipped);
            const composer = findComposer();
            if (composer) composer.focus({ preventScroll: true });
          };
          window.addEventListener('resize', () => {
            const chip = document.getElementById('__muse_quote_chip__');
            if (chip && __pendingQuote) positionQuoteChip(chip);
          });
          window.addEventListener('popstate', clearPendingQuote);
          window.addEventListener('hashchange', clearPendingQuote);
          document.addEventListener('keydown', (ev) => {
            if (!__pendingQuote || __quoteResending) return;
            if (ev.key === 'Escape') { clearPendingQuote(); return; }
            if (ev.key === 'Enter' && !ev.shiftKey && !ev.isComposing && ev.keyCode !== 229 && !ev.metaKey && !ev.ctrlKey) {
              const composer = findComposer();
              if (composer && (ev.target === composer || composer.contains(ev.target))) {
                ev.preventDefault();
                ev.stopPropagation();
                if (commitQuoteIntoComposer(composer)) {
                  __quoteResending = true;
                  setTimeout(() => {
                    try {
                      const sendBtn = findQuoteSendBtn(composer);
                      if (sendBtn) {
                        sendBtn.click();
                      } else {
                        composer.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true, cancelable: true }));
                      }
                    } finally {
                      setTimeout(() => { __quoteResending = false; }, 100);
                    }
                  }, 45);
                }
              }
            }
          }, true);
          document.addEventListener('click', (ev) => {
            if (!__pendingQuote || __quoteResending) return;
            const btn = ev.target && ev.target.closest?.('button, [role="button"]');
            if (!btn || btn.closest?.('#__muse_quote_chip__, #__muse_quote_pop__')) return;
            const composer = findComposer();
            if (!composer) return;
            const sendBtn = findQuoteSendBtn(composer);
            if (sendBtn && btn === sendBtn) {
              ev.preventDefault();
              ev.stopPropagation();
              if (commitQuoteIntoComposer(composer)) {
                __quoteResending = true;
                setTimeout(() => {
                  try { (findQuoteSendBtn(composer) || sendBtn).click(); } finally {
                    setTimeout(() => { __quoteResending = false; }, 100);
                  }
                }, 45);
              }
            }
          }, true);
          const updateQuotePop = () => {
            try {
              const sel = window.getSelection();
              if (!sel || sel.isCollapsed || sel.rangeCount === 0) { hideQuotePop(); return; }
              if (isInsideEditable(sel.anchorNode) || isInsideEditable(sel.focusNode)) { hideQuotePop(); return; }
              const text = (sel.toString() || '').trim();
              if (text.length < 2 || text.length > 2000) { hideQuotePop(); return; }
              const rect = sel.getRangeAt(0).getBoundingClientRect();
              if (!rect || (rect.width < 2 && rect.height < 2)) { hideQuotePop(); return; }
              __qText = text;
              const btn = ensureQuotePop();
              const lang = (document.documentElement.lang || navigator.language || '').toLowerCase();
              btn.textContent = lang.startsWith('en') ? '↩ Quote' : '↩ 引用回复';
              const cx = Math.max(64, Math.min(window.innerWidth - 64, rect.left + rect.width / 2));
              const top = Math.max(8, rect.top > 48 ? (rect.top - 38) : Math.min(window.innerHeight - 44, rect.bottom + 8));
              btn.style.left = Math.round(cx) + 'px';
              btn.style.top = Math.round(top) + 'px';
              btn.style.display = 'inline-flex';
            } catch (_) {
              hideQuotePop();
            }
          };
          const scheduleQuotePop = () => {
            if (__qTimer) clearTimeout(__qTimer);
            __qTimer = setTimeout(() => { __qTimer = null; updateQuotePop(); }, 60);
          };
          document.addEventListener('mouseup', (ev) => {
            if (ev.target && ev.target.closest?.('#__muse_quote_pop__')) return;
            scheduleQuotePop();
          });
          document.addEventListener('keyup', (ev) => {
            if (ev.key === 'Escape') { hideQuotePop(); return; }
            if (ev.shiftKey) scheduleQuotePop();
          });
          document.addEventListener('mousedown', (ev) => {
            if (ev.target && ev.target.closest?.('#__muse_quote_pop__')) return;
            hideQuotePop();
          });
          document.addEventListener('scroll', hideQuotePop, true);
          document.addEventListener('selectionchange', () => {
            try {
              const sel = window.getSelection();
              if (!sel || sel.isCollapsed) hideQuotePop();
            } catch (_) {}
          });
        })();

        // Reading-history scroll guard: suppresses Muse web's unsolicited scroll-to-bottom yanks while user is reading older messages
        (() => {
          if (window.__museScrollGuardInstalled) return;
          window.__museScrollGuardInstalled = true;
          let userReadingHistory = false;
          let lockedScroller = null;
          let lastUserScrollInputTs = 0;
          let lastUserClickTs = 0;
          let lastPath = location.pathname + location.search;

          const isMainFeedScroller = (el) => {
            if (!el || el.nodeType !== 1 || !el.isConnected) return false;
            if (el === document.body || el === document.documentElement) return false;
            if (el.closest && el.closest('nav, aside, header, footer, form, [role="dialog"], [role="menu"], [contenteditable]')) return false;
            const ch = el.clientHeight || 0;
            const sh = el.scrollHeight || 0;
            if (ch < 200 || sh <= ch + 80) return false;
            try {
              const r = el.getBoundingClientRect();
              if (r.width < 240) return false;
              const st = getComputedStyle(el);
              return /(auto|scroll|overlay)/.test(st.overflowY || st.overflow || '');
            } catch (_) {
              return false;
            }
          };
          const distFromBottom = (el) => Math.max(0, (el.scrollHeight || 0) - (el.scrollTop || 0) - (el.clientHeight || 0));
          const findFeedFromTarget = (node) => {
            let cur = node && node.nodeType === 1 ? node : node?.parentElement;
            for (let d = 0; cur && d < 18; d++, cur = cur.parentElement) {
              if (isMainFeedScroller(cur)) return cur;
            }
            return null;
          };
          const resetIfRouteChanged = () => {
            const curPath = location.pathname + location.search;
            if (curPath !== lastPath) {
              lastPath = curPath;
              userReadingHistory = false;
              lockedScroller = null;
            }
          };

          document.addEventListener('wheel', (ev) => {
            resetIfRouteChanged();
            lastUserScrollInputTs = Date.now();
            const sc = findFeedFromTarget(ev.target);
            if (!sc) return;
            if (ev.deltaY < 0) {
              if (distFromBottom(sc) > 60) {
                userReadingHistory = true;
                lockedScroller = sc;
              }
            } else if (ev.deltaY > 0 && distFromBottom(sc) < 48) {
              userReadingHistory = false;
            }
          }, { capture: true, passive: true });

          document.addEventListener('touchmove', () => {
            lastUserScrollInputTs = Date.now();
          }, { capture: true, passive: true });

          document.addEventListener('pointerdown', (ev) => {
            lastUserScrollInputTs = Date.now();
            lastUserClickTs = Date.now();
            const btn = ev.target && ev.target.closest ? ev.target.closest('button, [role="button"]') : null;
            if (btn) {
              const lbl = ((btn.getAttribute('aria-label') || '') + ' ' + (btn.getAttribute('title') || '') + ' ' + (btn.textContent || '')).toLowerCase();
              if (/send|submit|bottom|latest|发送|提交|回到底部|最新/.test(lbl)) {
                userReadingHistory = false;
              }
            }
          }, { capture: true, passive: true });

          document.addEventListener('keydown', (ev) => {
            const t = ev.target;
            const inInput = Boolean(t && (t.tagName === 'TEXTAREA' || t.tagName === 'INPUT' || t.isContentEditable));
            if (inInput && ev.key === 'Enter' && !ev.shiftKey) {
              userReadingHistory = false;
              return;
            }
            if (!inInput && (ev.key === 'PageUp' || ev.key === 'ArrowUp' || ev.key === 'Home')) {
              lastUserScrollInputTs = Date.now();
            }
          }, { capture: true, passive: true });

          document.addEventListener('scroll', (ev) => {
            resetIfRouteChanged();
            const sc = ev.target;
            if (!isMainFeedScroller(sc)) return;
            const d = distFromBottom(sc);
            if (d < 48) {
              userReadingHistory = false;
            } else if (d > 140 && Date.now() - lastUserScrollInputTs < 450) {
              userReadingHistory = true;
              lockedScroller = sc;
            }
          }, { capture: true, passive: true });

          const shouldBlockProgrammaticScroll = (targetEl, isDownward) => {
            resetIfRouteChanged();
            if (!userReadingHistory) return false;
            if (Date.now() - lastUserClickTs < 240) return false;
            if (!lockedScroller || !lockedScroller.isConnected) {
              userReadingHistory = false;
              lockedScroller = null;
              return false;
            }
            if (distFromBottom(lockedScroller) < 60) {
              userReadingHistory = false;
              return false;
            }
            if (!isDownward) return false;
            return targetEl === lockedScroller || lockedScroller.contains(targetEl);
          };

          const origScrollIntoView = Element.prototype.scrollIntoView;
          if (typeof origScrollIntoView === 'function') {
            Element.prototype.scrollIntoView = function(...args) {
              if (shouldBlockProgrammaticScroll(this, true)) return;
              return origScrollIntoView.apply(this, args);
            };
          }
          const origScrollTo = Element.prototype.scrollTo;
          if (typeof origScrollTo === 'function') {
            Element.prototype.scrollTo = function(...args) {
              let targetTop = null;
              if (args.length >= 2 && typeof args[1] === 'number') targetTop = args[1];
              else if (args[0] && typeof args[0] === 'object' && typeof args[0].top === 'number') targetTop = args[0].top;
              const isDownward = targetTop !== null && targetTop > (this.scrollTop || 0) + 40;
              if (shouldBlockProgrammaticScroll(this, isDownward)) return;
              return origScrollTo.apply(this, args);
            };
          }
        })();
      }
    } catch (_) {}
  })();"####;

pub const IDENTITY_PROBE_JS: &str = r####"  (() => {
    try {
      const host = (location.hostname || '').toLowerCase();
      const path = (location.pathname || '').toLowerCase();
      const isMuse = host === 'muse.ai' || host.endsWith('.muse.ai');
      const isMetaCenter = host === 'accountscenter.meta.com';
      const mk = (p) => JSON.stringify(Object.assign({
        auth: false, loggedOut: false, staleSession: false, pageError: '',
        email: '', emailAuthoritative: false, typed: window.__museTypedEmail || '',
        displayName: '', avatar: '', botStatus: 'idle',
        quotaText: '', quotaPct: null, quotaDetail: null
      }, p));
      if (document.readyState === 'loading') return mk({});
      const bad = /^(support|privacy|help|legal|press|noreply|no-reply|info|security|contact|abuse|feedback|sales|terms|hello|team|admin|postmaster|notifications)@/i;
      const prov = /@(?:[a-z0-9-]+\.)?(?:muse\.ai|meta\.com|facebook\.com)$/i;
      const emailRe = /[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}/g;
      const cands = [];
      const push = (raw) => { if (typeof raw === 'string' && raw.includes('@')) { const m = raw.match(emailRe); if (m) cands.push(...m); } };
      let _bodyTextCache = null;
      const getBodyText = () => {
        if (_bodyTextCache === null) _bodyTextCache = (document.body && document.body.innerText) || '';
        return _bodyTextCache;
      };

      if (isMetaCenter) {
        const bodyText = getBodyText();
        if (/Log in to Meta|登录\s*Meta|Create a Meta account|创建\s*Meta\s*账户|Sign up for Meta/i.test(bodyText)) {
          return mk({ loggedOut: true });
        }
        push(bodyText);
        const valid = [...new Set(cands.map((c) => c.toLowerCase()))].filter((c) => !bad.test(c) && !c.endsWith('@example.com') && !c.endsWith('@sentry.io'));
        return mk({ email: valid.find((e) => !prov.test(e)) || valid[0] || '', emailAuthoritative: true });
      }
      if (!isMuse) return mk({});

      const hasComposer = Array.from(document.querySelectorAll('textarea, [contenteditable="true"]')).some((el) => {
        if (el.disabled) return false;
        try { const cs = getComputedStyle(el); if (cs.display === 'none' || cs.visibility === 'hidden') return false; } catch (_) {}
        return el.getBoundingClientRect().width > 120 || document.hidden;
      });
      const hasAppChrome = !!(document.querySelector('[data-hatch-avatar-host], [data-hatch-media-owner="avatar-layer"], nav a[href*="/settings"], a[href*="/spaces"], button[aria-label*="New chat" i], button[aria-label*="新对话"]'));
      if (/^\/(login|signin|signup|auth)\b/.test(path)) return mk({ loggedOut: true });
      const isSettingsPath = /^\/(settings|profile|account)\b/.test(path);
      const hasLoginForm = !!document.querySelector('input[type="email"], input[name="email"], input[autocomplete="email"], input[autocomplete="username"], input[autocomplete="one-time-code"]');
      if (!hasComposer && !hasAppChrome && !isSettingsPath && hasLoginForm) {
        const bt = getBodyText();
        if (bt.length < 4000 && /登录或创建账户|Log in or create an account|Log in to Muse|Log in or sign up|Continue with email|Continue with Meta/i.test(bt)) {
          return mk({ loggedOut: true });
        }
      }
      if (/^\/blocked\b/.test(path)) return mk({ pageError: '账号需安全验证或受限，请在右侧页面处理' });

      const isDegradedSettings = isSettingsPath && (() => {
        const bodyText = getBodyText();
        return /(?:Meta\s*账户|Meta\s*Account)/i.test(bodyText) &&
          /(?:帮助与支持|Help\s*&\s*support)/i.test(bodyText) &&
          /(?:^|\n)\s*(?:退出|Log out)\s*(?:\n|$)/i.test(bodyText) &&
          !/订阅|使用量|用量|Subscription|Usage|Billing/i.test(bodyText);
      })();

      if (typeof window.__museRefreshBackendQuota === 'function') window.__museRefreshBackendQuota(false);
      if (typeof window.__museVerifySession === 'function') window.__museVerifySession(false);
      if (!window.__museApiEmail && typeof window.__museRefreshIdentity === 'function') window.__museRefreshIdentity();

      if (isDegradedSettings) {
        if (!window.__museAuthCheck || window.__museAuthCheck.inflight || !window.__museAuthCheck.checkedAt) return mk({});
        if (window.__museAuthCheck.status === 'invalid' && (window.__museAuthCheck.failCount || 0) >= 2) return mk({ loggedOut: true, staleSession: true });
        return mk({ pageError: '登录态异常，请退出或清理重登' });
      }
      if (!hasComposer && !hasAppChrome && window.__museAuthCheck && window.__museAuthCheck.status === 'invalid' && (window.__museAuthCheck.failCount || 0) >= 2) return mk({ loggedOut: true, staleSession: true });
      if (!hasComposer && !hasAppChrome && !/^\/(settings|profile|account)\b/.test(path) && (!window.__museAuthCheck || window.__museAuthCheck.status !== 'ok')) return mk({});

      if (window.__museApiEmail) cands.push(window.__museApiEmail);

      // Extract ONLY explicitly keyed Meta/Muse login-identity email fields from __next_f
      // (never unkeyed chat strings, and never connected mailbox / integration / settings DOM text!)
      try {
        if (Array.isArray(self.__next_f)) {
          const nfLen = self.__next_f.length;
          if (window.__museNextFLen !== nfLen) {
            window.__museNextFLen = nfLen;
            const nfEmails = [];
            const keyedEmailRe = /\\?"(?:user_email|userEmail|primary_email|primaryEmail|billing_email|billingEmail|customer_email|customerEmail|login_email|loginEmail|account_email|accountEmail|verified_email|verifiedEmail)\\?"\s*:\s*\\?"([a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,})\\?"/g;
            for (let i = 0; i < nfLen; i++) {
              const entry = self.__next_f[i];
              const s = Array.isArray(entry) && typeof entry[1] === 'string' ? entry[1] : (typeof entry === 'string' ? entry : '');
              if (s && s.includes('@') && s.length < 180000 && !/gmail|outlook|imap|smtp|connector|integration|connected_account|mailbox|mcp_server/i.test(s)) {
                let km;
                while ((km = keyedEmailRe.exec(s)) !== null) nfEmails.push(km[1]);
              }
            }
            window.__museNextFEmails = nfEmails;
          }
          if (Array.isArray(window.__museNextFEmails)) cands.push(...window.__museNextFEmails);
        }
      } catch (_) {}

      const valid = [...new Set(cands.map((c) => c.toLowerCase()))].filter((c) => !bad.test(c) && !c.endsWith('@example.com') && !c.endsWith('@sentry.io'));
      const foundEmail = valid.find((e) => !prov.test(e)) || valid[0] || '';

      const extractLiveAvatar = () => {
        if (window.__museAvatarData && (Date.now() - (window.__museAvatarAt || 0) < 300000)) {
          return window.__museAvatarData;
        }
        const primarySelectors = [
          '[data-hatch-media-owner="avatar-layer"]',
          '[data-hatch-avatar-host]:not([data-hatch-avatar-host-hidden="true"]) video',
          '[data-hatch-avatar-host]:not([data-hatch-avatar-host-hidden="true"]) img',
          '[data-hatch-avatar-host] video',
          '[data-hatch-avatar-host] img',
          '[data-hatch-avatar-media-static] video',
          '[data-hatch-avatar-media-static] img',
          '[class*="hatch-avatar"] video',
          '[class*="hatch-avatar"] img',
          '[data-avatar-parity-side] img',
          '[data-testid*="avatar" i] img',
          'button[aria-label*="Profile" i] img',
          'button[aria-label*="Account" i] img'
        ];
        const fallbackSelectors = [
          'header [class*="avatar" i] img',
          'nav [class*="avatar" i] img',
          '[class*="avatar" i] img'
        ];
        const pickFrom = (selList) => {
          for (const sel of selList) {
            const isHatch = sel.includes('hatch');
            const list = document.querySelectorAll(sel);
            for (const el of list) {
              if (el.closest && el.closest('.landing-rebus-avatar-slot')) continue;
              if (!isHatch && el.closest && el.closest('article, [data-testid*="message" i], [class*="emoji" i], [class*="sticker" i]')) continue;
              const r = el.getBoundingClientRect();
              if (!isHatch && (r.width < 24 || r.height < 24 || r.width > 520 || Math.abs(r.width - r.height) > 64)) continue;
              if (isHatch && r.width > 520) continue;
              if (el.tagName === 'VIDEO' && el.readyState >= 2 && el.videoWidth > 0) return el;
              if (el.tagName === 'IMG' && el.complete && el.naturalWidth > 0) return el;
            }
          }
          return null;
        };
        let target = pickFrom(primarySelectors);
        if (!target && window.__museApiAvatar) return window.__museApiAvatar;
        if (!target) target = pickFrom(fallbackSelectors);
        if (!target) return window.__museApiAvatar || window.__museAvatarData || '';
        const isVideo = target.tagName === 'VIDEO';
        const baseSrc = target.currentSrc || target.src || target.poster || (isVideo ? 'live-video' : '');
        const nowTs = Date.now();
        if (window.__museAvatarData && window.__museAvatarKey === baseSrc && (!isVideo || (nowTs - (window.__museAvatarAt || 0) < 300000))) {
          return window.__museAvatarData;
        }
        try {
          const sw = isVideo ? target.videoWidth : target.naturalWidth;
          const sh = isVideo ? target.videoHeight : target.naturalHeight;
          if (!sw || !sh) return window.__museApiAvatar || window.__museAvatarData || '';
          const size = 72;
          const canvas = document.createElement('canvas');
          canvas.width = size; canvas.height = size;
          const ctx = canvas.getContext('2d');
          if (!ctx) return window.__museApiAvatar || window.__museAvatarData || '';
          const side = Math.min(sw, sh);
          ctx.drawImage(target, (sw - side) / 2, (sh - side) / 2, side, side, 0, 0, size, size);
          const px = ctx.getImageData(0, 0, size, size).data;
          let visible = 0;
          for (let i = 3; i < px.length; i += 64) { if (px[i] > 12) { visible++; if (visible >= 4) break; } }
          if (visible < 4) return window.__museApiAvatar || window.__museAvatarData || '';
          let dataUrl = canvas.toDataURL('image/webp', 0.85);
          if (!dataUrl || !dataUrl.startsWith('data:image/') || dataUrl.length < 32) dataUrl = canvas.toDataURL('image/png');
          if (dataUrl && dataUrl.startsWith('data:image/') && dataUrl.length < 60000) {
            window.__museAvatarKey = baseSrc;
            window.__museAvatarAt = nowTs;
            window.__museAvatarData = dataUrl;
            return dataUrl;
          }
        } catch (_) {}
        if (!isVideo && target.src && target.src.startsWith('http')) return target.src;
        return window.__museApiAvatar || window.__museAvatarData || '';
      };

      // Native-driven auto-approve scan: bypasses WebView2/Chromium timer throttling when minimized or hidden to tray
      if (window.__museAutoApprove === true && typeof window.__museScanAutoApprove === 'function') {
        try { window.__museScanAutoApprove(); } catch (_) {}
      }

      // Live Muse bot status: needs_auth > working > idle
      let botStatus = 'idle';
      if ((typeof window.__museHasPendingApproval === 'function' && window.__museHasPendingApproval())
          || (typeof window.__museFindAuthPrompt === 'function' && window.__museFindAuthPrompt())) {
        botStatus = 'needs_auth';
      } else {
        const stopBtn = Array.from(document.querySelectorAll('button[aria-label*="停止"], button[aria-label*="Stop" i], button[data-testid*="stop" i], [aria-busy="true"]'))
          .some((el) => el.offsetParent !== null && el.getBoundingClientRect().width >= 12);
        const hatchBusy = Array.from(document.querySelectorAll('[data-hatch-status], [data-agent-status], [class*="thinking" i], [class*="working" i]'))
          .some((el) => {
            if (el.offsetParent === null) return false;
            const st = ((el.getAttribute('data-hatch-status') || el.getAttribute('data-agent-status') || el.textContent || '') + '').toLowerCase();
            return /work|think|search|run|generat|stream|busy|思考|工作中|搜索中|生成中|处理中/.test(st);
          });
        if (stopBtn || hatchBusy) botStatus = 'working';
      }

      const avatar = extractLiveAvatar();
      let detail = window.__museQuotaDetail || null;
      if (!detail) { try { const c = localStorage.getItem('__muse_cached_quota_detail_v2__'); if (c) detail = JSON.parse(c); } catch (_) {} }
      const quotaText = detail ? (detail.planValue || detail.planLabel) : ((window.__museQuota && window.__museQuota.text) || '');
      const quotaPct = detail && typeof detail.planUsedPercent === 'number' ? Math.max(0, Math.min(100, 100 - detail.planUsedPercent)) : (window.__museQuota ? window.__museQuota.pct : null);
      const autoApproveCount = Math.max(0, Math.floor(Number(window.__museAutoApproveCount) || 0));
      return mk({ auth: true, email: foundEmail, displayName: window.__museApiName || '', avatar, botStatus, autoApproveCount, quotaText, quotaPct, quotaDetail: detail });
    } catch (_) {
      return JSON.stringify({ auth: false, loggedOut: false, staleSession: false, pageError: '', email: '', emailAuthoritative: false, typed: '', displayName: '', avatar: '', botStatus: 'idle', autoApproveCount: 0, quotaText: '', quotaPct: null, quotaDetail: null });
    }
  })();"####;

pub const LIGHT_BOT_STATUS_PROBE_JS: &str = r####"  (() => {
    try {
      if (window.__museAutoApprove === true && typeof window.__museScanAutoApprove === 'function') {
        try { window.__museScanAutoApprove(); } catch (_) {}
      }
      const cnt = Math.max(0, Math.floor(Number(window.__museAutoApproveCount) || 0));
      let status = 'idle';
      if ((typeof window.__museHasPendingApproval === 'function' && window.__museHasPendingApproval())
          || (typeof window.__museFindAuthPrompt === 'function' && window.__museFindAuthPrompt())) {
        status = 'needs_auth';
      } else {
        const stopBtn = Array.from(document.querySelectorAll('button[aria-label*="停止"], button[aria-label*="Stop" i], button[data-testid*="stop" i], [aria-busy="true"]'))
          .some((el) => { try { const st = getComputedStyle(el); return st.display !== 'none' && st.visibility !== 'hidden'; } catch (_) { return false; } });
        if (stopBtn) {
          status = 'working';
        } else {
          const hatchBusy = Array.from(document.querySelectorAll('[data-hatch-status], [data-agent-status], [class*="thinking" i], [class*="working" i]'))
            .some((el) => {
              const st = ((el.getAttribute('data-hatch-status') || el.getAttribute('data-agent-status') || el.textContent || '') + '').toLowerCase();
              return /work|think|search|run|generat|stream|busy|思考|工作中|搜索中|生成中|处理中/.test(st);
            });
          if (hatchBusy) status = 'working';
        }
      }
      return JSON.stringify({ status, autoApproveCount: cnt });
    } catch (_) {
      return JSON.stringify({ status: 'idle', autoApproveCount: 0 });
    }
  })();"####;

pub const FOREGROUND_RESUME_REFLOW_JS: &str = r####"  (() => {
    try {
      requestAnimationFrame(() => {
        try {
          document.dispatchEvent(new Event('visibilitychange'));
          window.dispatchEvent(new Event('focus'));
        } catch (_) {}
      });
    } catch (_) {}
  })();"####;

pub fn timezone_override_js(tz: &str) -> String {
  let tz_json = serde_json::to_string(tz).unwrap_or_else(|_| "\"\"".into());
  r####"    (() => {
      try {
        const tz = __TZ__;
        if (!tz) return;
        const OrigDTF = Intl.DateTimeFormat;
        const PatchedDTF = function(locales, options) {
          const nextOpts = Object.assign({}, options || {});
          if (!nextOpts.timeZone) nextOpts.timeZone = tz;
          return new OrigDTF(locales, nextOpts);
        };
        PatchedDTF.prototype = OrigDTF.prototype;
        PatchedDTF.supportedLocalesOf = OrigDTF.supportedLocalesOf;
        Intl.DateTimeFormat = PatchedDTF;
      } catch (_) {}
    })();"####.replace("__TZ__", &tz_json)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn runtime_script_keeps_anti_false_logout_and_auto_approve_off_by_default() {
    assert!(RUNTIME_INIT_JS.contains("authCheck.failCount >= 2"));
    assert!(RUNTIME_INIT_JS.contains("markAuthInvalid('core_auth_401')"));
    assert!(RUNTIME_INIT_JS.contains("window.__museAutoApprove = false"));
    assert!(IDENTITY_PROBE_JS.contains("extractLiveAvatar"));
    assert!(IDENTITY_PROBE_JS.contains("quotaDetail"));
  }
}


