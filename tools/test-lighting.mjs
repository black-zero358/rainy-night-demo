// Native lighting regression checks. Only the self-contained executable is used.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync } from 'node:fs';
import { PNG } from 'pngjs';

const exe = 'dist/v2/RainyNight.exe';
const out = 'artifacts/checks-v2/native';
mkdirSync(out, { recursive: true });

function capture(args) {
  execFileSync(exe, ['--width', '960', '--height', '540', '--preset', 'ultra', ...args],
    { windowsHide: true, stdio: 'inherit' });
}
function luminance(file) {
  const { data, width, height } = PNG.sync.read(readFileSync(file));
  let sum = 0;
  for (let i = 0; i < data.length; i += 4) {
    sum += data[i] * 0.299 + data[i + 1] * 0.587 + data[i + 2] * 0.114;
  }
  return sum / (width * height);
}
function checkRamp(label, start, end, limit, options) {
  const times = Array.from({ length: end - start + 1 }, (_, i) => (start + i) / 60);
  const dir = out + '/' + label;
  capture([...options, '--times', times.join(','), '--capture', dir]);
  const values = times.map(t => luminance(dir + '/' + t.toFixed(2).padStart(5, '0') + '.png'));
  const peak = Math.max(...values.slice(1).map((y, i) => Math.abs(y - values[i])));
  console.log(label, 'max frame-to-frame luminance change', peak.toFixed(2));
  assert.ok(Math.max(...values) - Math.min(...values) > 5, 'A headlamp should enter the shot');
  assert.ok(peak < limit, 'Check the headlamp coverage and flare falloff');
}

// A moving lamp appears from behind a trunk, then enters the top of a moving camera.
checkRamp('avenue', 116, 131, 4, []);
checkRamp('tour', 292, 311, 8, ['--tour']);

// Disabling tissue transmission must not hide the mesh or change its normals.
for (const mode of ['normal', 'depth', 'wire']) {
  const pair = [true, false].map(on => {
    const file = out + '/' + mode + (on ? '-lit' : '-opaque') + '.png';
    capture(['--view', '2', '--time', '4.28', '--still', '--debug', mode,
      ...(on ? [] : ['--opaque-leaves']), '--capture', file]);
    return readFileSync(file);
  });
  assert.ok(pair[0].equals(pair[1]), 'Transmission changed the ' + mode + ' buffer');
}
console.log('Passed native lighting and geometry checks.');
