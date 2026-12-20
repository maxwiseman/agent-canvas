import type { Mood } from "./activity";

const palette = [
	0x33dab1, 0xffab48, 0x9789ff, 0xff6f99, 0x50b7ff, 0xc4da39, 0xdd7af8,
	0xff7753,
];
const weights: Record<Mood, number[]> = {
	idle: [0, 0, 0, 0],
	inspect: [1, 0, 0, 0],
	design: [0, 1, 0, 0],
	check: [0, 0, 1, 0],
	reply: [0, 0, 0, 1],
	paused: [0, 0, 0, -1],
};
function compile(gl: WebGL2RenderingContext, type: number, source: string) {
	const shader = gl.createShader(type);
	if (!shader) throw new Error("Shader unavailable");
	gl.shaderSource(shader, source);
	gl.compileShader(shader);
	if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS))
		throw new Error(gl.getShaderInfoLog(shader) ?? "Invalid portrait material");
	return shader;
}

// One context per editor, including when many agent tabs and pins are visible.
// Only the small composited image is copied to each destination canvas.
const maxSide = 256;
async function createAtlas() {
	const surface = document.createElement("canvas");
	surface.width = maxSide;
	surface.height = maxSide;
	const gl = surface.getContext("webgl2", {
		antialias: false,
		depth: false,
		stencil: false,
		alpha: true,
		premultipliedAlpha: true,
		powerPreference: "low-power",
	});
	if (!gl) return;
	const response = await fetch("/materials/portrait.glsl");
	if (!response.ok) throw new Error("Portrait unavailable");
	const source = await response.text();
	const program = gl.createProgram();
	if (!program) return;
	const vertex = compile(
		gl,
		gl.VERTEX_SHADER,
		`#version 300 es
    void main(){
        vec2 p = vec2((gl_VertexID << 1)&2,gl_VertexID&2);
        gl_Position=vec4(p*2.0-1.0,0.0,1.0);
    }`,
	);
	const fragment = compile(
		gl,
		gl.FRAGMENT_SHADER,
		`#version 300 es
    precision highp float;
    uniform vec4 appearance;
    uniform vec4 pose;
    uniform vec4 state;
    out vec4 color;
    ${source}
    void main() {
        vec2 xy=gl_FragCoord.xy / pose.y;
        vec4 c=portrait(vec2(xy.x,1.0-xy.y),appearance,pose,state);
        color=vec4(c.rgb*c.a,c.a);
    }`,
	);
	gl.attachShader(program, vertex);
	gl.attachShader(program, fragment);
	gl.linkProgram(program);
	gl.deleteShader(vertex);
	gl.deleteShader(fragment);
	if (!gl.getProgramParameter(program, gl.LINK_STATUS))
		throw new Error(
			gl.getProgramInfoLog(program) ?? "Unable to link portrait shader",
		);
	// biome-ignore lint/correctness/useHookAtTopLevel: WebGL binds its compiled shader here.
	gl.useProgram(program);
	const look = gl.getUniformLocation(program, "appearance");
	const pose = gl.getUniformLocation(program, "pose");
	const state = gl.getUniformLocation(program, "state");
	surface.addEventListener("webglcontextlost", (ev) => {
		ev.preventDefault();
		atlas = undefined;
	});
	return (
		ctx: CanvasRenderingContext2D,
		seed: number,
		time: number,
		x: number,
		y: number,
		mood: Mood,
	) => {
		if (gl.isContextLost()) return false;
		const side = ctx.canvas.width;
		const c = palette[seed % 8];
		gl.viewport(0, 0, side, side);
		gl.uniform4f(
			look,
			(c >> 16) / 255,
			((c >> 8) & 255) / 255,
			(c & 255) / 255,
			(seed % 997) * 0.94,
		);
		gl.uniform4f(pose, time, side, x, y);
		gl.uniform4fv(state, weights[mood]);
		gl.drawArrays(gl.TRIANGLES, 0, 3);
		ctx.clearRect(0, 0, side, side);
		ctx.drawImage(surface, 0, maxSide - side, side, side, 0, 0, side, side);
		return true;
	};
}
let atlas: ReturnType<typeof createAtlas> | undefined;

