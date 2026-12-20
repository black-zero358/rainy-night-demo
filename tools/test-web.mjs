// Run with pnpm test:web after building. All network requests in the file://
// pass are disabled. The HTTP pass binds to loopback only, on an ephemeral port.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFile, mkdir } from 'node:fs/promises';
import { createServer } from 'node:http';
import { pathToFileURL } from 'node:url';
import { chromium } from 'playwright';
import { PNG } from 'pngjs';

const out = 'artifacts/checks';
const full = process.argv.includes('--full');
const channel = process.env.BROWSER_CHANNEL || 'chrome';
const fileURL = pathToFileURL('dist/RainyNight.html').href;
const pcm = await readFile('assets/street.pcm');
const pcmHash = createHash('sha256').update(pcm).digest('hex');
const mime = {
  '/': 'text/html; charset=utf-8', '/rainy.js': 'text/javascript', '/main.js': 'text/javascript',
  '/style.css': 'text/css', '/rainy_bg.wasm': 'application/wasm', '/rain.png': 'image/png'
};
const server = createServer(async (req, res) => {
  const url = new URL(req.url, 'http://127.0.0.1').pathname;
  if (!Object.hasOwn(mime, url)) return res.writeHead(404).end();
  const src = url === '/' ? '/index.html' : url;
  try {
    const data = await readFile('dist/web' + src);
    res.writeHead(200, { 'Content-Type': mime[url], 'Content-Length': data.length }).end(data);
  } catch {
    res.writeHead(500).end();
  }
});
function luminance(input) {
  const { width, height, data } = PNG.sync.read(input);
  let sum = 0;
  for (let i = 0; i < data.length; i += 4) sum += data[i] * .299 + data[i+1] * .587 + data[i+2] * .114;
  return sum / (width * height);
}
async function photograph(page, label) {
  const img = await page.screenshot({ path: out + '/' + label + '.png' });
  return luminance(img);
}
async function ready(page, url) {
  await page.goto(url);
  await page.waitForFunction(() => !document.querySelector('#error').hidden ||
    (document.querySelector('#loading').hidden && document.querySelector('#scene').dataset.backend));
  assert.equal(await page.locator('#error pre').textContent(), '');
  // Wait for the first presented frame, including on machines compiling pipelines lazily.
  await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
  return page.locator('#scene').getAttribute('data-backend');
}

