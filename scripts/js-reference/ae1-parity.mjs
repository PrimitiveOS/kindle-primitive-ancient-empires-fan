// Compare CPU-only skirmish games of the original AE1 and ae1-core, step by step.
//
// Usage: node ae1-parity.mjs <AE1-www> <exported-data-dir> <trace-binary> [seeds] [max-steps] [maps|missions]
//
// Missions run with a CPU on both sides, so their scripted steps and endings are compared too.

import { execFileSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const [www, data, trace, seedsArg, maxArg, mapsArg] = process.argv.slice(2);
const MISSIONS = ['c01_regroup', 'c02_friendsAndEnemies', 'c03_escort', 'c04_reinforcements', 'c05_wyvernRescue', 'c06_siege', 'c07_finalAssault'];
const maps = !mapsArg ? ['river', 'islandCross', 'rockyBay'] : mapsArg === 'missions' ? MISSIONS : mapsArg.split(',');
const seeds = Number(seedsArg || 5);
const max = String(maxArg || 30);
const here = path.dirname(fileURLToPath(import.meta.url));
// the same JSON with keys sorted, so key order does not count
const canon = (line) => {
	const sort = (v) => (Array.isArray(v) ? v.map(sort) : v && typeof v === 'object'
		? Object.fromEntries(Object.keys(v).sort().map((k) => [k, sort(v[k])])) : v);
	try { return JSON.stringify(sort(JSON.parse(line))); } catch { return line; }
};
let failed = 0;
let compared = 0;
for (const map of maps) {
	for (let seed = 1; seed <= seeds; seed += 1) {
		const js = execFileSync('node', [path.join(here, 'ae1-reference.mjs'), www, map, String(seed), max], { maxBuffer: 1 << 28 })
			.toString().trim().split('\n').map(canon);
		const rs = execFileSync(trace, [path.join(data, 'maps', map + '.json'), String(seed), max], { maxBuffer: 1 << 28 })
			.toString().trim().split('\n').map(canon);
		compared += 1;
		const n = Math.max(js.length, rs.length);
		let i = 0;
		while (i < n && js[i] === rs[i]) i += 1;
		// where the original throws (a winner with no owner), the port goes on to show the win
		const thrown = i === js.length - 1 && js[i].startsWith('{"error"') && i <= rs.length;
		if (thrown) {
			console.log(`ok   ${map} seed ${seed}: ${i} steps, then the original throws (${JSON.parse(js[i]).error.slice(0, 60)}); the port: ${(rs[i] || '(stops)').slice(0, 60)}`);
		} else if (i === n) {
			const last = JSON.parse(js[js.length - 1]);
			console.log(`ok   ${map} seed ${seed}: ${js.length} steps${last.end !== undefined ? ', winner ' + last.end : ''}`);
		} else {
			failed += 1;
			console.log(`DIFF ${map} seed ${seed} at line ${i + 1} of ${js.length}/${rs.length}`);
			console.log('  js:   ' + (js[i] || '(end)').slice(0, 900));
			console.log('  rust: ' + (rs[i] || '(end)').slice(0, 900));
			if (i > 0) console.log('  before: ' + js[i - 1].slice(0, 900));
		}
	}
}
console.log(`${compared - failed}/${compared} games match`);
process.exit(failed ? 1 : 0);