// First paint and compatibility fallback when WebGL is disabled.
function fallback(
	ctx: CanvasRenderingContext2D,
	seed: number,
	x: number,
	y: number,
	mood: Mood,
) {
	const c = palette[seed % 8];
	const s = ctx.canvas.width;
	ctx.save();
	ctx.clearRect(0, 0, s, s);
	ctx.scale(s / 100, s / 100);
	const fill = ctx.createRadialGradient(32, 19, 0, 50, 48, 52);
	fill.addColorStop(0, "#ffffff");
	fill.addColorStop(0.34, `#${c.toString(16).padStart(6, "0")}`);
	fill.addColorStop(
		1,
		`rgb(${(c >> 16) * 0.44},${((c >> 8) & 255) * 0.54},${(c & 255) * 0.94})`,
	);
	ctx.beginPath();
	for (let j = 0; j < 81; j++) {
		const a = (j * Math.PI) / 40;
		const r = 41 + 3 * Math.cos(((seed % 3) + 5) * a + seed);
		ctx.lineTo(50 + Math.cos(a) * r, 50 + Math.sin(a) * r);
	}
	ctx.closePath();
	ctx.fillStyle = fill;
	ctx.fill();
	for (const k of [-1, 1]) {
		const ex = 50 + 10 * k + 8 * x;
		const ey = 49 + 6 * y;
		ctx.beginPath();
		ctx.ellipse(ex, ey, 8.25, 11, 0, 0, 7);
		ctx.fillStyle = "#fff";
		ctx.fill();
		ctx.beginPath();
		ctx.ellipse(ex + 1.8 * x, ey + 1.9 * y, 5.5, 7.5, 0, 0, 7);
		ctx.fillStyle = "#101328";
		ctx.fill();
		ctx.beginPath();
		ctx.arc(ex - 1 + 1.8 * x, ey - 3 + 1.9 * y, 1.5, 0, 7);
		ctx.fillStyle = "#fff";
		ctx.fill();
	}
	if (mood === "inspect" || mood === "check" || mood === "design") {
		ctx.beginPath();
		ctx.arc(85, 30, 6, 0, 7);
		ctx.fillStyle = mood === "check" ? "#77d7ff" : "#ffc34a";
		ctx.fill();
	}
	ctx.restore();
}
export function showPortrait(
	canvas: HTMLCanvasElement,
	seed: number,
	size: number,
	mood: Mood,
	animated: boolean,
) {
	const context = canvas.getContext("2d");
	if (!context) return;
	const ctx = context;
	const side = Math.min(
		maxSide,
		Math.ceil(size * Math.min(3, Math.max(2, window.devicePixelRatio))),
	);
	canvas.width = side;
	canvas.height = side;
	const quiet = matchMedia("(prefers-reduced-motion: reduce)");
	const hasMouse = matchMedia("(hover: hover) and (pointer: fine)");
	let running = true;
	let visible = true;
	let scheduled = 0;
	let x = 0;
	let y = 0;
	let last = Number.NEGATIVE_INFINITY;
	let pointer: { x: number; y: number } | undefined;
	let draw: Awaited<ReturnType<typeof createAtlas>>;
	let loading = false;
	function load() {
		if (loading) return;
		loading = true;
		atlas ??= createAtlas().catch((error: unknown) => {
			console.warn("Using the canvas fallback for agent portraits.", error);
			return undefined;
		});
		atlas.then((result) => {
			if (!running) return;
			draw = result;
			refresh();
		});
	}
	function frame(now: number) {
		scheduled = 0;
		if (!running || !visible || document.hidden) return;
		const moving = animated && !quiet.matches && document.hasFocus();
		if (moving) scheduled = requestAnimationFrame(frame);
		if (now - last < 1000 / 32) return;
		let tx = 0;
		let ty = 0;
		if (moving && hasMouse.matches && pointer) {
			const r = canvas.getBoundingClientRect();
			const dx = pointer.x - r.x - r.width / 2;
			const dy = pointer.y - r.y - r.height / 2;
			const m = Math.hypot(dx, dy, 115);
			tx = dx / m;
			ty = dy / m;
		}
		const progress = moving ? Math.min(1, (now - last) / 160) : 1;
		const ease = 1 - (1 - progress) ** 3;
		x += (tx - x) * ease;
		y += (ty - y) * ease;
		last = now;
		if (draw?.(ctx, seed, moving ? now / 1000 : 0, x, y, mood)) {
			canvas.dataset.renderer = "webgl";
		} else {
			fallback(ctx, seed, x, y, mood);
			canvas.dataset.renderer = "canvas";
			if (draw && !atlas) {
				draw = undefined;
				loading = false;
				load();
			}
		}
	}
	function refresh() {
		if (scheduled) cancelAnimationFrame(scheduled);
		last = Number.NEGATIVE_INFINITY;
		frame(performance.now());
	}
	const events = new AbortController();
	const options = { signal: events.signal, passive: true };
	if (animated) {
		quiet.addEventListener("change", refresh, options);
		window.addEventListener(
			"pointermove",
			(ev) => {
				if (ev.pointerType === "mouse" && !quiet.matches && hasMouse.matches)
					pointer = { x: ev.clientX, y: ev.clientY };
			},
			options,
		);
		document.documentElement.addEventListener(
			"pointerleave",
			() => {
				pointer = undefined;
			},
			options,
		);
		window.addEventListener(
			"blur",
			() => {
				pointer = undefined;
				refresh();
			},
			options,
		);
		window.addEventListener("focus", refresh, options);
	}
	document.addEventListener("visibilitychange", refresh, options);
	const observer = new IntersectionObserver((entries) => {
		visible = entries[0].isIntersecting;
		refresh();
	});
	observer.observe(canvas);
	refresh();
	load();
	return () => {
		running = false;
		events.abort();
		observer.disconnect();
		cancelAnimationFrame(scheduled);
	};
}
