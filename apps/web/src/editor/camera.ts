import type { Point } from "./types";
export type Camera = { x: number; y: number; zoom: number };
export const screen = (p: Point, c: Camera) => ({
	x: c.x + p.x * c.zoom,
	y: c.y + p.y * c.zoom,
});
export const world = (p: Point, c: Camera) => ({
	x: (p.x - c.x) / c.zoom,
	y: (p.y - c.y) / c.zoom,
});
