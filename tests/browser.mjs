// npm run check builds the release into target/web-check. Override with DIST_DIR to test another build.
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';
import { chromium } from 'playwright-core';
import { PNG } from 'pngjs';

const DIST_DIR = resolve(process.env.DIST_DIR ?? join(dirname(fileURLToPath(import.meta.url)), '..', 'target', 'web-check'));
const BASE_PATH = '/bevy_game/';
const GZIP_WASM_MAX_BYTES = 3.5 * 1024 * 1024;
// README target: 60 fps, p95 frame interval <= 20 ms. Headless scheduling is noisy, so log
// against the target and fail only on obvious sustained stalls.
const MIN_FPS = 30;
const MAX_P95_MS = 50;
const MIME = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.wasm': 'application/wasm' };

/** Load regular html/js/wasm files (skipping dotfiles and symlinks) into an exact allowlist. */
function loadDist() {
  const files = new Map();
  for (const entry of readdirSync(DIST_DIR, { withFileTypes: true })) {
    const ext = extname(entry.name);
    if (!entry.isFile() || entry.name.startsWith('.') || !(ext in MIME)) continue;
    files.set(entry.name, readFileSync(join(DIST_DIR, entry.name)));
  }
  assert.ok(files.has('index.html'), `no index.html in ${DIST_DIR}`);
  const wasm = [...files].filter(([name]) => name.endsWith('.wasm'));
  assert.equal(wasm.length, 1, `expected one release WASM in ${DIST_DIR}, got ${wasm.length}`);
  return files;
}

function checkWasmGzipSize(files) {
  const [name, bytes] = [...files].find(([name]) => name.endsWith('.wasm'));
  const gzipped = gzipSync(bytes, { level: 9 }).length;
  const mb = (gzipped / 1024 / 1024).toFixed(2);
  console.log(`Gzip WASM ${name}: ${mb} MiB (limit 3.50 MiB)`);
  assert.ok(gzipped <= GZIP_WASM_MAX_BYTES, `gzip WASM ${mb} MiB exceeds 3.50 MiB limit`);
}

/** Serve the preloaded files read-only at exactly /bevy_game/<name> on an ephemeral loopback port. */
async function startServer(files) {
  const server = createServer((req, res) => {
    const send = (status, body = '', headers = {}) => res.writeHead(status, { 'content-type': 'text/plain', ...headers }).end(body);
    if (req.method !== 'GET' && req.method !== 'HEAD') return send(405, 'method not allowed', { allow: 'GET, HEAD' });
    let path;
    try {
      // URL normalizes dot segments; exact allowlist lookup rejects anything except /bevy_game/<known file>.
      path = new URL(req.url, 'http://localhost').pathname;
    } catch {
      return send(400, 'bad request');
    }
    if (path === BASE_PATH.slice(0, -1)) return send(302, '', { location: BASE_PATH });
    const name = path.startsWith(BASE_PATH) ? path.slice(BASE_PATH.length) || 'index.html' : null;
    const body = name !== null ? files.get(name) : undefined;
    if (!body) return send(404, 'not found');
    send(200, req.method === 'HEAD' ? '' : body, { 'content-type': MIME[extname(name)], 'content-length': body.length, 'cache-control': 'no-cache' });
  });
  await new Promise((ok, fail) => server.once('error', fail).listen(0, '127.0.0.1', ok));
  return {
    url: `http://127.0.0.1:${server.address().port}${BASE_PATH}`,
    close: () => new Promise((ok) => { server.closeAllConnections(); server.close(ok); }),
  };
}

/** Test-only init script: timestamp GPUQueue.submit (coalesced per tick) to measure real frames. */
function instrumentFrames() {
  window.__submits = [];
  if (!globalThis.GPUQueue) return;
  const submit = GPUQueue.prototype.submit;
  GPUQueue.prototype.submit = function (...args) {
    const now = performance.now();
    if (now - (window.__submits.at(-1) ?? -Infinity) > 4) window.__submits.push(now);
    return submit.apply(this, args);
  };
}

