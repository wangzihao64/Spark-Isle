/* 演示层：模拟桌面背景交互 + 控制台。上生产删除，替换为真实 Agent 事件源。 */
(function () {
  'use strict';

  var $ = function (s) { return document.querySelector(s); };
  var island = $('#island');

  /* ---- 控制台开关 ---- */
  var toggle = $('#demo-toggle');
  var panel = $('#demo');
  toggle.addEventListener('click', function () {
    var open = panel.hidden;
    panel.hidden = !open;
    toggle.setAttribute('aria-expanded', String(open));
  });

  /* ---- 演示内容 ---- */
  var REPLY_TEXT = '构建完成，0 警告。产物约 90 KB，已通过全部几何与逻辑自测，可直接进入下一步接入。';
  var MULTI_TEXTS = [
    '任务 1：依赖安装完成，共 214 个包，无冲突。',
    '任务 2：前端构建通过，产物已写入 dist 目录。',
    '任务 3：后端静态检查通过，无编译错误。',
  ];
  var log = function (msg) {
    var toast = $('#demo-toast');
    toast.hidden = false;
    toast.textContent = msg;
    clearTimeout(log.timer);
    log.timer = setTimeout(function () { toast.hidden = true; }, 1800);
  };

  var buttons = {
    idle: function () { Island.setIdle(); },
    working: function () { Island.setWorking('正在思考…'); },
    notify: function () { Island.notify({ text: REPLY_TEXT, meta: '12:30' }); },
    multi: function () {
      MULTI_TEXTS.forEach(function (t, i) {
        Island.notify({ text: t, meta: '12:3' + i });
      });
    },
    permission: function () {
      Island.requestPermission({
        title: '运行终端命令',
        detail: 'Qoder Agent 想在你的项目目录执行以下命令：',
        command: 'npm run build',
        onDecision: function (d) { log('权限决定：' + d); },
      });
    },
    permissions: function () {
      Island.requestPermission({ title: '运行终端命令', detail: '执行构建命令：', command: 'npm run build', onDecision: function (d) { log('决定：' + d); } });
      Island.requestPermission({ title: '写入文件', detail: 'Agent 要修改 src/app.css 中的 3 处样式。', command: '', onDecision: function (d) { log('决定：' + d); } });
      Island.requestPermission({ title: '读取剪贴板', detail: 'Agent 想读取剪贴板中的链接用于后续操作。', command: '', onDecision: function (d) { log('决定：' + d); } });
    },
    ask: function () {
      if (island.dataset.state !== 'idle') Island.setIdle();
      $('[data-view="idle"]').click();
    },
  };
  panel.querySelectorAll('button[data-demo]').forEach(function (btn) {
    btn.addEventListener('click', function () { buttons[btn.dataset.demo](); });
  });

  /* ---- 大小滑杆 ---- */
  var slider = $('#demo-scale');
  var value = $('#demo-scale-value');
  slider.value = String(Island.getScale());
  value.textContent = Number(slider.value).toFixed(2);
  slider.addEventListener('input', function () {
    var s = parseFloat(slider.value);
    Island.setScale(s);
    value.textContent = s.toFixed(2);
  });

  /* ---- 提问接入 ---- */
  Island.onAsk(async function (question) {
    await new Promise(function (r) { setTimeout(r, 900); });
    return '这是对「' + question + '」的演示回答。接入真实 Agent 后，这里会返回它的完整回复，并支持自动收起与点击展开。';
  });

  /* ---- 宿主动作监听 ---- */
  island.addEventListener('island:action', function (e) {
    log('宿主动作：' + e.detail.action);
  });

  /* ---- headless 自测探针（?probe=场景）：把结果写进 <html data-probe> ---- */
  var probe = new URLSearchParams(location.search).get('probe');
  if (probe) {
    if (probe !== 'scene') document.documentElement.classList.add('is-probe');
    if (probe === 'scene') {
      panel.hidden = false;
      toggle.setAttribute('aria-expanded', 'true');
    }
    var permOpts = function () {
      return {
        title: '运行终端命令',
        detail: 'Qoder Agent 想在你的项目目录执行以下命令：',
        command: 'npm run build',
        onDecision: function () {},
      };
    };
    var report = function (delay, extra) {
      setTimeout(function () {
        var view = island.querySelector('.view--' + island.dataset.state);
        var out = {
          state: island.dataset.state,
          width: view ? view.offsetWidth : null,
          height: view ? view.offsetHeight : null,
          scale: Island.getScale(),
        };
        Object.keys(extra || {}).forEach(function (k) { out[k] = extra[k](); });
        document.documentElement.dataset.probe = JSON.stringify(out);
      }, delay);
    };
    if (probe === 'idle') {
      Island.setIdle();
      report(1400);
    } else if (probe === 'working') {
      Island.setWorking();
      report(1400);
    } else if (probe === 'ask') {
      $('[data-view="idle"]').click();
      report(1400);
    } else if (probe === 'reply') {
      Island.notify({ text: REPLY_TEXT, meta: '12:30' });
      report(1400);
    } else if (probe === 'expanded') {
      Island.notify({ text: REPLY_TEXT, meta: '12:30' });
      $('[data-view="reply"]').click();
      report(1400);
    } else if (probe === 'permission') {
      Island.requestPermission(permOpts());
      report(1400);
    } else if (probe === 'queue') {
      Island.notify({ text: REPLY_TEXT, meta: '12:30' });
      Island.notify({ text: MULTI_TEXTS[0], meta: '12:31' });
      Island.notify({ text: MULTI_TEXTS[1], meta: '12:32' });
      report(800, {
        badge: function () { return $('#reply-badge').textContent; },
        badgeHidden: function () { return $('#reply-badge').hidden; },
      });
    } else if (probe === 'preempt') {
      Island.notify({ text: REPLY_TEXT, meta: '12:30' });
      setTimeout(function () { Island.requestPermission(permOpts()); }, 300);
      report(1400, {
        preemptVisible: function () { return !$('#perm-preempt').hidden; },
        preemptText: function () { return $('#perm-preempt-text').textContent; },
      });
    } else if (probe === 'auto') {
      Island.notify({ text: REPLY_TEXT, meta: '12:30', duration: 400 });
      report(1400);
    } else if (probe === 'permissions3') {
      Island.requestPermission(permOpts());
      Island.requestPermission({ title: '写入文件', detail: 'Agent 要修改 src/app.css 中的 3 处样式。', command: '', onDecision: function () {} });
      Island.requestPermission({ title: '读取剪贴板', detail: 'Agent 想读取剪贴板中的链接。', command: '', onDecision: function () {} });
      report(800, {
        permBadge: function () { return $('#perm-badge').textContent; },
        permBadgeHidden: function () { return $('#perm-badge').hidden; },
      });
    } else if (probe === 'scene') {
      Island.notify({ text: REPLY_TEXT, meta: '12:30' });
      report(1400);
    } else if (probe === 'decide') {
      Island.notify({ text: REPLY_TEXT, meta: '12:30' });
      setTimeout(function () {
        Island.requestPermission(permOpts());
        setTimeout(function () {
          document.querySelector('[data-decision="allow"]').click();
        }, 300);
      }, 300);
      report(1600, {
        replyText: function () { return $('#reply-text').textContent; },
      });
    }
  }
})();
