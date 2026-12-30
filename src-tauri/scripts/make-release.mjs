#!/usr/bin/env node
// Gathers what goes to the release, from apps that are already built: the files the in-app update
// needs, and those people download by hand (.dmg and the portable zip).
//   npm run build:mac -- --notarize && npm run build:dmg && npm run build:win && npm run release:files
// They go to src-tauri/target/release-files/v<version>. Upload everything there except latest.json
// to the GitHub release of that version first, then put latest.json into the repository.
//
// The signing key stays outside the repository, in ~/.config/patty (PATTY_RELEASE_ENV for another place).
// Without that key no update can reach the apps that are already out.
import { execFileSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

// After a fault that everyone should get rid of: the version that repaired it, such as '0.1.2'. Older
// versions then offer the update by themselves when they start. Leave it in for the releases after it.
const CRITICAL_BELOW = null;

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const target = path.join(root, 'src-tauri/target');
const args = new Set(process.argv.slice(2));
const KNOWN = ['--mac-only', '--not-notarized'];

class ReleaseError extends Error {}
const fail = message => { throw new ReleaseError(message); };
process.on('uncaughtException', e => {
  console.error(e instanceof ReleaseError ? `エラー: ${e.message}` : e);
  process.exit(1);
});
const run = (cmd, argv, options = {}) => execFileSync(cmd, argv, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], ...options }).trim();
for (const a of args) if (!KNOWN.includes(a)) fail(`知らない指定です: ${a} (使えるもの: ${KNOWN.join(' ')})`);

const version = process.env.PATTY_RELEASE_VERSION ?? JSON.parse(fs.readFileSync(path.join(root, 'src-tauri/tauri.conf.json'), 'utf8')).version;
// It becomes part of the name of a folder that is emptied.
if (!/^\d+\.\d+\.\d+$/.test(version)) fail(`版の書き方が違います: ${version}`);
const criticalBelow = process.env.PATTY_RELEASE_CRITICAL ?? CRITICAL_BELOW;
if (criticalBelow !== null) {
  const parts = v => (/^\d+\.\d+\.\d+$/.test(v) ? v.split('.').map(Number) : fail(`版の書き方が違います: ${v}`));
  const [a, b] = [parts(criticalBelow), parts(version)];
  const at = a.findIndex((n, i) => n !== b[i]);
  if (at >= 0 && a[at] > b[at]) fail(`重要な更新の版 (${criticalBelow}) が、出す版 (${version}) より新しくなっています`);
}
const app = process.env.PATTY_RELEASE_APP ?? path.join(target, 'release/bundle/macos/Patty.app');
const pageUrl = process.env.PATTY_RELEASE_PAGE ?? 'https://github.com/smememe/patty/releases/latest';
const baseUrl = process.env.PATTY_RELEASE_BASE ?? `https://github.com/smememe/patty/releases/download/v${version}`;
// Apart from the real ones, so that a build for testing is not uploaded by mistake.
const testing = args.has('--not-notarized');
const out = path.join(target, 'release-files', `${testing ? 'test-' : ''}v${version}`);
const tauriConf = JSON.parse(fs.readFileSync(path.join(root, 'src-tauri/tauri.conf.json'), 'utf8'));

const envFile = process.env.PATTY_RELEASE_ENV ?? path.join(os.homedir(), '.config/patty/.env');
if (!fs.existsSync(envFile)) fail(`更新用の鍵の設定がありません: ${envFile}`);
const keyEnv = Object.fromEntries(fs.readFileSync(envFile, 'utf8').split('\n').filter(l => l.includes('=')).map(l => {
  const at = l.indexOf('=');
  return [l.slice(0, at), l.slice(at + 1)];
}));
for (const k of ['TAURI_SIGNING_PRIVATE_KEY_PATH', 'TAURI_SIGNING_PRIVATE_KEY_PASSWORD']) if (!keyEnv[k]) fail(`${envFile} に ${k} がありません`);

// What is signed must come from the code that is committed now, not from an earlier build of the same version.
const committedAt = Number(run('git', ['-C', root, 'log', '-1', '--format=%ct'])) * 1000;
if (!testing && run('git', ['-C', root, 'status', '--porcelain'])) fail('コミットしていない変更があります');
const checkFresh = file => {
  if (!testing && fs.statSync(file).mtimeMs < committedAt) fail(`最後のコミットより前に作られています。ビルドし直してください: ${file}`);
};

