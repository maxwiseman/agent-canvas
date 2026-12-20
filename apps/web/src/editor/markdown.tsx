import { memo, type ReactNode } from "react";
import type { Engine } from "./types";

type Run = {
	text: string;
	strong: boolean;
	italic: boolean;
	strike: boolean;
	code: boolean;
	url: string | null;
};
type Block = {
	runs: Run[];
	heading: number;
	quote: boolean;
	indent: number;
	marker: string | null;
	divider: boolean;
	code: string | null;
	table: Run[][][];
};

function inline(runs: Run[]) {
	return runs.map(({ text, strong, italic, strike, code, url }, index) => {
		let node: ReactNode = text;
		if (code) node = <code>{node}</code>;
		if (strong) node = <strong>{node}</strong>;
		if (italic) node = <em>{node}</em>;
		if (strike) node = <s>{node}</s>;
		if (url)
			node = (
				<a href={url} target="_blank" rel="noopener noreferrer">
					{node}
				</a>
			);
		return <span key={index}>{node}</span>;
	});
}

function block(b: Block) {
	if (b.divider) return <hr />;
	if (b.table.length)
		return (
			<div className="table-scroll">
				<table>
					<thead>
						<tr>
							{b.table[0]?.map((cell, i) => (
								<th key={i}>{inline(cell)}</th>
							))}
						</tr>
					</thead>
					<tbody>
						{b.table.slice(1).map((row, i) => (
							<tr key={i}>
								{row.map((cell, j) => (
									<td key={j}>{inline(cell)}</td>
								))}
							</tr>
						))}
					</tbody>
				</table>
			</div>
		);
	if (b.code !== null)
		return (
			<div className="code-block">
				{b.code && <small>{b.code}</small>}
				<pre>
					<code>{inline(b.runs)}</code>
				</pre>
			</div>
		);
	const Heading =
		(["p", "h2", "h3", "h4", "h5", "h6", "h6"] as const)[b.heading] ?? "p";
	return <Heading>{inline(b.runs)}</Heading>;
}

// The portable parser only returns styled text. No HTML or remote image requests.
export const Markdown = memo(function Markdown({
	engine,
	text,
	live,
}: {
	engine: Engine;
	text: string;
	live?: boolean;
}) {
	const { blocks } = engine<{ blocks: Block[] }>(null, {
		type: "markdown",
		text,
	});
	return (
		<div
			className="from-agent markdown"
			aria-live={live ? "polite" : undefined}
		>
			{blocks.map((b, i) => {
				const Wrap = b.quote ? "blockquote" : "div";
				return (
					<Wrap
						key={i}
						className={b.indent ? "item" : undefined}
						style={
							b.indent ? { paddingInlineStart: (b.indent - 1) * 16 } : undefined
						}
					>
						{b.indent > 0 && <span className="marker">{b.marker}</span>}
						{block(b)}
					</Wrap>
				);
			})}
		</div>
	);
});
