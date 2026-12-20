// Standalone exercise of the browser bridge using only the local demo.
import { strict as assert } from "node:assert";

import { readFile } from "node:fs/promises";

const { chromium } = await import(
	process.env.PLAYWRIGHT_CORE || "playwright-core"
);
const browser = await chromium.launch({ channel: "chrome", headless: true });
try {
	const page = await browser.newPage({
		viewport: { width: 1320, height: 842 },
		colorScheme: "dark",
	});
	const errors = [];
	page.on("pageerror", (error) => errors.push(error.message));
	page.setDefaultTimeout(15000);
	await page.addInitScript((forceGL) => {
		if (forceGL) Object.defineProperty(navigator, "gpu", { value: undefined });
		window.edits = [];
		document.addEventListener(
			"canvas-change",
			(event) => {
				window.state = JSON.parse(event.detail);
				if (window.state.document) window.edits.push(window.state.document);
			},
			true,
		);
	}, process.argv.includes("--webgl"));
	const port = Number(process.env.PORT ?? 4388);
	const url = `http://127.0.0.1:${port}/demo`;
	const waitForCanvas = () =>
		page.waitForFunction(
			() =>
				window.state?.camera &&
				document.querySelector("#rune-art")?.style.opacity === "1",
		);
	await page.goto(url);
	await waitForCanvas();
	const canvas = page.locator("#rune-art");
	const rect = await canvas.boundingBox();
	const cam = await page.evaluate(() => window.state.camera);
	const x = rect.x + cam.x;
	const y = rect.y + cam.y;
	const click = async (u, v) =>
		page.mouse.dblclick(x + u * cam.zoom, y + v * cam.zoom, { delay: 50 });
	const drag = async (u, v, dx, dy) => {
		const px = x + u * cam.zoom;
		const py = y + v * cam.zoom;
		await page.mouse.move(px, py);
		await page.mouse.down();
		await page.mouse.move(px + dx, py + dy, { steps: 6 });
		await page.mouse.up();
	};
	const undo = async () => {
		const prev = await page.evaluate(() => window.state.generation);
		await page.keyboard.press(
			process.platform === "darwin" ? "Meta+z" : "Control+z",
		);
		await page.waitForFunction((old) => window.state.generation > old, prev);
	};
	// The left edge of the unselected social post should gain a stroke on hover.
	const edge = () =>
		page.screenshot({
			clip: {
				x: Math.floor(x + 792 * cam.zoom) - 3,
				y: Math.floor(y + 90),
				width: 7,
				height: 115,
			},
		});
	await page.mouse.move(x - 15, y + 120);
	await page.evaluate(() => document.fonts.ready);
	const normal = await edge();
	async function expectOutline(visible) {
		for (let i = 0; i < 20; i++) {
			const frame = await edge();
			if (frame.equals(normal) !== visible) return;
			await page.waitForTimeout(50);
		}
		throw new Error(
			visible ? "Missing hover outline" : "Hover outline did not clear",
		);
	}
	await page.mouse.move(x + 818 * cam.zoom, y + 240 * cam.zoom, { steps: 10 });
	await expectOutline(true);
	await page.mouse.move(x - 15, y + 120);
	await expectOutline(false);
	const width = page.getByLabel("W", { exact: true });
	await drag(720, 1020, 18, 12);
	await page.waitForFunction(() => window.edits.length === 1);
	assert(Number(await width.inputValue()) > 720);
	await undo();
	assert.equal(Number(await width.inputValue()), 720);
	await click(215, 100);
	await page.waitForFunction(
		() => window.state.editing && document.activeElement.tagName === "TEXTAREA",
	);
	assert.equal(await page.locator("dialog[open],[role=dialog]").count(), 0);
	await page.keyboard.type("Cancel");
	await page.keyboard.press("Escape");
	await page.waitForFunction(() => !window.state.editing);
	assert.equal(await page.evaluate(() => window.edits.length), 1);
	await page.keyboard.press("Enter");
	await page.waitForFunction(
		() => window.state.editing && document.activeElement.tagName === "TEXTAREA",
	);
	await page.keyboard.type("Rune");
	await page.mouse.click(x + 393, y + cam.zoom * 1080);
	await page.waitForFunction(() => window.edits.length === 2);
	const value = await page.evaluate(
		() =>
			window.edits[1].pages[0].children
				.find((n) => n.id === 20)
				.children.find((n) => n.id === 22).kind.text,
	);
	assert.equal(value, "Rune");
	await undo();
	await page.keyboard.press("r");
	await page.waitForFunction(() => window.state.tool === "rectangle");
	await drag(872, 220, 110, 90);
	await page.waitForFunction(
		() => window.state.tool === "select" && window.edits.length === 3,
	);
	await page
		.locator(".tree-item.chosen")
		.getByText("Rectangle 1", { exact: true })
		.waitFor();
	await page.keyboard.press("Backspace");
	await page.waitForFunction(
		() => window.edits.length === 4 && !window.state.selection.length,
	);
	await page.getByRole("button", { name: "Zoom in", exact: true }).click();
	await page.waitForFunction((z) => window.state.camera.zoom > z, cam.zoom);
	await page.getByText("Pip", { exact: true }).first().click();
	await page.waitForFunction(
		() => document.querySelector("#rune-reference")?.style.opacity === "1",
	);
	await page.locator(".reference-art").click();
	await waitForCanvas();

	// The headless export engine remains available even when Rune cannot start.
	const exportSelection = async () => {
		await page.getByLabel("Export format").selectOption("svg");
		const [download] = await Promise.all([
			page.waitForEvent("download"),
			page
				.getByRole("button", { name: "Export selection", exact: true })
				.click(),
		]);
		const svg = await readFile(await download.path(), "utf8");
		assert.match(svg, /<path/);
		assert.match(svg, /<text/);
		return svg;
	};
	await page.goto(url);
	await waitForCanvas();
	const poster = await exportSelection();
	await page.route("**/rune/board.js*", (route) => route.abort(), { times: 1 });
	await page.goto(url);
	const retry = page.getByRole("button", { name: "Retry", exact: true });
	await retry.waitFor();
	assert.equal(await page.locator(".stage .canvas-art").count(), 0);
	assert.equal(await exportSelection(), poster);
	await page.evaluate(() => {
		window.retried = true;
	});
	await retry.click();
	await waitForCanvas();
	assert(await page.evaluate(() => window.retried));

	await page.addInitScript(() => {
		if (navigator.gpu)
			Object.defineProperty(navigator, "gpu", { value: undefined });
		const getContext = HTMLCanvasElement.prototype.getContext;
		HTMLCanvasElement.prototype.getContext = function (...args) {
			if (args[0].startsWith("webgl")) return null;
			return getContext.apply(this, args);
		};
	});
	await page.goto(url);
	await page.getByText(/Enable WebGPU or WebGL2/).waitFor();
	assert.equal(await page.locator(".stage .canvas-art").count(), 0);
	assert.deepEqual(errors, []);
	console.log("Rune canvas smoke test passed");
} finally {
	await browser.close();
}
