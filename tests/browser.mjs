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

// The game renders with tonemapping disabled, so lit surfaces stay close to their
// authored colors. Classify broadly enough for the neutral studio backdrop,
// lighting, shading, and soft contact shadow without assuming an exact camera path.
const isBackdrop = (d, i) => {
  const [r, g, b] = [d[i], d[i + 1], d[i + 2]];
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  return min >= 200 && max - min <= 22;
};
// White tiles stand out by brightness, ice tiles by their cooler tint.
const luma = (r, g, b) => r * 0.3 + g * 0.59 + b * 0.11;
const isTileAt = (d, i, x, backdropLuma) => {
  const [r, g, b] = [d[i], d[i + 1], d[i + 2]];
  if (Math.min(r, g, b) < 205 || Math.max(r, g, b) - Math.min(r, g, b) > 24) return false;
  return luma(r, g, b) > backdropLuma[x] + 8 || (b - r >= 10 && b >= 235);
};
// Charcoal base: dark neutral gray including the 33,36,41 charcoal sample, excluding the
// gold bean and the bean's eyes (callers also restrict this to the lower half of the screen).
const isDarkBase = (d, i) => {
  const [r, g, b] = [d[i], d[i + 1], d[i + 2]];
  return Math.min(r, g, b) >= 15 && Math.max(r, g, b) <= 115 && Math.max(r, g, b) - Math.min(r, g, b) <= 32;
};
// Front LED strip on the charcoal base; with the camera slightly off-axis it appears on the right.
const isLed = (d, i) => d[i + 1] >= 110 && d[i + 1] > d[i] * 1.12 && d[i + 1] > d[i + 2] * 1.25;
// Separate the tabby's golden coat from the basketball's red-orange leather.
const isGold = (d, i) => d[i] > 110 && d[i] > d[i + 1] * 1.08 && d[i + 1] > d[i] * 0.53 && d[i + 1] > d[i + 2] * 1.25;

/** Verify the subtle gray studio gradient (lighter on the right) with no leftover cloud puffs. */
function checkBackdrop(png, label, { checkInitial = false }) {
  const { width, height, data } = png;
  const px = (x, y) => { const i = (y * width + x) * 4; return [data[i], data[i + 1], data[i + 2]]; };
  const lumaRgb = ([r, g, b]) => luma(r, g, b);
  const corners = [[4, 4], [width - 5, 4], [4, height - 5], [width - 5, height - 5]];
  assert.ok(corners.every(([x, y]) => isBackdrop(data, (y * width + x) * 4)), `${label}: expected neutral gray studio backdrop at every viewport corner`);
  // Floating blocks cross the side margins, so compare the unobstructed sky above them.
  const left = px(6, 6), right = px(width - 7, 6);
  assert.ok(lumaRgb(right) > lumaRgb(left) + 6, `${label}: expected lighter studio gradient on the right (${lumaRgb(left).toFixed(1)} -> ${lumaRgb(right).toFixed(1)})`);
  if (!checkInitial) return;
  // Only the very top few rows are pure backdrop (the board starts below); reject old cloud puffs there.
  let white = 0;
  for (let y = 0; y < Math.min(12, Math.ceil(height * 0.05)); y++) {
    for (let x = 0; x < width; x++) {
      const i = (y * width + x) * 4;
      if (data[i] >= 250 && data[i + 1] >= 250 && data[i + 2] >= 250) white++;
    }
  }
  assert.ok(white < 20, `${label}: pastel cloud puffs should be gone from the top band (${white}px)`);
}

async function shot(canvas) {
  return PNG.sync.read(await canvas.screenshot({ scale: 'css' }));
}

/** Centroid and bounding box of a color predicate, ignoring the outermost inset pixels (e.g. focus ring). */
function blob(png, predicate, inset = 0) {
  const { width, height, data } = png;
  let count = 0, sx = 0, sy = 0, minX = width, minY = height, maxX = -1, maxY = -1;
  for (let i = 0; i < data.length; i += 4) {
    if (!predicate(data, i)) continue;
    const x = (i / 4) % width, y = Math.floor(i / 4 / width);
    if (x < inset || y < inset || x >= width - inset || y >= height - inset) continue;
    count++; sx += x; sy += y;
    minX = Math.min(minX, x); maxX = Math.max(maxX, x);
    minY = Math.min(minY, y); maxY = Math.max(maxY, y);
  }
  return { count, cx: sx / count, cy: sy / count, minX, minY, maxX, maxY, w: maxX - minX + 1, h: maxY - minY + 1 };
}

