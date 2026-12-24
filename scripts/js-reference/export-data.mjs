// Export the Ancient Empires II web edition's maps and language tables to JSON.
//
// Usage: node export-data.mjs <path-to-AE2-www> <output-dir>
//
// The web edition defines its data as scripts that assign into window.APP.
// They are evaluated in an isolated vm context with only that global.

import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';

const [www, outDir] = process.argv.slice(2);
if (!www || !outDir) {
	console.error('usage: node export-data.mjs <AE2-www-dir> <output-dir>');
	process.exit(2);
}

const context = vm.createContext({});
context.window = context;
context.APP = { languages: {} };

function load(file) {
	vm.runInContext(fs.readFileSync(file, 'utf8'), context, { filename: file });
}

const jsDir = path.join(www, 'js');
const languages = ['en', 'ru', 'es', 'zh'];
for (const lang of languages) {
	load(path.join(jsDir, 'i18n', lang + '.js'));
}

for (const group of ['skirmish', 'mission']) {
	const dir = path.join(jsDir, 'app', 'map', group);
	const files = fs.readdirSync(dir).filter((f) => f.endsWith('.js')).sort();
	for (const f of files) {
		load(path.join(dir, f));
	}
}

const maps = context.APP.maps || {};
const mapDir = path.join(outDir, 'maps');
const langDir = path.join(outDir, 'lang');
fs.mkdirSync(mapDir, { recursive: true });
fs.mkdirSync(langDir, { recursive: true });

const index = [];
for (const key of Object.keys(maps).sort()) {
	const map = maps[key];
	fs.writeFileSync(path.join(mapDir, key + '.json'), JSON.stringify(map));
	const entry = { jsMapKey: key, type: map.type, name: map.name, size: map.size, maxPlayers: map.maxPlayers };
	// localised names, for sorting the lists the way the original does
	for (const lang of languages) {
		if (map['name-' + lang]) {
			entry['name-' + lang] = map['name-' + lang];
		}
	}
	index.push(entry);
}
fs.writeFileSync(path.join(outDir, 'maps.json'), JSON.stringify(index, null, 1));

for (const lang of languages) {
	fs.writeFileSync(path.join(langDir, lang + '.json'), JSON.stringify(context.APP.languages[lang], null, 1));
}

console.log(`exported ${index.length} maps (${index.filter((m) => m.type === 'mission').length} missions) to ${outDir}`);