const isAmber = (d, i) => d[i] > 100 && d[i] > d[i + 1] * 1.12 && d[i + 1] > d[i + 2] * 1.2;

async function shot(canvas) {
  return PNG.sync.read(await canvas.screenshot({ scale: 'css' }));
}

/** Wait for two frames of the canvas: assert amber cube is rendered and changes (rotation). */
async function readRotatingCube(canvas, label) {
  const first = await shot(canvas);
  await canvas.page().waitForTimeout(500);
  const second = await shot(canvas);
  const { width, height } = second;
  assert.equal(first.width, width);
  assert.equal(first.height, height);
  let amber = 0;
  let changed = 0;
  let radius = 0;
  for (let i = 0; i < second.data.length; i += 4) {
    const a = isAmber(first.data, i), b = isAmber(second.data, i);
    if (b) {
      amber++;
      const x = (i / 4) % width, y = Math.floor(i / 4 / width);
      radius = Math.max(radius, Math.abs(x - width / 2), Math.abs(y - height / 2));
    }
    changed += Number(a !== b);
  }
  assert.ok(radius < Math.min(width, height) * 0.4, `${label}: cube not framed inside the viewport`);
  assert.ok(amber > 200, `${label}: expected amber cube pixels, found ${amber}`);
  assert.ok(changed > 50, `${label}: expected rotating cube pixels to change, found ${changed}`);
  return { amber, changed };
}

async function checkLayout(page, viewport, label) {
  const canvas = page.locator('canvas');
  // Bevy resizes the backing store on a later frame than the CSS viewport change.
  await page.waitForFunction(({ width, height }) => {
    const c = document.querySelector('canvas');
    return c.width === width && c.height === height;
  }, viewport, { timeout: 10_000 });
  assert.deepEqual(await canvas.boundingBox(), { x: 0, y: 0, ...viewport }, `${label}: full-page canvas`);
  const pageSize = await page.evaluate(() => ({
    width: document.documentElement.scrollWidth,
    height: document.documentElement.scrollHeight,
  }));
  assert.deepEqual(pageSize, viewport, `${label}: no page overflow`);
  return canvas;
}

/** Measure GPU frame-submission cadence over the full sampling window and log/or fail on sustained stalls. */
async function measureFrames(page, label, durationMs = 3000) {
  const { times, elapsed } = await page.evaluate(async (ms) => {
    const start = window.__submits.length;
    const t0 = performance.now();
    await new Promise((ok) => setTimeout(ok, ms));
    return { times: window.__submits.slice(start), elapsed: performance.now() - t0 };
  }, durationMs);
  assert.ok(times.length > 10, `${label}: only ${times.length} frame submissions in ${Math.round(elapsed)} ms`);
  const gaps = times.slice(1).map((t, i) => t - times[i]);
  gaps.sort((a, b) => a - b);
  const p95 = gaps[Math.floor((gaps.length - 1) * 0.95)];
  const fps = (1000 * times.length) / Math.max(elapsed, 1); // frames over the full sampling window catches freezes
  const timing = { fps: Number(fps.toFixed(1)), p95Ms: Number(p95.toFixed(1)), maxMs: Number(gaps.at(-1).toFixed(1)), frames: times.length, windowMs: Math.round(elapsed) };
  console.log(`${label}: frames ${JSON.stringify(timing)} (target 60 fps, p95 <= 20 ms; faster displays may exceed)`);
  assert.ok(fps >= MIN_FPS, `${label}: observed ${timing.fps} fps over ${timing.windowMs} ms is below ${MIN_FPS} fps`);
  assert.ok(p95 <= MAX_P95_MS, `${label}: p95 frame interval ${timing.p95Ms} ms exceeds sustained limit ${MAX_P95_MS} ms`);
}

