// Run a CPU-only skirmish in the original Ancient Empires (AE1) code and print a
// snapshot at every `cpu.run` call, in the format of `ae1-core`'s trace example.
//
// Usage: node ae1-reference.mjs <AE1-www> <mapJsName> <seed> <max-steps>
//
// The original's view is replaced by functions that do nothing, `setTimeout` by
// a virtual clock, and `Math.random` by the same Mulberry32 as `ae2_core::rng`.

import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';

const [www, mapName, seedArg, maxArg] = process.argv.slice(2);
const seed = Number(seedArg || 1) >>> 0;
const maxSteps = Number(maxArg || 20);

const ctx = vm.createContext({ console: { log() {} } });
ctx.window = ctx;
ctx.APP = {};
ctx.document = { documentElement: { clientWidth: 1000, clientHeight: 1000 }, body: { style: {} } };
ctx.Image = class { set src(v) { this._src = v; } get src() { return this._src; } };
ctx.androidAds = { showAd() {} };

// timers on a virtual clock, run in time order, ties in scheduling order
let now = 0;
let seq = 0;
const queue = [];
ctx.setTimeout = (fn, delay) => {
	seq += 1;
	if (typeof fn === 'function') {
		queue.push({ at: now + (delay || 0), seq, fn });
	}
	return seq;
};
ctx.clearTimeout = (id) => {
	const i = queue.findIndex((t) => t.seq === id);
	if (i !== -1) queue.splice(i, 1);
};

vm.runInContext(`
	(function () {
		var state = ${seed};
		Math.random = function () {
			state = (state + 0x6D2B79F5) >>> 0;
			var t = state;
			t = Math.imul(t ^ (t >>> 15), t | 1);
			t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
			return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
		};
	}());
`, ctx);

const load = (f) => vm.runInContext(fs.readFileSync(path.join(www, f), 'utf8'), ctx, { filename: f });
load('js/lang/en.js');
ctx.lang = ctx.langs.en;
load('js/service/util.js');
ctx.APP.BaseView = { extend(proto) { function View() {} View.prototype = proto; return View; } };
// notifications hide at once, so their onHide callbacks (story chains, a mission's end) run
ctx.APP.notificationView = { show(data) { if (data && data.onHide) data.onHide(); }, hideNotification() {}, hideExtraWindows() {} };
ctx.info = { lang: 'en', pushNewMission() {}, get(k) { return this[k]; } };
ctx.APP.BattleMenuView = { prototype: { quitMission() { quit = true; } } };
ctx.APP.units = {};
for (const f of ['units-info', 'base-unit/base-unit', 'archer/archer', 'bones/bones', 'catapult/catapult', 'golem/golem',
	'knight/knight', 'lizard/lizard', 'soldier/soldier', 'spider/spider', 'wisp/wisp', 'wizard/wizard', 'wyvern/wyvern']) {
	load('js/app/unit/' + f + '.js');
}
load('js/app/maps/base-map/base-map.js');
load('js/app/screen/battle/battle-controller.js');
load('js/app/screen/store/store-view.js');
load('js/app/cpu/cpu.js');
load('js/lang/ru.js');
for (const f of ['test-map/map3', 'skirmish/island-cross', 'skirmish/rocky-bay', 'companies/c01_regroup',
	'companies/c02_friend-and-enemies', 'companies/c03_escort', 'companies/c04_reinforcements',
	'companies/c05_wyvern-rescue', 'companies/c06_siege', 'companies/c07_final-assault']) {
	load('js/app/maps/' + f + '.js');
}
// the title screen sets the timers for the speed (3)
ctx.APP.units.info.timer = ctx.APP.units.info.timersBySpeed['3'];

const lines = [];
let controller;
let ended = null;
let quit = false;
let error = null;

const flagsOf = (u) => Object.keys(u.defaultList).map((k) => (u[k] === undefined ? -1 : (u[k] ? 1 : 0)));
function snapshot() {
	const units = Object.keys(controller.units).map((k) => {
		const u = controller.units[k];
		return [u.id, u.type.toLowerCase(), u.x, u.y, u.playerId, u.health, u.level, flagsOf(u), !!u.wasPoisoned, !!u.underWispAura];
	});
	const graves = Object.keys(controller.unitsRIP).map((k) => {
		const g = controller.unitsRIP[k];
		return [g.id, g.x, g.y, g.lifeAfterDeadLength];
	});
	const buildings = Object.keys(controller.buildings).map((k) => {
		const b = controller.buildings[k];
		return [b.x, b.y, b.playerId === undefined ? null : b.playerId];
	});
	return { at: 'run', active: controller.activePlayer.id, step: controller.stepCount, units, graves, buildings,
		gold: controller.players.map((p) => p.gold) };
}

const run = ctx.APP.Cpu.prototype.run;
ctx.APP.Cpu.prototype.run = function () {
	lines.push(snapshot());
	return run.apply(this, arguments);
};

const noop = () => {};
const view = new Proxy({}, {
	get(target, name) {
		if (name === 'hideGoToStore') return () => false;
		if (name === 'endTurn') return () => controller.endTurn();
		if (name === 'endGameAlert') return (result) => { ended = result.winner ? result.winner.id : null; };
		return noop;
	},
});

const map = ctx.APP.maps[mapName];
controller = new ctx.APP.BattleController({
	map,
	players: [
		{ id: 0, gold: 300, type: 'cpu', color: 'blue' },
		{ id: 1, gold: 300, type: 'cpu', color: 'red' },
	],
});
controller.setView(view);
controller.setMap(map);
controller.setMapForView();
try {
	controller.startBattle();
} catch (e) {
	error = String(e);
}

while (!error && ended === null && !quit && controller.stepCount <= maxSteps && queue.length) {
	queue.sort((a, b) => a.at - b.at || a.seq - b.seq);
	const t = queue.shift();
	now = t.at;
	try {
		t.fn();
	} catch (e) {
		// the original throws where a mission's winner has no owner; the port shows the win
		error = String(e);
	}
}
if (ended !== null) {
	lines.push({ end: ended });
}
if (error) {
	lines.push({ error });
}
for (const l of lines) {
	console.log(JSON.stringify(l));
}