/** The folder of the user who built it must not go out with the program. */
const checkNoHome = file => {
  if (fs.readFileSync(file).includes(os.homedir())) fail(`ビルドした人のフォルダ名が入っています。build:mac か build:win で作り直してください: ${file}`);
};

const checkApp = bundle => {
  if (!fs.existsSync(bundle)) fail(`アプリがありません: ${bundle}`);
  const built = run('plutil', ['-extract', 'CFBundleShortVersionString', 'raw', '-o', '-', path.join(bundle, 'Contents/Info.plist')]);
  if (built !== version) fail(`アプリの版が違います (アプリ ${built} / 設定 ${version})。ビルドし直してください`);
  try {
    run('codesign', ['--verify', '--deep', '--strict', bundle]);
    if (!testing) run('xcrun', ['stapler', 'validate', bundle]);
  } catch (e) {
    fail(`アプリの署名か公証を確認できません: ${e.stderr || e.message}`);
  }
};
checkApp(app);
checkFresh(path.join(app, 'Contents/MacOS/patty'));
checkNoHome(path.join(app, 'Contents/MacOS/patty'));

/** A text of the version information in a Windows program. */
const exeText = (bytes, name) => {
  const key = Buffer.from(`${name}\0`, 'utf16le');
  const info = bytes.indexOf(Buffer.from('VS_VERSION_INFO\0', 'utf16le'));
  const at = info < 0 ? -1 : bytes.indexOf(key, info);
  if (at < 0) return null;
  const text = bytes.subarray(at + key.length, at + key.length + 256).toString('utf16le');
  return text.replace(/^\0+/, '').split('\0')[0].trim();
};
const checkSetup = (setup, program) => {
  for (const file of [setup, program]) {
    if (!fs.existsSync(file)) fail(`Windows のファイルがありません: ${file}`);
    checkFresh(file);
    const found = exeText(fs.readFileSync(file), 'ProductVersion');
    if (found !== version && found !== `${version}.0`) fail(`Windows のファイルの版が違います (${found} / 設定 ${version}): ${file}`);
  }
  checkNoHome(program);
  const exe = fs.readFileSync(program);
  if (exe.readUInt16LE(exe.readUInt32LE(0x3c) + 4) !== 0x8664) fail(`Windows のプログラムが x64 ではありません: ${program}`);
};

/** The same check as in the app, with the key that is built into it. */
const checkSignature = (file, signature) => {
  const lines = text => Buffer.from(text, 'base64').toString('utf8').split('\n');
  const key = Buffer.from(lines(tauriConf.plugins.updater.pubkey)[1], 'base64');
  const [, sigLine, commentLine, globalLine] = lines(signature);
  const sig = Buffer.from(sigLine, 'base64');
  const comment = commentLine.replace(/^trusted comment: /, '').replace(/\r$/, '');
  const publicKey = crypto.createPublicKey({ key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), key.subarray(10)]), format: 'der', type: 'spki' });
  const digest = crypto.createHash('blake2b512').update(fs.readFileSync(file)).digest();
  const good = sig.subarray(0, 2).toString() === 'ED'
    && sig.subarray(2, 10).equals(key.subarray(2, 10))
    && crypto.verify(null, digest, publicKey, sig.subarray(10))
    && crypto.verify(null, Buffer.concat([sig.subarray(10), Buffer.from(comment)]), publicKey, Buffer.from(globalLine, 'base64'));
  if (!good) fail(`配ったアプリの鍵では確かめられない署名です: ${path.basename(file)}`);
  if (!comment.split('\t').includes(`version:${version}`)) fail(`署名に版が入っていません: ${path.basename(file)}`);
};

fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(out, { recursive: true });

