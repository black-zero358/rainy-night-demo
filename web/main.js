(() => {
  'use strict';
  const el = (id) => document.getElementById(id);
  const canvas = el('scene');
  const args = new URLSearchParams(location.search);
  const preset = args.get('preset') || 'balanced';
  const adaptive = !args.has('preset') && !args.has('scale');
  let renderScale = 1,
    lastMotion = 0,
    batchTime = 0,
    batchCount = 0;
  let night,
    opened = false,
    pausedByTab = false,
    failed = false;
  let startTime = performance.now(),
    deadline = 0;
  let pointerId = null,
    previousCursor = '',
    dirty = true;
  const number = (key, fallback) => {
    if (!args.has(key)) return fallback;
    const value = Number(args.get(key));
    return Number.isFinite(value) ? value : fallback;
  };
  const notice = (text) => {
    el('notice').textContent = text;
    el('notice').hidden = false;
    setTimeout(() => {
      el('notice').hidden = true;
    }, 3500);
  };
  function error(reason) {
    if (failed) return;
    failed = true;
    console.error(reason);
    el('intro').hidden = el('loading').hidden = true;
    el('error').hidden = false;
    el('error').querySelector('pre').textContent = String(reason);
    if (args.get('backend') === 'gl') el('retry').textContent = '重新加载';
  }
  el('retry').onclick = () => {
    const url = new URL(location.href);
    if (url.searchParams.get('backend') === 'gl') return location.reload();
    url.searchParams.set('backend', 'gl');
    location.replace(url);
  };

  // The Web Audio clock drives both the visual playhead and the seamless loop.
  // No HTML media element, network audio, autoplay permission or codec is needed.
  class StreetAudio {
    unlock() {
      try {
        if (!this.ctx) {
          this.ctx = new AudioContext({ latencyHint: 'interactive' });
          this.gain = this.ctx.createGain();
          this.gain.gain.value = 0;
          this.gain.connect(this.ctx.destination);
          const raw = night.traffic();
          const motors = new Int16Array(raw.buffer, raw.byteOffset, raw.length / 2);
          this.cars = Array.from({ length: 2 }, (_, car) => {
            const mono = this.ctx.createBuffer(1, motors.length / 2, 48000);
            const data = mono.getChannelData(0);
            for (let i = 0; i < data.length; i++) data[i] = motors[i * 2 + car] / 32768;
            return mono;
          });
          const bytes = night.sound();
          const pcm = new Int16Array(bytes.buffer, bytes.byteOffset, bytes.byteLength / 2);
          this.buffer = this.ctx.createBuffer(2, pcm.length / 2, 48000);
          for (let c = 0; c < 2; ++c) {
            const dst = this.buffer.getChannelData(c);
            for (let i = 0; i < dst.length; ++i) dst[i] = pcm[2 * i + c] / 32768;
          }
        }
        if (this.ctx.state !== 'running')
          this.ctx
            .resume()
            .then(() => this.sync())
            .catch(() => this.disable());
        this.sync();
      } catch {
        this.disable();
      }
    }
    disable() {
      this.stop();
      this.disabled = true;
      night.gain_available(false);
      notice('音频暂时不可用，画面将继续播放');
    }
    stop() {
      if (!this.source) return;
      const now = this.ctx.currentTime;
      const gain = this.envelope.gain;
      gain.cancelScheduledValues(now);
      gain.setValueAtTime(gain.value, now);
      gain.linearRampToValueAtTime(0, now + 0.009);
      this.source.stop(now + 0.01);
      for (const car of this.emitters) car.source.stop(now + 0.01);
      this.source = null;
    }
    sync() {
      if (this.disabled || !this.ctx || this.ctx.state !== 'running') return;
      const now = this.ctx.currentTime;
      if (!night.running() || this.epoch !== night.epoch()) this.stop();
      if (night.running() && !this.source) {
        this.epoch = night.epoch();
        this.source = this.ctx.createBufferSource();
        this.source.buffer = this.buffer;
        this.source.loop = true;
        this.envelope = this.ctx.createGain();
        this.envelope.gain.setValueAtTime(0, now);
        this.envelope.gain.linearRampToValueAtTime(1, now + 0.016);
        this.rain = this.ctx.createGain();
        this.source.connect(this.rain).connect(this.envelope).connect(this.gain);
        const offset = night.time();
        this.origin = now - offset;
        this.source.start(now, offset);
        const state = night.spatial();
        this.emitters = this.cars.map((buffer, i) => {
          const source = this.ctx.createBufferSource();
          source.loop = true;
          source.buffer = buffer;
          const path = this.ctx.createDelay(1);
          const l = this.ctx.createGain(),
            r = this.ctx.createGain();
          path.delayTime.value = state[i * 3 + 3];
          l.gain.value = state[i * 3 + 1];
          r.gain.value = state[i * 3 + 2];
          source.connect(path);
          const mixer = this.ctx.createChannelMerger(2);
          path.connect(l).connect(mixer, 0, 0);
          path.connect(r).connect(mixer, 0, 1);
          mixer.connect(this.envelope);
          source.start(now, offset % buffer.duration);
          return { source, path, l, r };
        });
        this.rain.gain.value = state[0];
      }
      if (this.source) {
        const s = night.spatial();
        this.rain.gain.setTargetAtTime(s[0], now, 0.025);
        this.emitters.forEach(({ path, l, r }, i) => {
          l.gain.setTargetAtTime(s[i * 3 + 1], now, 0.018);
          r.gain.setTargetAtTime(s[i * 3 + 2], now, 0.018);
          path.delayTime.setTargetAtTime(s[i * 3 + 3], now, 0.035);
        });
      }
      const level = night.gain();
      if (this.level !== level) {
        this.gain.gain.setTargetAtTime(level, now, 0.009);
        this.level = level;
      }
    }
    time() {
      if (!this.source || this.ctx.state !== 'running') return -1;
      return (this.ctx.currentTime - this.origin + 20) % 20;
    }
  }
  const audio = new StreetAudio();
  function resize() {
    const w = Math.max(1, canvas.clientWidth),
      h = Math.max(1, canvas.clientHeight);
    const budget =
      preset === 'ultra'
        ? 3840 * 2160
        : preset === 'low'
          ? 1280 * 720
          : preset === 'balanced'
            ? 1920 * 1080
            : 2560 * 1440;
    const factor = Math.min(devicePixelRatio || 1, Math.sqrt(budget / (w * h)), 4096 / Math.max(w, h));
    const x = Math.max(1, Math.round(w * factor)),
      y = Math.max(1, Math.round(h * factor));
    if (canvas.width !== x) canvas.width = x;
    if (canvas.height !== y) canvas.height = y;
    if (night) night.resize(x, y, factor);
    batchTime = batchCount = 0;
    dirty = true;
  }

  // Scale internal targets and distant detail. The interface and final
  // composite stay at full resolution. Pausing restores fine detail.
  function adapt(ms) {
    if (!adaptive) return;
    const active = night.running() || night.moving() || pointerId !== null;
    if (active) lastMotion = ms;
    if (!active || document.hidden) {
      batchTime = batchCount = 0;
    } else if (!batchTime || ms - batchTime > 3200) {
      batchTime = ms;
      batchCount = 0;
    } else if (++batchCount >= 8 && ms - batchTime > 1150) {
      const fps = (batchCount * 1000) / (ms - batchTime);
      const lower = Math.max(0.47, Math.min(1, 740 / Math.sqrt((canvas.width * canvas.height * 16) / 9)));
      if (fps < 26 || fps > 48) {
        const ideal = renderScale * Math.sqrt(fps / 35);
        renderScale = Math.max(lower, Math.min(1, Math.round(ideal * 16) / 16));
      }
      batchTime = batchCount = 0;
    }
    const scale = ms - lastMotion > 360 ? 1 : renderScale;
    if (Number(canvas.dataset.scale) !== scale) {
      night.set('scale', scale);
      canvas.dataset.scale = String(scale);
    }
  }

  // Schedule from the previous deadline, not the last display tick. This
  // keeps a 75 or 144 Hz monitor from limiting playback to every other tick.
  function due(ms, period) {
    if (dirty || ms - deadline > period || deadline - ms > period) deadline = ms;
    if (ms + 0.8 < deadline) return false;
    deadline += period;
    dirty = false;
    return true;
  }
  function frame(ms) {
    if (failed) return;
    try {
      const elapsed = (ms - startTime) / 1000;
      if (!opened) {
        if (due(ms, 1000 / 30)) night.cover(elapsed);
      } else {
        audio.sync();
        night.tick(elapsed, audio.time());
        const cursor = !night.visible() ? 'none' : night.pointing() ? 'pointer' : 'default';
        el('touch').classList.toggle('fade', !night.visible());
        el('touch').classList.toggle('blocked', night.popup());
        if (cursor !== previousCursor) canvas.style.cursor = previousCursor = cursor;
        if (due(ms, night.running() || night.moving() || pointerId !== null ? 1000 / 60 : 100)) {
          adapt(ms);
          night.render();
        }
      }
      requestAnimationFrame(frame);
    } catch (reason) {
      error(reason);
    }
  }

  function start(muted, manual = true) {
    if (opened || !night) return;
    opened = true;
    el('touch').hidden = !matchMedia('(pointer:coarse)').matches;
    el('intro').hidden = true;
    canvas.focus({ preventScroll: true });
    night.set('muted', +muted);
    night.set_playing(false);
    startTime = performance.now();
    night.tick(0, -1);
    night.seek(number('time', 0));
    night.set_playing(number('play', args.has('time') ? 0 : 1) !== 0);
    if (manual) audio.unlock();
    dirty = true;
  }

  function toggleFullscreen() {
    const operation = document.fullscreenElement
      ? document.exitFullscreen()
      : el('viewport').requestFullscreen?.({ navigationUI: 'hide' });
    if (!operation) notice('可用浏览器的全屏按钮切换显示');
    else operation.catch(() => notice('当前窗口无法切换全屏'));
  }
  function locate(evt) {
    const rect = canvas.getBoundingClientRect();
    night.pointer(
      ((evt.clientX - rect.left) * canvas.width) / rect.width,
      ((evt.clientY - rect.top) * canvas.height) / rect.height
    );
    dirty = true;
  }
  function mobileControls() {
    const touch = el('touch'),
      pad = el('stick'),
      dot = pad.firstElementChild;
    let id = null;
    function move(e) {
      const rect = pad.getBoundingClientRect();
      const x = ((e.clientX - rect.left) / rect.width) * 2 - 1,
        y = ((e.clientY - rect.top) / rect.height) * 2 - 1;
      const len = Math.max(1, Math.hypot(x, y));
      night.stick(x / len, -y / len);
      dot.style.transform = 'translate(' + (x / len) * 32 + 'px,' + (y / len) * 32 + 'px)';
      dirty = true;
    }
    pad.onpointerdown = (e) => {
      if (id !== null) return;
      id = e.pointerId;
      pad.setPointerCapture(id);
      move(e);
    };
    pad.onpointermove = (e) => {
      if (e.pointerId === id) move(e);
    };
    pad.onlostpointercapture = () => {
      id = null;
      dot.style.transform = '';
      night.stick(0, 0);
    };
    for (const btn of touch.querySelectorAll('button')) {
      btn.onpointerdown = (e) => {
        btn.setPointerCapture(e.pointerId);
        night.hold(btn.dataset.move, true);
      };
      btn.onlostpointercapture = () => night.hold(btn.dataset.move, false);
    }
    window.addEventListener(
      'pointerdown',
      (e) => {
        if (e.pointerType === 'touch' && opened) touch.hidden = false;
      },
      true
    );
  }
  function events() {
    mobileControls();
    // Track canvas touches only. A thumb on a movement control can still
    // accompany a one-finger pan without being interpreted as a pinch.
    const touches = new Map();
    function span() {
      const [a, b] = touches.values();
      return Math.max(12, Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY));
    }
    function cancelPointer() {
      touches.clear();
      pointerId = null;
      night.cancel();
      dirty = true;
    }
    el('intro').onclick = (e) => start(Boolean(e.target.closest('#muted')));
    document.addEventListener('fullscreenchange', () => {
      night.set_fullscreen(Boolean(document.fullscreenElement));
      resize();
    });
    window.addEventListener('resize', resize);
    canvas.onpointermove = (e) => {
      if (!opened) return;
      if (touches.has(e.pointerId)) {
        const previous = touches.size === 2 ? span() : 0;
        touches.set(e.pointerId, e);
        if (previous) {
          night.wheel(Math.log(span() / previous) / 0.085);
          dirty = true;
          return;
        }
      }
      if (e.pointerId === pointerId || (pointerId === null && e.pointerType !== 'touch')) locate(e);
    };
    canvas.onpointerdown = (e) => {
      if (!opened || e.button !== 0) return;
      if (pointerId !== null) {
        if (e.pointerType === 'touch' && touches.size === 1) {
          touches.set(e.pointerId, e);
          canvas.setPointerCapture(e.pointerId);
          night.cancel();
        }
        return;
      }
      pointerId = e.pointerId;
      canvas.setPointerCapture(pointerId);
      locate(e);
      if (night.down()) toggleFullscreen();
      if (e.pointerType === 'touch' && !night.pointing() && !night.popup()) touches.set(pointerId, e);
      audio.unlock();
    };
    canvas.onpointerup = (e) => {
      if (touches.size === 2 && touches.has(e.pointerId)) return cancelPointer();
      if (pointerId !== e.pointerId) return;
      touches.clear();
      locate(e);
      night.up();
      pointerId = null;
      if (e.pointerType === 'touch') night.cancel();
      audio.sync();
    };
    canvas.onpointercancel = canvas.onlostpointercapture = (e) => {
      if (pointerId === e.pointerId || touches.has(e.pointerId)) cancelPointer();
    };
    canvas.onpointerleave = () => {
      if (pointerId === null) night.cancel();
    };
    canvas.addEventListener(
      'wheel',
      (e) => {
        if (!opened) return;
        e.preventDefault();
        locate(e);
        night.wheel(Math.min(3, Math.max(-3, -e.deltaY / (e.deltaMode === 1 ? 3 : 100))));
      },
      { passive: false }
    );
    const keys = new Set([
      'ArrowLeft',
      'ArrowRight',
      'ArrowUp',
      'ArrowDown',
      'KeyM',
      'KeyR',
      'KeyH',
      'KeyF',
      'KeyP',
      'KeyB',
      'KeyG',
      'KeyO',
      'KeyT',
      'KeyU',
      'KeyV',
      'Slash',
      'Space',
      'Enter',
      'Home',
      ...Array.from({ length: 7 }, (_, i) => 'Digit' + i),
      'Escape',
      'Tab',
    ]);
    window.addEventListener('blur', () => {
      night.stop_motion();
      cancelPointer();
    });
    document.addEventListener('keyup', (e) => {
      night.hold(e.code, false);
    });
    document.addEventListener('keydown', (e) => {
      if (e.metaKey || e.altKey) return;
      if (opened && !e.ctrlKey && night.hold(e.code, true)) {
        e.preventDefault();
        dirty = true;
        return;
      }
      if (opened && e.code.startsWith('Control')) night.hold(e.code, true);
      if (e.ctrlKey || !keys.has(e.code)) return;
      if (!opened) {
        if (['Enter', 'Space'].includes(e.code) && e.target.tagName !== 'BUTTON') {
          e.preventDefault();
          start(false);
        }
        return;
      }
      e.preventDefault();
      if (e.repeat && !e.code.startsWith('Arrow')) return;
      if (night.key(e.code)) toggleFullscreen();
      audio.unlock();
      dirty = true;
    });
    document.addEventListener('visibilitychange', () => {
      if (!opened) return;
      if (document.hidden) {
        night.stop_motion();
        pausedByTab = night.playing();
        night.set_playing(false);
        cancelPointer();
      } else {
        night.tick((performance.now() - startTime) / 1000, -1);
        if (pausedByTab) night.set_playing(true);
      }
      audio.sync();
      dirty = true;
    });
  }
  async function boot() {
    resize();
    const embedded = document.getElementById('wasm-data');
    let module_or_path = 'rainy_bg.wasm';
    if (embedded) {
      const source = embedded.textContent.trim();
      module_or_path = Uint8Array.fromBase64
        ? Uint8Array.fromBase64(source)
        : Uint8Array.from(atob(source), (c) => c.charCodeAt(0));
      embedded.remove();
    }
    await wasm_bindgen({ module_or_path });
    night = await wasm_bindgen.Night.create(canvas, args.get('backend') === 'gl', preset);
    canvas.dataset.backend = night.backend();
    resize();
    events();
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) night.set('motion', 0);
    for (const key of [
      'rain',
      'fog',
      'lights',
      'exposure',
      'motion',
      'volume',
      'hide',
      'panel',
      'view',
      'tour',
      'day',
      'debug',
      'wet',
      'focus',
      'transmission',
      'scale',
    ]) {
      if (args.has(key)) night.set(key, number(key, 1));
    }
    startTime = performance.now();
    el('loading').hidden = true;
    if (args.has('time') || args.has('play')) start(true, false);
    else el('intro').hidden = false;
    requestAnimationFrame(frame);
  }
  boot().catch(error);
})();
