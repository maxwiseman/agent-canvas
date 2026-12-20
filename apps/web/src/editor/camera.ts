import { center, clamp, type Point, type Rect } from "./types";
export type Camera = { x: number; y: number; zoom: number };
export type Size = { w: number; h: number };
export const screen = (p: Point, c: Camera) => ({
	x: c.x + p.x * c.zoom,
	y: c.y + p.y * c.zoom,
});
export const world = (p: Point, c: Camera) => ({
	x: (p.x - c.x) / c.zoom,
	y: (p.y - c.y) / c.zoom,
});
export const mid = (a: Point, b: Point) => ({
	x: (a.x + b.x) / 2,
	y: (a.y + b.y) / 2,
});
export const dist = (a: Point, b: Point) => Math.hypot(b.x - a.x, b.y - a.y);
export function focus(c: Camera, to: number, anchor: Point, position = anchor) {
	const point = world(anchor, c);
	const zoom = clamp(to, 0.01, 16);
	return {
		x: position.x - point.x * zoom,
		y: position.y - point.y * zoom,
		zoom,
	};
}
export function fit(size: Size, area: Rect | null, mobile: boolean): Camera {
	const margin = mobile
		? clamp(size.w * 0.059, 18, 34)
		: clamp(size.w * 0.073, 30, 78);
	const landscape = mobile && size.w > size.h;
	const vertical = mobile ? (landscape ? 185 : 243) : 160;
	const zoom = area
		? clamp(
				Math.min(
					Math.max(32, size.w - margin * 2) / area.w,
					Math.max(32, size.h - vertical) / area.h,
				),
				0.01,
				2,
			)
		: 1;
	const p = area ? center(area) : { x: 0, y: 0 };
	return {
		x: size.w / 2 - p.x * zoom,
		y: size.h / 2 - p.y * zoom - (mobile ? (landscape ? 30 : 32) : 16),
		zoom,
	};
}
export const grips = ["nw", "n", "ne", "e", "se", "s", "sw", "w"] as const;
export type Grip = (typeof grips)[number];
export function resize(b: Rect, handle: Grip, move: Point, ratio: boolean) {
	let w = Math.max(
		1,
		b.w + (handle.includes("w") ? -move.x : handle.includes("e") ? move.x : 0),
	);
	let h = Math.max(
		1,
		b.h + (handle.includes("n") ? -move.y : handle.includes("s") ? move.y : 0),
	);
	if (ratio) {
		if (
			handle === "n" ||
			handle === "s" ||
			(handle.length === 2 && Math.abs(h / b.h - 1) > Math.abs(w / b.w - 1))
		)
			w = (h / b.h) * b.w;
		else h = (w / b.w) * b.h;
	}
	return {
		x: b.x + (handle.includes("w") ? b.w - w : 0),
		y: b.y + (handle.includes("n") ? b.h - h : 0),
		w,
		h,
	};
}
export function within(a: Rect, b: Rect) {
	return (
		b.x + b.w >= a.x && b.x <= a.x + a.w && b.y + b.h >= a.y && b.y <= a.y + a.h
	);
}