/** Count strong adjacent-pixel step edges along a horizontal row; used for checker seams. */
function rowEdges(png, y, x0, x1, backdropLuma) {
  let edges = 0;
  const sum = (x) => { const i = (y * png.width + x) * 4; return png.data[i] + png.data[i + 1] + png.data[i + 2]; };
  for (let x = x0 + 2; x < x1; x++) {
    const i = (y * png.width + x) * 4;
    // Only count seams that sit inside the tile surface (not the tile/backdrop/bean boundary).
    if (!isTileAt(png.data, i, x, backdropLuma) || !isTileAt(png.data, i + 8, x + 2, backdropLuma)) continue;
    if (Math.abs(sum(x) - sum(x + 2)) >= 24) edges++;
  }
  return edges;
}

/** Per-column backdrop luma sampled from the top rows of the studio gradient. */
function backdropColumns(png) {
  const { width, data } = png;
  const out = new Float32Array(width);
  for (let x = 0; x < width; x++) {
    const i = (2 * width + x) * 4;
    out[x] = luma(data[i], data[i + 1], data[i + 2]);
  }
  return out;
}

/** Read the scene: gray studio backdrop, checker platform on charcoal base, and gold bean on it. */
async function readScene(canvas, label, { checkInitial = false } = {}) {
  const png = await shot(canvas);
  const { width, height, data } = png;
  checkBackdrop(png, label, { checkInitial });

  const backdropLuma = backdropColumns(png);
  // Ignore the outer two CSS pixels used by the focus-visible outline.
  const character = blob(png, isGold, 2);
  // Sample broad, nearly white tile interiors, not thin white net strands
  // or blue-gray floating blocks below the court.
  const offset = Math.max(2, Math.round(Math.min(width, height) * 0.006));
  const tiles = blob(png, (d, i) => {
    const x = (i / 4) % width;
    return d[i] >= 220 && isTileAt(d, i, x, backdropLuma)
      && isTileAt(d, i - offset * 4, x - offset, backdropLuma)
      && isTileAt(d, i + offset * 4, x + offset, backdropLuma)
      && isTileAt(d, i + offset * 4 * width, x, backdropLuma);
  });
  // Base only matches in the lower half so the bean's eyes can't masquerade as charcoal.
  const base = blob(png, (d, i) => Math.floor(i / 4 / width) >= height / 2 && isDarkBase(d, i));
  const led = blob(png, isLed);
  assert.ok(tiles.count > 500 && character.count > 80, `${label}: expected ice checker platform and gold character pixels`);
  assert.ok(base.count > 40, `${label}: expected dark charcoal base under the tiles (${base.count}px)`);
  assert.ok(led.count >= 4, `${label}: expected green front LED on the base (${led.count}px)`);
  // The slim charcoal rim sits below the checker top, never above it, and doesn't dominate the scene.
  assert.ok(base.minY >= tiles.minY && base.maxY >= tiles.maxY, `${label}: base should sit below the checker top`);
  assert.ok(base.count < tiles.count, `${label}: charcoal base should stay slim under the checker top (${base.count}/${tiles.count}px)`);
  assert.ok(base.maxX > tiles.minX && base.minX < tiles.maxX && base.maxY > tiles.cy, `${label}: base should be visible under the tiles`);
  // Front LED sits on the base's right half, below the tile centroid.
  assert.ok(led.cy > tiles.cy && led.cx > base.cx, `${label}: green LED should sit on the right of the front base`);
  const slab = { count: tiles.count, cx: tiles.cx, cy: tiles.cy, minX: tiles.minX, minY: tiles.minY, maxX: tiles.maxX, maxY: tiles.maxY, w: tiles.w, h: tiles.h };
  assert.ok(slab.minX > 2 && slab.maxX < width - 3 && slab.minY > 2 && slab.maxY < height - 3, `${label}: platform not framed inside the viewport`);
  assert.ok(character.h > character.w * 0.8, `${label}: character should be upright enough to look like a bean`);
  assert.ok(character.maxY <= slab.maxY + 3 && character.maxY >= slab.minY, `${label}: character/feet base not on the platform`);
  assert.ok(character.cx >= slab.minX && character.cx <= slab.maxX && character.cy <= slab.maxY, `${label}: character outside platform`);
  if (checkInitial) {
    const rim = blob(png, (d, i) => i / 4 / width < height / 3 && d[i] > 145 && d[i] > 2.5 * d[i + 1] && d[i + 2] < 100);
    assert.ok(rim.count > 15 && rim.minY > 0 && rim.cy < tiles.cy, `${label}: expected red hoop above the court`);
    assert.ok(tiles.w > tiles.h * 1.15, `${label}: platform should read wider than tall from the lowered camera (${tiles.w}x${tiles.h})`);
    // Checker seams inside the tile surface (not the silhouette boundary, bean, or backdrop).
    const seamRow = Math.max(0, Math.floor(tiles.minY + tiles.h * 0.16));
    const seamRow2 = Math.min(height - 1, Math.floor(tiles.minY + tiles.h * 0.3));
    const x0 = Math.max(0, Math.floor(tiles.minX + tiles.w * 0.15)), x1 = Math.min(width - 1, Math.floor(tiles.maxX - tiles.w * 0.15));
    const seams = rowEdges(png, seamRow, x0, x1, backdropLuma) + rowEdges(png, seamRow2, x0, x1, backdropLuma);
    assert.ok(seams >= 3, `${label}: expected checker tiles alternating across the unoccluded platform top (${seams} seams)`);
  }
  return { slab, tiles, base, led, character };
}

