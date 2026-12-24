// Compare CPU-only battles between the original JavaScript and ae2-core.
//
// Usage:
//   node parity.mjs --www <AE2-www> --data <exported-data-dir> --bin <ae2-core trace example>
//                   [--maps key1,key2 | --all | --missions] [--seeds 1,2] [--difficulty hard] [--turns 20]
//                   [--out <dir for mismatching traces>]
//
// Each battle fills every player slot with a CPU on its own team.

import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { runReference, skirmishPlayers } from './reference.mjs';

const argv = process.argv.slice(2);
const arg = (name, fallback) => {
	const i = argv.indexOf('--' + name);
	return i === -1 ? fallback : argv[i + 1];
};
const www = arg('www');
const data = arg('data');
const bin = arg('bin');
const out = arg('out');
const turns = Number(arg('turns', '20'));
const seeds = arg('seeds', '1').split(',').map(Number);
const difficulties = arg('difficulty', 'hard').split(',');
const index = JSON.parse(fs.readFileSync(path.join(data, 'maps.json'), 'utf8'));
let keys = argv.includes('--all')
	? index.filter((m) => m.type === 'skirmish').map((m) => m.jsMapKey)
	: argv.includes('--missions')
	? index.filter((m) => m.type === 'mission').map((m) => m.jsMapKey)
	: arg('maps', 'skirmish_001_001').split(',');

function firstDifference(a, b, where = '') {
	if (typeof a !== typeof b || Array.isArray(a) !== Array.isArray(b) || (a === null) !== (b === null)) {
		return `${where}: ${JSON.stringify(a)} vs ${JSON.stringify(b)}`;
	}
	if (a && typeof a === 'object') {
		const ks = new Set([...Object.keys(a), ...Object.keys(b)]);
		for (const k of ks) {
			const d = firstDifference(a[k], b[k], `${where}.${k}`);
			if (d) return d;
		}
		return null;
	}
	return a === b ? null : `${where}: ${JSON.stringify(a)} vs ${JSON.stringify(b)}`;
}

let passed = 0;
let failed = 0;
const started = Date.now();
for (const key of keys) {
	const mapPath = path.join(data, 'maps', key + '.json');
	const map = JSON.parse(fs.readFileSync(mapPath, 'utf8'));
	for (const difficulty of difficulties) {
		for (const seed of seeds) {
			// missions start as the original starts them (skirmish-setup-map.js): 500 gold, the map's
			// unit limit, blue against red; both sides are CPUs here, so the scripts run without a person
			const mission = map.type === 'mission';
			const opts = {
				jsMapKey: key, map, mapPath, seed, difficulty, maxTurns: turns,
				money: mission ? 500 : 1000,
				unitLimit: mission ? map.unitLimit : 20,
				players: mission
					? [{ teamNumber: 1, id: 0, type: 'cpu', color: 'blue' }, { teamNumber: 2, id: 1, type: 'cpu', color: 'red' }]
					: skirmishPlayers(map.maxPlayers, []),
			};
			const js = runReference({ ...opts, www });
			const rs = spawnSync(bin, [], { input: JSON.stringify({ ...opts, map: undefined }), maxBuffer: 1 << 30 });
			const label = `${key} seed=${seed} ${difficulty}`;
			if (rs.status !== 0) {
				failed += 1;
				console.log(`FAIL ${label}: rust exited ${rs.status}\n${rs.stderr}`);
				continue;
			}
			const rust = JSON.parse(rs.stdout.toString()).trace;
			let diff = null;
			let at = -1;
			const n = Math.max(js.trace.length, rust.length);
			for (let i = 0; i < n; i++) {
				diff = firstDifference(js.trace[i], rust[i]);
				if (diff) { at = i; break; }
			}
			if (!diff && js.error) {
				diff = `javascript error: ${js.error.split('\n')[0]}`;
			}
			if (diff) {
				failed += 1;
				console.log(`FAIL ${label}: step ${at} of ${n} (${js.trace[at]?.at ?? '-'} turn ${js.trace[at]?.turnCount ?? '-'}): ${diff}`);
				if (out) {
					fs.mkdirSync(out, { recursive: true });
					fs.writeFileSync(path.join(out, `${key}-${seed}-${difficulty}.json`), JSON.stringify({ at, js: js.trace, rust, error: js.error }));
				}
			} else {
				passed += 1;
				const last = js.trace[js.trace.length - 1];
				console.log(`ok   ${label}: ${n} steps, turn ${last?.turnCount}, units ${last?.units.length}${last?.isEndGame ? ', game over' : ''}`);
			}
		}
	}
}
console.log(`\n${passed} matched, ${failed} differed (${((Date.now() - started) / 1000).toFixed(1)} s)`);
process.exit(failed ? 1 : 0);
