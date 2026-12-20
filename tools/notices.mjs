// Collect exact texts from the locked local dependency sources. Only package
// names, SPDX expressions and license files go into the distribution.
import { execFileSync } from 'node:child_process';
import { readFile, readdir, writeFile, mkdir } from 'node:fs/promises';
import { join, dirname } from 'node:path';

const run = (cmd, args) => execFileSync(cmd, args, { encoding:'utf8', maxBuffer:16*1024*1024 }).trim();
const host = run('rustc',['-vV']).match(/^host: (.+)$/m)[1].trim();
const platform = host.includes('windows') ? host : 'x86_64-pc-windows-gnu';
const packages = new Map();
const blocks = new Map();
const register = (text, name) => {
  const normalized = text.replace(/\r\n/g, '\n').trim();
  if (!blocks.has(normalized)) blocks.set(normalized, new Set());
  blocks.get(normalized).add(name);
};
for (const target of [platform, 'wasm32-unknown-unknown']) {
  const graph = JSON.parse(run('cargo',['metadata','--offline','--locked','--format-version','1',
                                         '--filter-platform', target]));
  for (const pkg of graph.packages) {
    if (pkg.source) packages.set(pkg.name+' '+pkg.version,pkg);
  }
}
const lines = [
  'RAINY NIGHT II / THIRD-PARTY NOTICES',
  '', await readFile('ASSETS.md','utf8'), '',
  'Generated from Cargo.lock for ' + platform + ' and wasm32-unknown-unknown.',
  'This inventory includes build dependencies. Identical texts are grouped together.',
  'Package-specific notices below remain the property of the respective contributors.',
  '', 'Rust standard library: Copyright The Rust Project Contributors, MIT OR Apache-2.0.',
  'https://github.com/rust-lang/rust', '', 'Cargo packages', ''
];
const licenses = join(run('rustc',['--print','sysroot']), 'share', 'doc', 'rust', 'licenses');
let apache;
for (const [name, pkg] of [...packages.entries()].sort(([a],[b]) => a.localeCompare(b, 'en'))) {
  const where = dirname(pkg.manifest_path);
  const entries = await readdir(where, {withFileTypes:true});
  const texts = entries.filter(f => f.isFile() && /^(?:licen[cs]e|copying|copyright|notice|unlicense)/i.test(f.name))
                       .map(f => f.name).sort();
  if (pkg.license_file && !texts.includes(pkg.license_file)) texts.push(pkg.license_file);
  lines.push(name + '  |  ' + (pkg.license || 'See package text') + '  |  https://crates.io/crates/' + pkg.name + '/' + pkg.version);
  for (const file of texts) {
    const text = await readFile(join(where,file),'utf8');
    register(text,name);
    if (pkg.name === 'wgpu' && /apache/i.test(file)) apache = text;
  }
  if (!texts.length && /Apache-2\.0/.test(pkg.license)) pkg.includeApache = true;
}
if (!apache) apache = await readFile(join(licenses,'Apache-2.0.txt'),'utf8');
register(apache,'Rust standard library');
for (const [name,pkg] of packages) if (pkg.includeApache) register(apache,name);
for (const [text,names] of blocks) {
  lines.push('', '-'.repeat(72), [...names].sort().join(', '), '-'.repeat(72), '', text, '');
}
await mkdir('dist/v2/web',{recursive:true});
const output = lines.join('\n');
await writeFile('dist/v2/THIRD_PARTY.txt', output);
await writeFile('dist/v2/web/THIRD_PARTY.txt', output);
console.log(packages.size, 'packages and', blocks.size, 'distinct notices');
