/* 灵动岛 · 岛本体（可复用）
 * 对外 API：
 *   Island.setIdle()
 *   Island.setWorking(text)
 *   Island.notify({ text, meta, duration })            duration 默认 6000
 *   Island.requestPermission({ title, detail, command, onDecision })
 *   Island.setScale(0.8 ~ 1.3) / Island.getScale()
 *   Island.onAsk(async (question) => answer)
 * 事件：宿主监听岛上的 'island:action'（detail = { action, ... }）处理「打开 Agent」等动作。
 */
(function () {
  'use strict';

  var shell = document.getElementById('island');
  var views = {};
  document.querySelectorAll('.view').forEach(function (v) { views[v.dataset.view] = v; });

  var els = {
    workingLabel: views.working.querySelector('.working-label'),
    idleStats: views.idle.querySelector('.idle-stats'),
    idleLabel: views.idle.querySelector('.idle-label'),
    idleTokens: views.idle.querySelector('.idle-tokens'),
    askInput: views.ask.querySelector('.ask-input'),
    askSend: views.ask.querySelector('.ask-send'),
    replyText: views.reply.querySelector('.card-body'),
    replyMeta: views.reply.querySelector('.card-meta'),
    replyBadge: views.reply.querySelector('.badge'),
    expandedText: views.expanded.querySelector('.card-body'),
    expandedMeta: views.expanded.querySelector('.card-meta'),
    expandedBadge: views.expanded.querySelector('.badge'),
    permTitle: views.permission.querySelector('.card-title'),
    permBadge: views.permission.querySelector('.badge'),
    permPreempt: views.permission.querySelector('.preempt'),
    permPreemptText: views.permission.querySelector('.preempt-text'),
    permDetail: views.permission.querySelector('.perm-detail'),
    permCommand: views.permission.querySelector('.perm-command'),
    btnCopy: views.expanded.querySelector('[data-action="copy"]'),
    btnOpen: views.expanded.querySelector('[data-action="open"]'),
    btnCollapse: views.expanded.querySelector('[data-action="collapse"]'),
    countdown: views.reply.querySelector('.countdown'),
    live: shell.querySelector('.sr-live'),
  };

  var state = 'idle';
  var current = null;      // { text, meta, duration }
  var queue = [];          // 待播回复
  var preempted = null;    // 被权限抢占的回复
  var permQueue = [];      // 排队中的权限请求
  var perm = null;         // 当前权限请求
  var askHandler = null;
  var countdownAnim = null;

  /* ---- 缩放 ---- */
  function clampScale(s) {
    s = Math.round(Number(s) * 20) / 20;
    return Math.min(1.3, Math.max(0.8, s));
  }
  function getScale() {
    var v = parseFloat(localStorage.getItem('island.scale'));
    return Number.isFinite(v) ? clampScale(v) : 1;
  }
  function setScale(s) {
    var v = clampScale(s);
    localStorage.setItem('island.scale', String(v));
    shell.style.setProperty('--island-scale', String(v));
  }

  /* ---- 状态与测量 ---- */
  function setState(next) {
    state = next;
    shell.dataset.state = next;
    Object.keys(views).forEach(function (name) { views[name].inert = name !== next; });
    // 内容都在切状态前就位，同步测一次即可；外部尺寸变化由 ResizeObserver 兜底
    measure();
  }

  // 同步测量：窗口隐藏时 rAF 会被 WebKit 挂起，延迟测量会让下次弹出沿用旧尺寸
  function scheduleMeasure() {
    measure();
  }
  function measure() {
    if (window.innerWidth === 0) return; // 零视口保护：最小化/隐藏时跳过
    var view = views[state];
    if (!view) return;
    var w = view.offsetWidth;
    var h = view.offsetHeight;
    shell.style.width = w + 'px';
    shell.style.height = h + 'px';
    var r = Math.min(h / 2, 12);
    shell.style.borderRadius = '0 0 ' + r + 'px ' + r + 'px';
  }
  Object.keys(views).forEach(function (name) {
    new ResizeObserver(scheduleMeasure).observe(views[name]);
  });

  /* ---- 回复 ---- */
  function isTruncated(el) { return el.scrollHeight > el.clientHeight + 1; }

  function showReply(item) {
    current = item;
    cancelCountdown();
    els.replyText.textContent = item.text;
    els.expandedText.textContent = item.text;
    els.replyMeta.textContent = item.meta;
    els.expandedMeta.textContent = item.meta;
    setState('reply');
    els.replyMeta.textContent = item.meta + (isTruncated(els.replyText) ? ' · 点击展开' : '');
    startCountdown(Math.max(400, Number(item.duration) || 6000));
    announce('新回复：' + item.text.slice(0, 60));
  }

  function notify(opts) {
    opts = opts || {};
    var text = String(opts.text == null ? '' : opts.text).trim();
    if (!text) return;
    var item = {
      text: text,
      meta: opts.meta ? String(opts.meta) : '刚刚',
      duration: Math.max(400, Number(opts.duration) || 6000),
    };
    if (state === 'permission' || state === 'reply' || state === 'expanded' || queue.length) {
      queue.push(item);
      updateBadges();
      return;
    }
    showReply(item);
  }

  function advanceAfterReply() {
    if (queue.length) {
      showReply(queue.shift());
      updateBadges();
    } else {
      setIdle();
    }
  }

  function expand() {
    if (state !== 'reply') return;
    cancelCountdown();
    setState('expanded');
  }
  function collapse() {
    if (state !== 'expanded') return;
    advanceAfterReply();
  }

  /* ---- 流式回复（宿主接入 Agent 流式输出） ---- */
  function showStream(opts) {
    opts = opts || {};
    cancelCountdown();
    current = { text: '', meta: opts.meta ? String(opts.meta) : '正在回答…', duration: 6000, streaming: true };
    els.replyText.textContent = '';
    els.expandedText.textContent = '';
    els.replyMeta.textContent = current.meta;
    els.expandedMeta.textContent = current.meta;
    setState('reply');
    announce('Agent 开始回答');
  }
  function appendStream(text) {
    if (!current || !current.streaming) return;
    current.text += String(text == null ? '' : text);
    if (state === 'reply' || state === 'expanded') {
      els.replyText.textContent = current.text;
      els.expandedText.textContent = current.text;
      els.replyMeta.textContent = '正在回答…' + (isTruncated(els.replyText) ? ' · 点击展开' : '');
      scheduleMeasure();
    }
  }
  function finishStream(opts) {
    opts = opts || {};
    if (!current || !current.streaming) return;
    current.streaming = false;
    current.meta = opts.meta ? String(opts.meta) : '刚刚';
    current.duration = Math.max(400, Number(opts.duration) || 6000);
    if (state === 'reply') {
      if (!current.text) current.text = '(无回复内容)';
      els.replyText.textContent = current.text;
      els.replyMeta.textContent = current.meta + (isTruncated(els.replyText) ? ' · 点击展开' : '');
      setState('reply');
      startCountdown(current.duration);
    } else if (state === 'expanded') {
      if (!current.text) current.text = '(无回复内容)';
      els.expandedText.textContent = current.text;
      els.expandedMeta.textContent = current.meta;
      setState('expanded'); // 展开态不自动收起
    } else if (state === 'permission' && preempted === current) {
      // 被权限卡抢占：恢复时同一对象带着完整文本与倒计时回来
    } else {
      // 期间已被收起/切走：按普通回复重新投递
      notify({ text: current.text || '(无回复内容)', meta: current.meta, duration: current.duration });
    }
  }

  /* ---- 倒计时（Web Animations，悬停暂停） ---- */
  function startCountdown(ms) {
    cancelCountdown();
    var bar = els.countdown.querySelector('i');
    var anim = bar.animate(
      [{ transform: 'scaleX(1)' }, { transform: 'scaleX(0)' }],
      { duration: ms, easing: 'linear', fill: 'forwards' }
    );
    anim.onfinish = function () {
      if (countdownAnim === anim && state === 'reply') advanceAfterReply();
    };
    countdownAnim = anim;
    if (shell.matches(':hover')) anim.pause();
  }
  function cancelCountdown() {
    if (countdownAnim) {
      countdownAnim.cancel();
      countdownAnim = null;
    }
  }
  shell.addEventListener('pointerenter', function () {
    if (state !== 'reply' || !countdownAnim) return;
    if (countdownAnim.playState === 'running') countdownAnim.pause();
  });
  shell.addEventListener('pointerleave', function () {
    if (state !== 'reply' || !countdownAnim) return;
    if (countdownAnim.playState === 'paused') countdownAnim.play();
  });

  /* ---- 权限 ---- */
  function requestPermission(opts) {
    opts = opts || {};
    var req = {
      title: opts.title ? String(opts.title) : '权限请求',
      detail: opts.detail ? String(opts.detail) : '',
      command: opts.command ? String(opts.command) : '',
      onDecision: typeof opts.onDecision === 'function' ? opts.onDecision : null,
    };
    if (state === 'permission' || permQueue.length) {
      permQueue.push(req);
      updateBadges();
      return;
    }
    preempted = current; // 记住被抢占的回复（可能为 null）
    showPermission(req);
  }

  function showPermission(req) {
    perm = req;
    els.permTitle.textContent = req.title;
    els.permDetail.textContent = req.detail;
    els.permCommand.hidden = !req.command;
    els.permCommand.textContent = req.command;
    els.permPreempt.hidden = !preempted;
    if (preempted) els.permPreemptText.textContent = preempted.text;
    cancelCountdown();
    updateBadges();
    setState('permission');
    announce('收到权限请求：' + req.title);
  }

  views.permission.addEventListener('click', function (e) {
    var btn = e.target.closest('button[data-decision]');
    if (!btn) return;
    var done = perm;
    perm = null;
    if (done && done.onDecision) {
      try { done.onDecision(btn.dataset.decision); } catch (err) { console.error(err); }
    }
    if (permQueue.length) {
      showPermission(permQueue.shift());
      return;
    }
    if (preempted) {
      var p = preempted;
      preempted = null;
      showReply(p);
    } else {
      setIdle();
    }
  });

  /* ---- 提问 ---- */
  function enterAsk() {
    if (state === 'ask') return;
    setState('ask');
    requestAnimationFrame(function () { els.askInput.focus(); });
  }

  els.askInput.addEventListener('input', function () {
    var has = els.askInput.value.trim().length > 0;
    els.askSend.disabled = !has;
    els.askSend.classList.toggle('has-text', has);
  });
  els.askInput.addEventListener('keydown', function (e) {
    if (e.key === 'Enter' && !e.isComposing && els.askInput.value.trim()) {
      e.preventDefault();
      send();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      setIdle(); // 草稿保留在输入框里
    }
  });

  async function send() {
    var q = els.askInput.value.trim();
    if (!q) return;
    els.askInput.value = '';
    els.askSend.disabled = true;
    els.askSend.classList.remove('has-text');
    if (!askHandler) {
      showReply({ text: '尚未接入 Agent。请由宿主调用 Island.onAsk(handler) 接入。', meta: '系统', duration: 5000 });
      return;
    }
    els.workingLabel.textContent = '正在回答…';
    setState('working');
    try {
      var answer = await askHandler(q);
      // 约定：返回 undefined 表示 onAsk 已自行流式展示，不重复播报
      if (answer !== undefined) showReply({ text: String(answer), meta: '刚刚' });
    } catch (err) {
      showReply({ text: '回答失败：' + (err && err.message ? err.message : err), meta: '系统', duration: 5000 });
    }
  }

  function onAsk(fn) { askHandler = typeof fn === 'function' ? fn : null; }

  /* ---- 复制 / 宿主动作 ---- */
  function flashButton(btn, label) {
    var old = btn.textContent;
    btn.textContent = label;
    setTimeout(function () { btn.textContent = old; }, 1200);
  }
  els.btnCopy.addEventListener('click', async function () {
    var text = current ? current.text : '';
    try {
      await navigator.clipboard.writeText(text);
      flashButton(els.btnCopy, '已复制');
    } catch (err) {
      flashButton(els.btnCopy, '复制失败');
    }
  });
  els.btnOpen.addEventListener('click', function () { emit('open-agent'); });
  els.btnCollapse.addEventListener('click', collapse);
  function emit(action) {
    shell.dispatchEvent(new CustomEvent('island:action', { detail: { action: action } }));
  }

  /* ---- 视图点击 ---- */
  views.idle.addEventListener('click', enterAsk);
  views.reply.addEventListener('click', expand);
  views.expanded.addEventListener('click', function (e) {
    if (!e.target.closest('button')) collapse();
  });

  /* ---- 公共行为 ---- */
  function setWorking(text) {
    els.workingLabel.textContent = text ? String(text) : '正在回答…';
    setState('working');
  }
  /* ---- 空闲统计（真实 credits 用量，日/周/月自动轮播） ---- */
  var STAT_FIELDS = [['今日', 'today'], ['7天', 'week'], ['30天', 'month']];
  var statsData = null;
  var statsIdx = 0;
  var statsTimer = 0;
  function fmtCredits(n) {
    n = Number(n) || 0;
    if (n >= 1000) return (n / 1000).toFixed(1).replace(/\.0$/, '') + 'K';
    if (n >= 100) return String(Math.round(n));
    return (Math.round(n * 10) / 10).toFixed(1).replace(/\.0$/, '');
  }
  function renderStat() {
    var f = STAT_FIELDS[statsIdx];
    if (statsData && statsData.loggedIn === false) {
      els.idleLabel.textContent = 'Qoder';
      els.idleTokens.textContent = '未登录';
      return;
    }
    els.idleLabel.textContent = f[0];
    els.idleTokens.textContent = fmtCredits(statsData ? statsData[f[1]] : 0);
  }
  function setIdleStats(s) {
    statsData = s || {};
    renderStat();
    els.idleStats.hidden = false;
    scheduleMeasure();
    if (!statsTimer) {
      statsTimer = setInterval(function () {
        statsIdx = (statsIdx + 1) % STAT_FIELDS.length;
        els.idleStats.classList.add('is-swap');
        setTimeout(function () {
          renderStat();
          els.idleStats.classList.remove('is-swap');
          scheduleMeasure();
        }, 180);
      }, 5000);
    }
  }
  function setIdle() {
    queue = [];
    permQueue = [];
    preempted = null;
    current = null;
    perm = null;
    cancelCountdown();
    updateBadges();
    setState('idle');
  }
  function updateBadges() {
    var n = queue.length;
    els.replyBadge.hidden = n === 0;
    els.replyBadge.textContent = '还有 ' + n + ' 条';
    els.expandedBadge.hidden = n === 0;
    els.expandedBadge.textContent = '还有 ' + n + ' 条';
    els.permBadge.hidden = permQueue.length === 0;
    els.permBadge.textContent = '还有 ' + permQueue.length + ' 个';
  }
  function announce(msg) {
    els.live.textContent = '';
    requestAnimationFrame(function () { els.live.textContent = msg; });
  }

  document.addEventListener('keydown', function (e) {
    if (e.key === 'Escape' && state === 'expanded') collapse();
  });
  document.addEventListener('visibilitychange', function () {
    shell.classList.toggle('is-paused', document.hidden);
  });

  /* ---- 初始化 ---- */
  shell.classList.add('is-booting');
  setScale(getScale());
  measure();
  requestAnimationFrame(function () {
    requestAnimationFrame(function () { shell.classList.remove('is-booting'); });
  });

  window.Island = {
    setIdle: setIdle,
    setWorking: setWorking,
    setIdleStats: setIdleStats,
    notify: notify,
    requestPermission: requestPermission,
    showStream: showStream,
    appendStream: appendStream,
    finishStream: finishStream,
    setScale: setScale,
    getScale: getScale,
    onAsk: onAsk,
  };
})();