function watch(page, errors, wasm) {
  page.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(`console: ${m.text()}`); });
  page.on('response', (r) => {
    if (new URL(r.url()).pathname.endsWith('.wasm')) wasm.push({ path: new URL(r.url()).pathname, status: r.status(), type: r.headers()['content-type'] ?? '' });
  });
}

async function checkGamePage(browser, url, [label, viewport, deviceScaleFactor]) {
  const page = await browser.newPage({ viewport, deviceScaleFactor });
  const errors = [], wasm = [];
  try {
    watch(page, errors, wasm);
    await page.addInitScript(instrumentFrames);
    await page.goto(url);
    await page.waitForFunction(() => window.__submits.length > 10 || document.querySelector('#message')?.textContent, undefined, { timeout: 30_000 });
    assert.equal((await page.locator('#message').textContent()).trim(), '', `${label}: game showed an error message`);
    await page.waitForTimeout(500);

    const canvas = await checkLayout(page, viewport, label);
    const first = await readRotatingCube(canvas, label);
    await measureFrames(page, label);

    const resized = { width: 850, height: 385 };
    await page.setViewportSize(resized);
    await checkLayout(page, resized, `${label} resized`);
    const second = await readRotatingCube(canvas, `${label} resized`);

    assert.deepEqual(errors, [], `${label}: console/page errors`);
    assert.ok(wasm.length > 0, `${label}: WASM was not requested`);
    for (const r of wasm) {
      assert.ok(r.path.startsWith(BASE_PATH), `${label}: WASM served outside ${BASE_PATH}: ${r.path}`);
      assert.equal(r.status, 200, `${label}: WASM status ${r.status}`);
      assert.ok(r.type.startsWith('application/wasm'), `${label}: WASM MIME ${r.type}`);
    }
    console.log(`${label}: OK ${JSON.stringify(first)}, resize OK ${JSON.stringify(second)}`);
  } finally {
    await page.close();
  }
}

async function checkUnsupportedGpu(browser, url, mode) {
  const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
  const errors = [], wasm = [];
  try {
    page.on('pageerror', (e) => errors.push(e.message));
    page.on('request', (r) => { if (r.url().endsWith('.wasm')) wasm.push(r.url()); });
    await page.addInitScript((which) => {
      Object.defineProperty(navigator, 'gpu', {
        configurable: true,
        value: which === 'missing' ? undefined
          : { requestAdapter: async () => { if (which === 'rejected') throw new Error('adapter request rejected'); return null; } },
      });
    }, mode);
    await page.goto(url);
    await page.locator('#message').waitFor({ state: 'visible', timeout: 5000 });
    await page.getByText(/WebGPU/i).first().waitFor({ timeout: 5000 });
    await page.waitForTimeout(200);
    assert.deepEqual(wasm, [], `${mode}: WASM must not be requested without a GPU adapter`);
    assert.deepEqual(errors, [], `${mode}: page errors`);
    console.log(`unsupported GPU (${mode}): OK — explanation shown, no WASM request`);
  } finally {
    await page.close();
  }
}

async function main() {
  const files = loadDist();
  checkWasmGzipSize(files);
  const server = await startServer(files);
  let browser;
  try {
    browser = await chromium.launch({
      channel: 'chrome',
      headless: true,
      args: ['--disable-backgrounding-occluded-windows', '--disable-renderer-backgrounding'],
    });
    for (const view of [['desktop', { width: 1440, height: 900 }, 2], ['mobile', { width: 390, height: 844 }, 3]]) {
      await checkGamePage(browser, server.url, view);
    }
    for (const mode of ['missing', 'nullAdapter', 'rejected']) await checkUnsupportedGpu(browser, server.url, mode);
    console.log('Browser checks passed.');
  } finally {
    await browser?.close().catch(() => {});
    await server.close();
  }
}

// Always clean up server/browser on errors (main's finally); report failures via exit code.
try {
  await main();
} catch (error) {
  console.error(error);
  process.exitCode = 1;
}
