// Record how V8's Array.prototype.sort orders arrays under the comparator
// shapes the game uses, so the Rust port in ae2-core/src/jsort.rs can be checked.
//
// Usage: node sort-fixture.mjs > crates/ae2-core/tests/fixtures/v8-sort.json

function mulberry32(a) {
	return function () {
		a |= 0; a = a + 0x6D2B79F5 | 0;
		let t = Math.imul(a ^ a >>> 15, 1 | a);
		t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t;
		return ((t ^ t >>> 14) >>> 0) / 4294967296;
	};
}

function fnv(indices) {
	let h = 0x811c9dc5;
	for (const i of indices) {
		h ^= i & 0xffff;
		h = Math.imul(h, 0x01000193) >>> 0;
		h ^= i >>> 16;
		h = Math.imul(h, 0x01000193) >>> 0;
	}
	return h >>> 0;
}

const sizes = [];
for (let n = 0; n <= 70; n++) sizes.push(n);
sizes.push(100, 127, 128, 129, 200, 333, 500, 1000, 2500);

const cases = [];
let seed = 1;
for (const mode of ['random', 'ternary', 'values']) {
	for (const n of sizes.flatMap((n) => (n <= 70 ? [n, n, n, n] : [n]))) {
		seed += 1;
		const rnd = mulberry32(seed);
		const items = [];
		for (let i = 0; i < n; i++) {
			// values mode: small integers with duplicates, some NaN and Infinity
			const r = rnd();
			let v = Math.floor(rnd() * 9);
			if (r < 0.05) v = NaN; else if (r < 0.1) v = Infinity; else if (r < 0.15) v = -Infinity;
			items.push({ i, v });
		}
		let calls = 0;
		const cmp = {
			random: () => { calls++; return 0.5 - rnd(); },
			ternary: () => { calls++; return Math.floor(rnd() * 3) - 1; },
			values: (a, b) => { calls++; return a.v - b.v; },
		}[mode];
		items.sort(cmp);
		cases.push({ mode, n, seed, calls, hash: fnv(items.map((x) => x.i)) });
	}
}

process.stdout.write(JSON.stringify({ generator: 'mulberry32', cases }, null, 0) + '\n');
