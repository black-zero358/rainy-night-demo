// Run with pnpm test:web after building. All network requests in the file://
// pass are disabled. The HTTP pass binds to loopback only, on an ephemeral port.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFile, mkdir } from 'node:fs/promises';
import { createServer } from 'node:http';
import { pathToFileURL } from 'node:url';
import { chromium } from 'playwright';
import { PNG } from 'pngjs';

const out = 'artifacts/checks-v2';
const full = process.argv.includes('--full');
const channel = process.env.BROWSER_CHANNEL || 'chrome';
const fileURL = pathToFileURL('dist/v2/RainyNight.html').href;
const pcm = await readFile('assets/rain.pcm');
const pcmHash = createHash('sha256').update(pcm).digest('hex');
const mime = {
  '/': 'text/html; charset=utf-8',
  '/rainy.js': 'text/javascript',
  '/main.js': 'text/javascript',
  '/style.css': 'text/css',
  '/rainy_bg.wasm': 'application/wasm',
  '/rain.png': 'image/png',
};
const server = createServer(async (req, res) => {
  const url = new URL(req.url, 'http://127.0.0.1').pathname;
  if (!Object.hasOwn(mime, url)) return res.writeHead(404).end();
  const src = url === '/' ? '/index.html' : url;
  try {
    const data = await readFile('dist/v2/web' + src);
    res.writeHead(200, { 'Content-Type': mime[url], 'Content-Length': data.length }).end(data);
  } catch {
    res.writeHead(500).end();
  }
});
function luminance(input) {
  const { width, height, data } = PNG.sync.read(input);
  let sum = 0;
  for (let i = 0; i < data.length; i += 4)
    sum += data[i] * 0.299 + data[i + 1] * 0.587 + data[i + 2] * 0.114;
  return sum / (width * height);
}
async function photograph(page, label) {
  const img = await page.screenshot({ path: out + '/' + label + '.png' });
  return luminance(img);
}
async function ready(page, url) {
  await page.goto(url);
  await page.waitForFunction(
    () =>
      !document.querySelector('#error').hidden ||
      (document.querySelector('#loading').hidden && document.querySelector('#scene').dataset.backend)
  );
  assert.equal(await page.locator('#error pre').textContent(), '');
  // Wait for the first presented frame, including on machines compiling pipelines lazily.
  await page.evaluate(
    () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done())))
  );
  return page.locator('#scene').getAttribute('data-backend');
}