const platforms = {};
const add = (name, keys) => {
  const file = path.join(out, name);
  const tauri = path.join(root, 'node_modules/.bin/tauri');
  try {
    run(fs.existsSync(tauri) ? tauri : 'tauri', ['signer', 'sign', '--app-version', version, file], {
      env: {
        PATH: process.env.PATH,
        HOME: process.env.HOME,
        TAURI_SIGNING_PRIVATE_KEY_PATH: keyEnv.TAURI_SIGNING_PRIVATE_KEY_PATH,
        TAURI_SIGNING_PRIVATE_KEY_PASSWORD: keyEnv.TAURI_SIGNING_PRIVATE_KEY_PASSWORD,
      },
    });
  } catch (e) {
    // Not what the command said: it had the key.
    fail(`署名できませんでした (${name}、終了コード ${e.status ?? e.code})。鍵の場所とパスワードを確かめてください`);
  }
  const signature = fs.readFileSync(`${file}.sig`, 'utf8').trim();
  fs.rmSync(`${file}.sig`); // it goes into latest.json
  checkSignature(file, signature);
  for (const key of keys) platforms[key] = { signature, url: `${baseUrl}/${name}` };
};

const arch = run('lipo', ['-archs', path.join(app, 'Contents/MacOS/patty')]).split(' ');
const macKeys = arch.map(a => ({ arm64: 'darwin-aarch64', x86_64: 'darwin-x86_64' })[a] ?? fail(`知らない種類です: ${a}`));
const macName = `Patty_${version}_${arch.length > 1 ? 'universal' : arch[0] === 'arm64' ? 'aarch64' : 'x64'}.app.tar.gz`;
// Without the name of the user who packs it.
run('tar', ['--no-xattrs', '--no-mac-metadata', '--uid', '0', '--gid', '0', '--uname', '', '--gname', '', '-czf', path.join(out, macName), '-C', path.dirname(app), path.basename(app)], { env: { ...process.env, COPYFILE_DISABLE: '1' } });
// What people get is the packed one.
const unpacked = fs.mkdtempSync(path.join(os.tmpdir(), 'patty-release-'));
try {
  run('tar', ['-xzf', path.join(out, macName), '-C', unpacked]);
  checkApp(path.join(unpacked, path.basename(app)));
} finally {
  fs.rmSync(unpacked, { recursive: true, force: true });
}
add(macName, macKeys);

/** Something downloaded by hand: not signed for the update. `madeFrom` must not be newer. */
const addDownload = (file, madeFrom) => {
  if (!fs.existsSync(file)) fail(`配布用のファイルがありません: ${file}`);
  checkFresh(file);
  if (fs.statSync(file).mtimeMs < fs.statSync(madeFrom).mtimeMs) fail(`中身より古いファイルです。作り直してください: ${file}`);
  fs.copyFileSync(file, path.join(out, path.basename(file)));
};
/** The same file without the version in its name: the buttons on the web page point at
 *  releases/latest/download/<name>, so these names must stay the same in every release. */
const addFixedName = (name, fixed) => fs.copyFileSync(path.join(out, name), path.join(out, fixed));
const dmg = path.join(target, 'release/bundle/dmg', `${testing ? 'test-' : ''}${macName.replace(/\.app\.tar\.gz$/, '.dmg')}`);
addDownload(dmg, path.join(app, 'Contents/MacOS/patty'));
if (!testing) {
  try {
    run('xcrun', ['stapler', 'validate', dmg]);
  } catch (e) {
    fail(`.dmg の公証を確認できません: ${e.stderr || e.message}`);
  }
}
addFixedName(path.basename(dmg), 'Patty-Mac.dmg');

if (!args.has('--mac-only')) {
  const winName = `Patty_${version}_x64-setup.exe`;
  const release = path.join(target, 'x86_64-pc-windows-msvc/release');
  const setup = path.join(release, 'bundle/nsis', winName);
  checkSetup(setup, path.join(release, 'patty.exe'));
  fs.copyFileSync(setup, path.join(out, winName));
  add(winName, ['windows-x86_64']);
  addFixedName(winName, 'Patty-Windows-setup.exe');
  const zipName = `Patty_${version}_x64-portable.zip`;
  addDownload(path.join(release, 'bundle/portable', zipName), path.join(release, 'patty.exe'));
  addFixedName(zipName, 'Patty-Windows-portable.zip');
}

fs.writeFileSync(path.join(out, 'latest.json'), `${JSON.stringify({ format: 'padkey-latest', version, ...(criticalBelow !== null && { criticalBelow }), url: pageUrl, platforms }, null, 2)}\n`);
console.log(`${testing ? '試験用' : 'リリース用'}のファイルができました (v${version}):`);
for (const f of fs.readdirSync(out)) console.log(`  ${path.join(out, f)} (${(fs.statSync(path.join(out, f)).size / 1e6).toFixed(1)}MB)`);
