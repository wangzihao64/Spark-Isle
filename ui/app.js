/* 宿主层：Tauri 桥接。职责：窗口尺寸同步、状态上报、Agent 流式接入、性能模式。 */
(function () {
  'use strict';

  var T = window.__TAURI__;
  var invoke = T.core.invoke;
  var island = document.getElementById('island');

  /* ---- 性能模式 ---- */
  function setPerf(on) {
    document.documentElement.classList.toggle('is-perf', !!on);
  }

  /* ---- 窗口尺寸同步（含阴影边距） ---- */
  var PAD_X = 34;
  var PAD_Y = 60;
  function reportSize() {
    // 用布局尺寸而非 getBoundingClientRect：后者含入场动画/缩放变换，
    // 会把逐帧变化的视觉尺寸写回窗口，导致窗口跟着动画抖动
    var scale = Island.getScale();
    var islandWidth = island.offsetWidth * scale;
    var width = islandWidth + PAD_X * 2;
    var height = island.offsetHeight * scale + PAD_Y;
    return invoke('resize_window', {
      width: Math.ceil(width),
      height: Math.ceil(height),
      islandWidth: Math.round(islandWidth),
    }).catch(function () {});
  }
  function scheduleResize() {
    // 同步上报：隐藏窗口的 rAF 不触发，延迟上报会拖到首次弹出后才生效
    reportSize();
  }
  new ResizeObserver(scheduleResize).observe(island);

  /* ---- 状态上报（Rust 据此判定自动隐藏） ---- */
  function reportState() {
    invoke('report_state', { state: island.dataset.state }).catch(function () {});
  }
  new MutationObserver(reportState).observe(island, {
    attributes: true,
    attributeFilter: ['data-state'],
  });

  /* ---- 输入时让窗口获得键盘焦点 ---- */
  document.addEventListener('focusin', function () {
    invoke('focus_window').catch(function () {});
  });

  /* ---- Agent 流式接入 ---- */
  Island.onAsk(async function (question) {
    return new Promise(function (resolve, reject) {
      var channel = new T.core.Channel();
      var shown = false;
      channel.onmessage = function (ev) {
        if (ev.type === 'started') {
          Island.showStream({ meta: '正在回答…' });
          shown = true;
        } else if (ev.type === 'chunk') {
          if (!shown) { Island.showStream({ meta: '正在回答…' }); shown = true; }
          Island.appendStream(ev.text);
        } else if (ev.type === 'done') {
          if (!shown) Island.showStream({ meta: '刚刚' });
          Island.finishStream({ meta: '刚刚' });
          resolve(undefined); // 已自行展示
        } else if (ev.type === 'error') {
          if (!shown) {
            // 错误走 island.js 的错误分支统一展示
            reject(new Error(ev.message));
          } else {
            Island.finishStream({ meta: '刚刚' });
            resolve(undefined);
          }
        }
      };
      invoke('ask', { prompt: question, onEvent: channel }).catch(function (err) {
        reject(new Error(String(err)));
      });
    });
  });

  /* ---- 宿主动作 ---- */
  island.addEventListener('island:action', function (e) {
    if (e.detail.action === 'open-agent') {
      invoke('open_agent_app').catch(function () {});
    }
  });

  /* ---- 事件 ---- */
  T.event.listen('perf-changed', function (ev) {
    setPerf(!!ev.payload);
  });

  /* ---- Qoder 桌面端回复镜像：在 Agent App 里的对话，回复弹到岛上 ---- */
  T.event.listen('session-reply', function (ev) {
    var text = ev.payload && ev.payload.text;
    if (text) Island.notify({ text: String(text), meta: '刚刚' });
  });

  /* ---- 空闲视图用量统计（Rust 侧每 2s 变化时推送） ---- */
  T.event.listen('usage-stats', function (ev) {
    Island.setIdleStats(ev.payload);
  });

  /* ---- 入场动画：窗口显示时从顶部缓缓弹出 ---- */
  T.event.listen('island-shown', function () {
    island.classList.remove('is-entering');
    void island.offsetWidth; // 强制回流，保证重复弹出时动画重新播放
    island.classList.add('is-entering');
  });
  T.event.listen('island-hidden', function () {
    island.classList.remove('is-entering');
  });

  /* ---- 刘海模式：岛嵌入菜单栏行，内容分列刘海两侧 ---- */
  function applyNotch(p) {
    p = p || {};
    var root = document.documentElement;
    root.classList.toggle('is-notch', !!p.active);
    if (p.active) {
      root.style.setProperty('--notch-w', Math.round(p.width || 0) + 'px');
      root.style.setProperty('--notch-h', Math.round(p.height || 0) + 'px');
    } else {
      root.style.removeProperty('--notch-w');
      root.style.removeProperty('--notch-h');
    }
    scheduleResize();
  }
  T.event.listen('screen-notch', function (ev) {
    applyNotch(ev.payload);
  });

  /* ---- 启动 ---- */
  (async function bootstrap() {
    try {
      var info = await invoke('get_bootstrap');
      setPerf(info.perf);
      if (info.scale) Island.setScale(info.scale);
      applyNotch(info.notch);
      reportState();
      // 首帧上屏前把用量统计带进布局，避免就绪后再撑宽窗口
      await invoke('get_usage')
        .then(function (u) { Island.setIdleStats(u); })
        .catch(function () {});
      await reportSize();
      await invoke('frontend_ready').catch(function () {});
      if (!info.agentAvailable) {
        Island.notify({ text: '未检测到 Qoder CLI，请确认已安装 Qoder。', meta: '系统', duration: 6000 });
      }
    } catch (err) {
      console.error('bootstrap failed:', err);
    }
  })();
})();