async function exercise(browser, gl) {
  const mode = gl ? 'gl' : 'gpu';
  const page = await browser.newPage({ viewport: { width: 1440, height: 810 } });
  const errors = [], external = [];
  page.on('pageerror', err => errors.push(err.message));
  page.on('console', m => { if (m.type() === 'error') errors.push(m.text().slice(0, 500)); });
  page.on('request', req => { if (/^https?:/.test(req.url())) external.push(req.url()); });
  await page.context().setOffline(true);
  const backend = await ready(page, fileURL + '?backend=' + mode);
  console.log(channel, mode, backend);
  if (gl) assert.match(backend, /Gl\b/i);
  assert.equal(await page.locator('#start').isVisible(), true);
  assert.ok(await photograph(page, mode+'-cover') > 16, 'The cover should show illuminated leaves');
  // Observe the same wasm-bindgen methods and Web Audio calls used by the app.
  // This instrumentation is local to Playwright and never shipped in the demo.
  await page.evaluate(() => {
    const check = window.check = { starts: [], stops: 0, frames: [] };
    const night = wasm_bindgen.Night.prototype;
    const render = night.render;
    night.render = function() {
      check.scene = this;
      check.frames.push([performance.now(), this.time()]);
      return render.call(this);
    };
    const source = AudioBufferSourceNode.prototype;
    const begin = source.start, end = source.stop;
    source.start = function(...args) {
      check.audio = this;
      check.starts.push(args);
      return begin.apply(this, args);
    };
    source.stop = function(...args) {
      ++check.stops;
      return end.apply(this, args);
    };
    const createGain = AudioContext.prototype.createGain;
    AudioContext.prototype.createGain = function(...args) {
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
      rate:b.sampleRate, channels:b.numberOfChannels, duration:b.duration, loop:check.audio.loop,
      gain:Math.round(check.gain.gain.value), hash:Array.from(hash, v => v.toString(16).padStart(2, '0')).join('')
    };
  });
  assert.deepEqual(audio, { rate:48000, channels:2, duration:20, loop:true, gain:gl ? 0 : 1, hash:pcmHash });
  await page.keyboard.press('m');
  await page.waitForFunction(g => Math.abs(check.gain.gain.value - g) < .01, gl ? 1 : 0);
  if (!gl) await page.keyboard.press('m');
  await page.keyboard.press('Space');
  await page.waitForFunction(() => !check.scene.running() && check.stops > 0);
  const paused = await page.evaluate(() => check.scene.time());
  await page.keyboard.press('ArrowRight');
  assert.ok(Math.abs(await page.evaluate(() => check.scene.time()) - paused - 1) < .001);
  await page.mouse.move(530, 755);
  await page.mouse.down();
  await page.mouse.move(600, 755, { steps:4 });
  await page.mouse.up();
  assert.ok(Math.abs(await page.evaluate(() => check.scene.time()) - 5) < .001, 'Seek to 5 seconds');
  await page.keyboard.press('s');
  await page.mouse.click(876, 480);
  assert.ok(Math.abs(await page.evaluate(() => check.scene.gain()) - .5) < .01);
  await photograph(page, mode+'-controls');
  await page.keyboard.press('Escape');
  await page.keyboard.press('h');
  await page.waitForFunction(() => check.scene.visible() === 0);
  const still = await photograph(page, mode+'-still');
  assert.ok(still > 19);
  await page.mouse.move(930, 320);
  await page.mouse.wheel(0, -290);
  await page.keyboard.press('0');
  await page.keyboard.press('f');
  await page.waitForFunction(() => document.fullscreenElement !== null);
  await page.keyboard.press('f');
  await page.waitForFunction(() => document.fullscreenElement === null);
  await page.setViewportSize({width:1920,height:1080});
  await page.evaluate(() => { check.frames = []; });
  await page.keyboard.press('r');
  await page.waitForFunction(() => check.scene.running() && check.starts.length >= 2);
  const minimum = full ? 20800 : 2000;
  await page.waitForFunction(t => check.frames.length > 1 && check.frames.at(-1)[0]-check.frames[0][0] > t,
                             minimum, {timeout:50000});
  const stats = await page.evaluate(() => {
    const frames = check.frames.filter((f, i, a) => f[0] - a[0][0] >= 250);
    const seconds = (frames.at(-1)[0] - frames[0][0])/1000;
    const delta = (frames.at(-1)[1] - frames[0][1] + 20) % 20;
    const mse = Math.abs((seconds - delta + 30) % 20 - 10);
    const size = [document.querySelector('#scene').width, document.querySelector('#scene').height];
    return { size, seconds, fps:(frames.length-1)/seconds, clockError:mse, starts:check.starts.length,
             wraps:frames.filter((f,i) => i && frames[i-1][1] - f[1] > 15).length };
  });
  console.log('1080p playback', JSON.stringify(stats));
  assert.deepEqual(stats.size,[1920,1080]);
  assert.ok(stats.clockError < .16);
  assert.equal(stats.starts,2);
  if (full) assert.equal(stats.wraps,1);
  await page.keyboard.press('Space');
  const query = '?backend='+mode+'&motion=0&hide=1&time=';
  await ready(page, fileURL+query+'1.4');
  const day = await photograph(page,mode+'-1.40');
  await ready(page,fileURL+query+'10.8');
  const night = await photograph(page,mode+'-10.80');
  assert.ok(day > 30 && night < 9 && night > 1, 'Passing cars should light the night scene');
  assert.deepEqual(external,[]);
  assert.deepEqual(errors,[]);
  await page.close();
}
async function checkSite(browser) {
  const context = await browser.newContext({ viewport:{width:390,height:844}, deviceScaleFactor:2, hasTouch:true });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', err => errors.push(err.message));
  const site = 'http://127.0.0.1:' + server.address().port + '/';
  const backend = await ready(page, site);
  assert.ok(await photograph(page,'portrait-cover') > 12);
  await page.locator('#muted').tap();
  await page.touchscreen.tap(196,303);
  await page.touchscreen.tap(197,368);
  await page.touchscreen.tap(306,787);
  assert.ok(await photograph(page,'portrait-ui') > 11);
  await page.setViewportSize({width:844,height:390});
  await page.keyboard.press('Space');
  await photograph(page,'landscape');
  assert.deepEqual(errors,[]);
  console.log('Static site, touch and rotation', backend);
  await context.close();
}
await mkdir(out, { recursive:true });
const browser = await chromium.launch({channel, headless:true, args:['--mute-audio']});
try {
  await new Promise((done, fail) => server.once('error',fail).listen(0,'127.0.0.1',done));
  await exercise(browser, false);
  await exercise(browser, true);
  await checkSite(browser);
  console.log('Passed offline playback, stereo PCM, controls and static deployment checks.');
} finally {
  await browser.close();
  server.close();
}
