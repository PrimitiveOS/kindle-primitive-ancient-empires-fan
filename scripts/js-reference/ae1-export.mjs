// Export the Ancient Empires (AE1) web edition's maps, language tables and terrain tiles.
//
// Usage: node ae1-export.mjs <path-to-AE1-www> <output-dir>
//
// The web edition defines its data as scripts that assign into window.APP and
// window.langs; they are evaluated in an isolated vm context. The terrain tiles
// live in base-map.js as data URIs and are written out as PNG files.

import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';

const [www, outDir] = process.argv.slice(2);
if (!www || !outDir) {
	console.error('usage: node ae1-export.mjs <AE1-www-dir> <output-dir>');
	process.exit(2);
}

const context = vm.createContext({});
context.window = context;
context.APP = {};
context.document = { documentElement: {}, body: { style: {} } };
context.Image = class {
	set src(v) { this._src = v; }
	get src() { return this._src; }
};

function load(file) {
	vm.runInContext(fs.readFileSync(path.join(www, file), 'utf8'), context, { filename: file });
}

load('js/lang/en.js');
load('js/lang/ru.js');
context.lang = context.langs.en;
load('js/app/maps/base-map/base-map.js');
// the order of index.html: test map 3, the skirmish maps, then the campaign
for (const f of [
	'js/app/maps/test-map/map3.js',
	'js/app/maps/skirmish/island-cross.js',
	'js/app/maps/skirmish/rocky-bay.js',
	'js/app/maps/companies/c01_regroup.js',
	'js/app/maps/companies/c02_friend-and-enemies.js',
	'js/app/maps/companies/c03_escort.js',
	'js/app/maps/companies/c04_reinforcements.js',
	'js/app/maps/companies/c05_wyvern-rescue.js',
	'js/app/maps/companies/c06_siege.js',
	'js/app/maps/companies/c07_final-assault.js',
]) {
	load(f);
}

const mapDir = path.join(outDir, 'maps');
const langDir = path.join(outDir, 'lang');
const tileDir = path.join(outDir, 'tiles');
for (const d of [mapDir, langDir, tileDir]) {
	fs.mkdirSync(d, { recursive: true });
}

const index = [];
for (const [key, map] of Object.entries(context.APP.maps)) {
	const data = {
		jsName: map.jsName || key,
		type: map.type,
		name: map.name,
		missionNumber: map.missionNumber || null,
		size: map.size,
		units: map.units,
		buildings: map.buildings,
		// keep the original key order: the original iterates it when drawing
		terrain: Object.entries(map.terrain || {}),
		availableUnits: map.availableUnits || null,
	};
	fs.writeFileSync(path.join(mapDir, data.jsName + '.json'), JSON.stringify(data));
	index.push({ jsName: data.jsName, type: data.type, name: data.name, missionNumber: data.missionNumber, size: data.size });
}
fs.writeFileSync(path.join(outDir, 'maps.json'), JSON.stringify(index, null, 1));

for (const lang of ['en', 'ru']) {
	fs.writeFileSync(path.join(langDir, lang + '.json'), JSON.stringify(context.langs[lang], null, 1));
}

const tile = context.APP.map.tile;
const writeTile = (name, src) => {
	const b64 = src.replace(/^data:image\/png;base64,/, '');
	fs.writeFileSync(path.join(tileDir, name + '.png'), Buffer.from(b64, 'base64'));
};
for (const type of context.APP.map.terrainTypes) {
	writeTile(type, tile[type].src);
}
for (const [n, angle] of Object.entries(tile.angle)) {
	writeTile('angle-' + n, angle.src);
}

console.log(`exported ${index.length} maps (${index.filter((m) => m.type === 'mission').length} missions) to ${outDir}`);
