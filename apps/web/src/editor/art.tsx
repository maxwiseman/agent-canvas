import { memo, type ReactNode } from "react";
import type { Media } from "./io";
import {
	type CanvasDoc,
	type Contour,
	type Layer,
	type Point,
	paint,
} from "./types";

export function pathData(contours: Contour[], w: number, h: number) {
	const p = (pt: Point) => `${pt.x * w} ${pt.y * h}`;
	return contours
		.map((contour) => {
			const v = contour.vertices;
			let d = `M${p(v[0].at)}`;
			for (let i = 1; i < v.length + Number(contour.closed); i++) {
				const a = v[i - 1];
				const b = v[i % v.length];
				const isLine =
					a.at.x === a.outgoing.x &&
					a.at.y === a.outgoing.y &&
					b.incoming.x === b.at.x &&
					b.incoming.y === b.at.y;
				d += isLine
					? `L${p(b.at)}`
					: `C${p(a.outgoing)} ${p(b.incoming)} ${p(b.at)}`;
			}
			return d + (contour.closed ? "Z" : "");
		})
		.join("");
}

type Props = {
	node: Layer;
	doc: CanvasDoc;
	media: Media;
	flat: boolean;
	prefix: string;
	mediaVersion: number;
};
function Shape({ node: n, doc, media, prefix }: Props) {
	const { w, h } = n.bounds;
	const kind = n.kind;
	const style = {
		fill: n.gradient ? `url(#${prefix}-paint)` : paint(doc, n.fill),
		stroke: n.stroke ? paint(doc, n.stroke.ink) : undefined,
		strokeWidth: n.stroke?.width,
		strokeLinecap: "round" as const,
		strokeLinejoin: "round" as const,
	};
	switch (kind.type) {
		case "vector":
			return (
				<path d={pathData(kind.paths, w, h)} fillRule="evenodd" {...style} />
			);
		case "ellipse":
			return <ellipse cx={w / 2} cy={h / 2} rx={w / 2} ry={h / 2} {...style} />;
		case "image":
			return (
				<image
					href={media.image(kind.data_uri)}
					width={w}
					height={h}
					preserveAspectRatio="none"
				/>
			);
		case "text": {
			const x =
				kind.align === "start" ? 0 : kind.align === "center" ? w / 2 : w;
			return (
				<text
					{...style}
					textAnchor={kind.align === "center" ? "middle" : kind.align}
					fontSize={kind.size}
					fontWeight={kind.weight}
					fontStyle={kind.italic ? "italic" : "normal"}
					letterSpacing={kind.tracking}
					fontFamily={`"${kind.family.replaceAll('"', "")}",Arial,Helvetica,sans-serif`}
					xmlSpace="preserve"
				>
					{kind.text.split("\n").map((line, i) => (
						<tspan
							key={`${line}-${i}`}
							x={x}
							y={kind.size * ((i + 0.5) * kind.line_height + 0.32)}
						>
							{line}
						</tspan>
					))}
				</text>
			);
		}
		default:
			return <rect width={w} height={h} rx={n.radius} {...style} />;
	}
}

