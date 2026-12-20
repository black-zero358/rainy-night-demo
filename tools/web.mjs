import { readFile, writeFile, mkdir, copyFile } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';

const build = process.argv.includes('--compiled');
const dir = 'dist/v2/web';
await mkdir(dir, { recursive:true });
if (!build) {
  const run = (tool, args) => execFileSync(tool, args, { stdio:'inherit' });
  run('cargo', ['build','--locked','--release','--target','wasm32-unknown-unknown','--lib']);
  run('wasm-bindgen', ['--target','no-modules','--no-typescript','--out-dir',dir,'--out-name','rainy',
                      'target/wasm32-unknown-unknown/release/rainy_night.wasm']);
}
for (const file of ['index.html','style.css','main.js']) await copyFile('web/'+file, dir+'/'+file);
await copyFile('assets/rain.png',dir+'/rain.png');

// The offline build inlines the same Wasm module, so file:// works with
// network access disabled, without relaxing file origin restrictions.
const read = (file, encoding='utf8') => readFile(dir + '/' + file, encoding);
const icon=await read('rain.png','base64');
const module=await read('rainy_bg.wasm','base64');
const css=await read('style.css');
const script=async name => '<script>\n'+(await read(name)).replaceAll('</script','<\\/script')+'\n</script>';
const runtime=await script('rainy.js');
const js=await script('main.js');
const html=(await read('index.html'))
  .replace('href="rain.png"',()=>'href="data:image/png;base64,'+icon+'"')
  .replace('<link rel="stylesheet" href="style.css">',()=>'<style>\n'+css+'\n</style>')
  .replace('<script src="rainy.js"></script>',()=>runtime+'\n<script type="application/octet-stream" id="wasm-data">'+module+'</script>')
  .replace('<script src="main.js"></script>',()=>js);
await writeFile('dist/v2/RainyNight.html',html);
await import('./compare.mjs');
console.log('Web application in dist/v2/web and offline demo in dist/v2/RainyNight.html');