async function stillAfter(canvas, label, ms, options) {
  await canvas.page().waitForTimeout(ms);
  const a = await readScene(canvas, label, options);
  await canvas.page().waitForTimeout(200);
  const b = await readScene(canvas, label, options);
  assert.ok(Math.hypot(b.character.cx - a.character.cx, b.character.cy - a.character.cy) < 2.5, `${label}: character did not stop moving`);
  return b;
}

/** Drive the character with real keyboard events on the focused canvas. */
async function checkControls(page, canvas, label) {
  await page.keyboard.press('Tab');
  assert.ok(await canvas.evaluate((c) => c.matches(':focus-visible') && getComputedStyle(c).outlineStyle === 'solid'), `${label}: Tab focus outline`);
  await canvas.click();
  assert.ok(await page.evaluate(() => document.activeElement?.id === 'bevy-canvas'), `${label}: canvas not focused`);

  const start = await stillAfter(canvas, `${label} initial`, 150, { checkInitial: true });
  assert.ok(Math.abs(start.character.cx - start.slab.cx) < start.slab.w * 0.12, `${label}: character not centered on platform initially`);
  await page.waitForTimeout(200);
  const late = await readScene(canvas, `${label} stationary`);
  assert.ok(Math.hypot(late.slab.cx - start.slab.cx, late.slab.cy - start.slab.cy) < 0.5, `${label}: platform should be stationary`);

  // Hold D toward the right edge: character first moves right, then slides along the edge with the new camera
  // yaw and stops once settled while held.
  await page.keyboard.down('d');
  assert.equal(await canvas.evaluate((c) => getComputedStyle(c).outlineStyle), 'none', `${label}: WASD should hide focus outline`);
  await page.waitForTimeout(300);
  const moved = await readScene(canvas, `${label} D move`);
  assert.ok(moved.character.cx - start.character.cx > 6, `${label}: D should move character right`);
  assert.ok(Math.abs(moved.character.cy - start.character.cy) < 15, `${label}: D should move horizontally before the edge`);
  // At 11.3° yaw D slides along Z at 2.5 * sin(yaw) ≈ 0.49 units/s.
  // Reaching the corner 1.94 units away takes about four seconds total.
  await page.waitForTimeout(4200);
  const edge = await stillAfter(canvas, `${label} D edge`, 0);
  assert.ok(edge.character.cx - start.character.cx > 30, `${label}: D should carry character toward the right edge`);
  assert.ok(edge.character.cx < edge.slab.maxX, `${label}: character left platform right edge`);
  await page.keyboard.up('d');

  // Release and press A: character moves back left and stops on release.
  await page.keyboard.down('a');
  await page.waitForTimeout(300);
  await page.keyboard.up('a');
  const back = await stillAfter(canvas, `${label} A`, 150);
  assert.ok(edge.character.cx - back.character.cx > 6, `${label}: A should move character left`);
  assert.ok(Math.abs(back.character.cy - edge.character.cy) < 30, `${label}: A should move horizontally`);
  assert.ok(back.character.cx > back.slab.minX, `${label}: character left platform left edge`);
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

/** Measure GPU frame-submission cadence over the full sampling window and log/fail on sustained stalls. */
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
  const fps = (1000 * times.length) / Math.max(elapsed, 1); // full window catches freezes/resizes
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
    const first = await readScene(canvas, label);
    await checkControls(page, canvas, label);
    await measureFrames(page, label);

    const resized = { width: 850, height: 385 };
    await page.setViewportSize(resized);
    await checkLayout(page, resized, `${label} resized`);
    const second = await readScene(canvas, `${label} resized`);

    assert.deepEqual(errors, [], `${label}: console/page errors`);
    assert.ok(wasm.length > 0, `${label}: WASM was not requested`);
    for (const r of wasm) {
      assert.ok(r.path.startsWith(BASE_PATH), `${label}: WASM served outside ${BASE_PATH}: ${r.path}`);
      assert.equal(r.status, 200, `${label}: WASM status ${r.status}`);
      assert.ok(r.type.startsWith('application/wasm'), `${label}: WASM MIME ${r.type}`);
    }
    console.log(`${label}: OK tiles ${first.tiles.count}px base ${first.base.count}px led ${first.led.count}px character ${first.character.count}px, resize OK tiles ${second.tiles.count}px character ${second.character.count}px`);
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