function Garment({
	node,
	doc,
	prefix,
	children,
}: Props & { children: ReactNode }) {
	const { w, h } = node.bounds;
	const texture =
		node.product === "hoodie" ? "/materials/hoodie.png" : "/materials/tee.png";
	return (
		<>
			<defs>
				<mask
					id={`${prefix}-mask`}
					maskUnits="userSpaceOnUse"
					x={0}
					y={0}
					width={w}
					height={h}
					style={{ maskType: "alpha" }}
				>
					<image
						href={texture}
						width={w}
						height={h}
						preserveAspectRatio="none"
					/>
				</mask>
				<filter
					id={`${prefix}-drape`}
					filterUnits="userSpaceOnUse"
					x={0}
					y={0}
					width={w}
					height={h}
					colorInterpolationFilters="sRGB"
				>
					<feImage
						href={texture}
						x={0}
						y={0}
						width={w}
						height={h}
						preserveAspectRatio="none"
						result="cotton"
					/>
					<feColorMatrix
						in="cotton"
						type="matrix"
						values="0.9 0 0 0 -.34  0 .85 0 0 -.29 0 0 0 0 .5 0 0 0 1 0"
						result="wrinkles"
					/>
					<feDisplacementMap
						in="SourceGraphic"
						in2="wrinkles"
						scale={w * 0.021}
						xChannelSelector="R"
						yChannelSelector="G"
					/>
				</filter>
			</defs>
			<g mask={`url(#${prefix}-mask)`} style={{ isolation: "isolate" }}>
				<rect
					width={w}
					height={h}
					fill={paint(doc, node.fill ?? { rgb: 0xffffff })}
				/>
				<g filter={`url(#${prefix}-drape)`}>{children}</g>
				<image
					href={texture}
					width={w}
					height={h}
					preserveAspectRatio="none"
					style={{ mixBlendMode: "multiply" }}
				/>
				<image
					href={texture}
					width={w}
					height={h}
					preserveAspectRatio="none"
					opacity={0.08}
					style={{ mixBlendMode: "screen" }}
				/>
			</g>
		</>
	);
}
function PaintLayer(props: Props) {
	const { node: n, doc, prefix, flat } = props;
	if (n.hidden) return null;
	const { x, y, w, h } = n.bounds;
	const g = n.gradient;
	const s = n.shadow;
	const clipped = n.clip || n.kind.type === "text" || n.kind.type === "image";
	const garment = n.product === "t_shirt" || n.product === "hoodie";
	const stops = g && (
		<>
			<stop stopColor={paint(doc, n.fill)} />
			<stop offset="1" stopColor={paint(doc, g.end)} />
		</>
	);
	const rad = ((g?.angle ?? 0) * Math.PI) / 180;
	const length =
		(Math.abs(Math.cos(rad)) * w + Math.abs(Math.sin(rad)) * h) / 2;
	const dx = Math.cos(rad) * length;
	const dy = Math.sin(rad) * length;
	const children = n.children?.map((child) => (
		<PaintLayer
			{...props}
			node={child}
			key={child.id}
			prefix={`${prefix}-${child.id}`}
		/>
	));
	return (
		<g
			data-node={n.id}
			opacity={n.opacity}
			transform={`translate(${x} ${y}) rotate(${n.rotation} ${w / 2} ${h / 2})`}
		>
			{(clipped || s || g) && (
				<defs>
					{clipped && (
						<clipPath id={`${prefix}-clip`}>
							<rect width={w} height={h} rx={n.radius} />
						</clipPath>
					)}
					{s && (
						<filter
							id={`${prefix}-shadow`}
							x="-100%"
							y="-100%"
							width="300%"
							height="300%"
							colorInterpolationFilters="sRGB"
						>
							<feDropShadow
								dx={s.offset.x}
								dy={s.offset.y}
								stdDeviation={s.blur * 0.5}
								floodColor={paint(doc, s.ink)}
								floodOpacity={s.opacity}
							/>
						</filter>
					)}
					{g &&
						(g.radial ? (
							<radialGradient id={`${prefix}-paint`}>{stops}</radialGradient>
						) : (
							<linearGradient
								id={`${prefix}-paint`}
								gradientUnits="userSpaceOnUse"
								x1={w / 2 - dx}
								y1={h / 2 - dy}
								x2={w / 2 + dx}
								y2={h / 2 + dy}
							>
								{stops}
							</linearGradient>
						))}
				</defs>
			)}
			<g filter={s ? `url(#${prefix}-shadow)` : undefined}>
				<g clipPath={clipped ? `url(#${prefix}-clip)` : undefined}>
					{garment && !flat ? (
						<Garment {...props}>{children}</Garment>
					) : (
						<>
							{!garment && <Shape {...props} />}
							{children}
						</>
					)}
				</g>
			</g>
		</g>
	);
}
export const Artwork = memo(function Artwork(props: Props) {
	return <PaintLayer {...props} />;
});