async function exercise(browser, gl) {
  const mode = gl ? 'gl' : 'gpu';
  const page = await browser.newPage({ viewport: { width: 1440, height: 810 } });
  const errors = [],
    external = [];
  page.on('pageerror', (err) => errors.push(err.message));
  page.on('console', (m) => {
    if (m.type() === 'error') errors.push(m.text().slice(0, 500));
  });
  page.on('request', (req) => {
    if (/^https?:/.test(req.url())) external.push(req.url());
  });
  await page.context().setOffline(true);
  const backend = await ready(page, fileURL + '?backend=' + mode);
  console.log(channel, mode, backend);
  if (gl) assert.match(backend, /Gl\b/i);
  assert.equal(await page.locator('#start').isVisible(), true);
  assert.ok((await photograph(page, mode + '-cover')) > 16, 'The cover should show illuminated leaves');
  // Observe the same wasm-bindgen methods and Web Audio calls used by the app.
  // This instrumentation is local to Playwright and never shipped in the demo.
  await page.evaluate(() => {
    const check = (window.check = { starts: [], vehicles: [], stops: 0, frames: [] });
    const night = wasm_bindgen.Night.prototype;
    const render = night.render;
    night.render = function () {
      check.scene = this;
      check.frames.push([performance.now(), this.time()]);
      return render.call(this);
    };
    const source = AudioBufferSourceNode.prototype;
    const begin = source.start,
      end = source.stop;
    source.start = function (...args) {
      if (this.buffer.numberOfChannels === 2) {
        check.audio = this;
        check.starts.push(args);
      } else {
        check.vehicles.push([this.buffer.duration, this.buffer.sampleRate, this.loop]);
      }
      return begin.apply(this, args);
    };
    source.stop = function (...args) {
      if (this.buffer.numberOfChannels === 2) ++check.stops;
      return end.apply(this, args);
    };
    const createGain = AudioContext.prototype.createGain;
    AudioContext.prototype.createGain = function (...args) {
      const node = createGain.apply(this, args);
      if (!check.gain) check.gain = node;
      return node;
    };
  });
  await page.locator(gl ? '#muted' : '#start').click();
  await page.waitForFunction(() => check.starts.length > 0 && check.scene && check.scene.time() > 0.25);
  const audio = await page.evaluate(async () => {
    const b = check.audio.buffer;
    const pcm = new Int16Array(2 * b.length);
    for (let c = 0; c < 2; ++c) {
      const samples = b.getChannelData(c);
      for (let i = 0; i < samples.length; ++i) pcm[i * 2 + c] = Math.round(samples[i] * 32768);
    }
    const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', pcm));
    return {
      rate: b.sampleRate,
      channels: b.numberOfChannels,
      duration: b.duration,
      loop: check.audio.loop,
      gain: Math.round(check.gain.gain.value),
      hash: Array.from(hash, (v) => v.toString(16).padStart(2, '0')).join(''),
    };
  });
  assert.deepEqual(audio, {
    rate: 48000,
    channels: 2,
    duration: 20,
    loop: true,
    gain: gl ? 0 : 1,
    hash: pcmHash,
  });
  assert.deepEqual(await page.evaluate(() => check.vehicles), [
    [4, 48000, true],
    [4, 48000, true],
  ]);
  await page.keyboard.press('m');
  await page.waitForFunction((g) => Math.abs(check.gain.gain.value - g) < 0.01, gl ? 1 : 0);
  if (!gl) await page.keyboard.press('m');
  await page.keyboard.press('Space');
  await page.waitForFunction(() => !check.scene.running() && check.stops > 0);
  const paused = await page.evaluate(() => check.scene.time());
  await page.keyboard.press('ArrowRight');
  assert.ok(Math.abs((await page.evaluate(() => check.scene.time())) - paused - 1) < 0.001);
  await page.mouse.move(530, 755);
  await page.mouse.down();
  await page.mouse.move(600, 755, { steps: 4 });
  await page.mouse.up();
  assert.ok(Math.abs((await page.evaluate(() => check.scene.time())) - 5) < 0.001, 'Seek to 5 seconds');
  await page.keyboard.press('p');
  await page.mouse.click(876, 480);
  assert.ok(Math.abs((await page.evaluate(() => check.scene.gain())) - 0.5) < 0.01);
  await photograph(page, mode + '-controls');
  await page.keyboard.press('Escape');
  await page.mouse.click(424, 42);
  assert.equal(await page.evaluate(() => check.scene.popup()), true);
  await photograph(page, mode + '-help');
  await page.keyboard.press('Escape');
  const camera = () => page.evaluate(() => Array.from(check.scene.camera()));
  await page.mouse.click(52, 42);
  const macro = await camera();
  assert.ok(macro[1] < 0.15, 'Second view should be just above the maple leaf');
  await page.evaluate(() => {
    check.scene.set('hide', 1);
    check.scene.seek(4.13);
  });
  // Capture exactly the same exposure, focus, camera, rain and projectors.
  const settled = async () => {
    const n = await page.evaluate(() => check.frames.length);
    await page.waitForFunction(
      (i) => check.frames.length >= i + 2 && document.querySelector('#scene').dataset.scale === '1',
      n
    );
  };
  await settled();
  const frozen = await camera();
  const lit = await photograph(page, mode + '-maple-transmitting');
  await page.keyboard.press('t');
  await settled();
  const opaque = await photograph(page, mode + '-maple-opaque');
  assert.ok(lit > opaque + 1, 'Transmitted light should reach the backlit leaf');
  assert.deepEqual(await camera(), frozen);
  assert.ok(Math.abs((await page.evaluate(() => check.scene.time())) - 4.13) < 0.0001);
  await page.keyboard.press('t');
  await page.evaluate(() => {
    check.scene.set('hide', 0);
    check.scene.seek(5);
  });
  await page.keyboard.press('b');
  await page.keyboard.press('u');
  await page.waitForTimeout(400);
  await photograph(page, mode + '-macro-day');
  await page.keyboard.press('v');
  assert.equal(await page.evaluate(() => check.scene.mode()), 1);
  await page.keyboard.down('w');
  await page.waitForFunction((z) => check.scene.camera()[2] < z - 0.07, macro[2]);
  await page.keyboard.up('w');
  await page.mouse.move(561, 330);
  await page.mouse.down();
  await page.mouse.move(711, 286, { steps: 4 });
  await page.mouse.up();
  const after = await camera();
  assert.ok(Math.abs(after[3] - macro[3]) > 0.07, 'Look around with the mouse');
  assert.equal(await page.evaluate(() => check.scene.time()), 5, 'Free camera also works while paused');
  await page.keyboard.press('6');
  assert.ok((await camera())[1] > 5, 'Aerial camera');
  await page.keyboard.press('g');
  assert.ok(Math.abs((await camera())[1] - 6) > 0.1, 'Auto tour');
  await page.keyboard.press('0');
  await page.keyboard.press('1');
  assert.equal(await page.evaluate(() => check.scene.mode()), 0);
  await page.keyboard.press('h');
  await page.waitForFunction(() => check.scene.visible() === 0);
  const still = await photograph(page, mode + '-still');
  assert.ok(still > 19);
  await page.mouse.move(930, 320);
  await page.mouse.wheel(0, -290);
  await page.waitForFunction(() => check.scene.camera()[6] < 70);
  await page.keyboard.press('0');
  await page.keyboard.press('f');
  await page.waitForFunction(() => document.fullscreenElement !== null);
  await page.keyboard.press('f');
  await page.waitForFunction(() => document.fullscreenElement === null);
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.evaluate(() => {
    check.frames = [];
  });
  await page.keyboard.press('r');
  await page.waitForFunction(() => check.scene.running() && check.starts.length >= 2);
  const minimum = full ? 20800 : 2000;
  await page.waitForFunction(
    (t) => check.frames.length > 1 && check.frames.at(-1)[0] - check.frames[0][0] > t,
    minimum,
    { timeout: 50000 }
  );
  const stats = await page.evaluate(() => {
    const frames = check.frames.filter((f, i, a) => f[0] - a[0][0] >= 250);
    const seconds = (frames.at(-1)[0] - frames[0][0]) / 1000;
    const delta = (frames.at(-1)[1] - frames[0][1] + 20) % 20;
    const mse = Math.abs(((seconds - delta + 30) % 20) - 10);
    const size = [document.querySelector('#scene').width, document.querySelector('#scene').height];
    const scale = Number(document.querySelector('#scene').dataset.scale || 1);
    return {
      size,
      scale,
      seconds,
      fps: (frames.length - 1) / seconds,
      clockError: mse,
      starts: check.starts.length,
      wraps: frames.filter((f, i) => i && frames[i - 1][1] - f[1] > 15).length,
    };
  });
  console.log('Adaptive playback on a 1080p canvas', JSON.stringify(stats));
  assert.deepEqual(stats.size, [1920, 1080]);
  assert.ok(stats.clockError < 0.16);
  assert.equal(stats.starts, 2);
  if (full) assert.equal(stats.wraps, 1);
  await page.keyboard.press('Space');
  await page.waitForFunction(() => document.querySelector('#scene').dataset.scale === '1');
  const query = '?backend=' + mode + '&motion=0&hide=1&time=';
  await ready(page, fileURL + query + '1.4');
  const approaching = await photograph(page, mode + '-1.40');
  await ready(page, fileURL + query + '10.8');
  const night = await photograph(page, mode + '-10.80');
  assert.ok(approaching > 2 * night && night > 1, 'Passing cars should light the night scene');
  assert.deepEqual(external, []);
  assert.deepEqual(errors, []);
  await page.close();
}
async function checkSite(browser) {
  const context = await browser.newContext({
    viewport: { width: 390, height: 844 },
    deviceScaleFactor: 2,
    hasTouch: true,
  });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (err) => errors.push(err.message));
  const site = 'http://127.0.0.1:' + server.address().port + '/';
  const backend = await ready(page, site);
  assert.ok((await photograph(page, 'portrait-cover')) > 12);
  await page.evaluate(() => {
    const proto = wasm_bindgen.Night.prototype,
      render = proto.render;
    proto.render = function () {
      window.mobileScene = this;
      return render.call(this);
    };
  });
  await page.locator('#muted').tap();
  await page.waitForSelector('#stick:visible');
  await page.waitForFunction(() => window.mobileScene);
  const touch = await context.newCDPSession(page);
  const pad = await page.locator('#stick').boundingBox();
  const start = await page.evaluate(() => Array.from(mobileScene.camera()));
  const drag = async (type, points) =>
    touch.send('Input.dispatchTouchEvent', { type, touchPoints: points });
  const base = { x: Math.round(pad.x + pad.width * 0.5), y: Math.round(pad.y + pad.height * 0.5), id: 1 };
  await drag('touchStart', [base]);
  const forward = { ...base, y: base.y - 40 };
  await drag('touchMove', [forward]);
  await page.waitForFunction((z) => mobileScene.camera()[2] < z - 0.08, start[2]);
  const look = { x: 240, y: 346, id: 2 };
  await drag('touchStart', [forward, look]);
  await drag('touchMove', [forward, { ...look, x: look.x + 48 }]);
  await page.waitForFunction((yaw) => mobileScene.camera()[3] > yaw + 0.06, start[3]);
  assert.equal(await page.evaluate(() => mobileScene.camera()[6]), start[6]);
  await drag('touchEnd', []);
  await page.waitForFunction(() => !mobileScene.moving());
  const lens = await page.evaluate(() => mobileScene.camera()[6]);
  const fingers = (r) => [
    { x: 195 - r, y: 330, id: 1 },
    { x: 195 + r, y: 330, id: 2 },
  ];
  await drag('touchStart', fingers(44));
  await drag('touchMove', fingers(80));
  await drag('touchEnd', []);
  await page.waitForFunction((fov) => mobileScene.camera()[6] < fov * 0.75, lens);
  assert.ok(await page.evaluate(() => mobileScene.playing()), 'A pinch must not pause playback');
  await page.keyboard.press('1');
  await photograph(page, 'portrait-stick');
  await page.touchscreen.tap(345, 45);
  await page.locator('#stick').waitFor({ state: 'hidden', timeout: 3500 });
  await page.touchscreen.tap(345, 45);
  await page.waitForSelector('#stick:visible');
  await page.touchscreen.tap(196, 303);
  await page.touchscreen.tap(197, 368);
  await page.touchscreen.tap(306, 787);
  assert.ok((await photograph(page, 'portrait-ui')) > 11);
  await page.setViewportSize({ width: 844, height: 390 });
  await page.keyboard.press('Space');
  await photograph(page, 'landscape');
  await page.keyboard.press('Escape');
  await page.waitForSelector('#stick:visible');
  await photograph(page, 'landscape-stick');
  assert.deepEqual(errors, []);
  console.log('Static site, touch and rotation', backend);
  await context.close();
}
async function comparePictures(browser) {
  const context = await browser.newContext({ offline: true, viewport: { width: 1440, height: 900 } });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto(pathToFileURL('dist/v2/RainyNight-Compare.html').href);
  const slide = page.locator('input');
  for (const tab of await page.locator('nav button').all()) {
    await tab.click();
    for (const camera of await page.locator('.switch button').all()) {
      await camera.click();
      await page.evaluate(() => Promise.all(Array.from(document.images, (image) => image.decode())));
      assert.ok(await page.evaluate(() => {
        const [l, r] = document.images;
        return l.src !== r.src && [l, r].every((photo) =>
          photo.src.startsWith('data:image/jpeg') && photo.naturalWidth === 1920 && photo.naturalHeight === 1080);
      }));
      assert.equal(await slide.inputValue(), '50');
    }
  }
  await page.locator('nav button').nth(1).click();
  await page.screenshot({ path: out + '/comparison.png' });
  await page.locator('[data-x="0"]').click();
  assert.equal(await slide.inputValue(), '0');
  await page.keyboard.press('ArrowRight');
  assert.equal(await slide.inputValue(), '5');
  await page.setViewportSize({ width: 390, height: 844 });
  await page.locator('nav button').first().click();
  const area = await page.locator('.photos').boundingBox();
  await page.mouse.click(area.x + area.width * 0.7, area.y + area.height * 0.5);
  assert.ok(Math.abs(Number(await slide.inputValue()) - 70) <= 1);
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await page.screenshot({ path: out + '/comparison-phone.png' });
  assert.deepEqual(errors, []);
  await context.close();
}

await mkdir(out, { recursive: true });
const browser = await chromium.launch({ channel, headless: true, args: ['--mute-audio'] });
try {
  await new Promise((done, fail) => server.once('error', fail).listen(0, '127.0.0.1', done));
  if (!process.argv.includes('--mobile')) {
    await exercise(browser, false);
    await exercise(browser, true);
  }
  await checkSite(browser);
  await comparePictures(browser);
  console.log('Passed offline playback, spatial audio, free camera, controls and static site checks.');
} finally {
  await browser.close();
  server.close();
}
