// Run the original Ancient Empires II battle model headlessly.
//
// The game's own model, unit, CPU and store scripts are evaluated in an
// isolated vm context. The view is a stub whose animations finish at once,
// timers run from a queue in order, and Math.random is a seeded Mulberry32,
// so a battle is reproducible and can be compared with ae2-core.

import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';

const MULBERRY = `function (a) {
	return function () {
		a |= 0; a = a + 0x6D2B79F5 | 0;
		var t = Math.imul(a ^ a >>> 15, 1 | a);
		t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t;
		return ((t ^ t >>> 14) >>> 0) / 4294967296;
	};
}`;

const SCRIPTS = [
	'lib/underscore.js',
	'lib/backbone.js',
	'services/util.js',
	'app/map/map.js',
	'app/model/building.js',
	'app/model/unit/master-unit.js',
	'app/model/unit/base-unit.js',
	...[
		'archer', 'catapult', 'crystal', 'demon-lord', 'dire-wolf', 'dragon', 'elemental', 'galamar', 'golem',
		'saeth-heavens-fury', 'saeth', 'skeleton', 'soldier', 'sorceress', 'valadorn', 'wisp',
	].map((n) => `app/model/unit/unit-${n}.js`),
	'app/model/battle.js',
	'app/cpu/scenario.js',
	'app/cpu/cpu.js',
	'app/view/unit-store.js',
];

function syncDeferredSource() {
	return `function Deferred() {
		var done = false, value, callbacks = [];
		var d = {
			resolve: function (v) {
				if (done) { return d; }
				done = true; value = v;
				callbacks.splice(0).forEach(function (f) { f(value); });
				return d;
			},
			reject: function () { return d; },
			done: function (f) { if (done) { f(value); } else { callbacks.push(f); } return d; },
			fail: function () { return d; },
			always: function (f) { return d.done(f); },
			then: function (f) {
				var next = Deferred();
				d.done(function (v) {
					var r = f ? f(v) : v;
					if (r && typeof r.then === 'function') { r.then(function (x) { next.resolve(x); }); }
					else { next.resolve(r); }
				});
				return next;
			},
			promise: function () { return d; }
		};
		return d;
	}`;
}

export function snapshotSource() {
	return `function (model, at) {
		var active = model.get('activePlayer');
		var nn = function (v) { return v === undefined ? null : v; };
		return {
			at: at,
			turnCount: model.get('turnCount'),
			circleCount: model.get('circleCount'),
			activePlayer: active ? active.id : null,
			isEndGame: Boolean(model.get('isEndGame')),
			players: model.get('players').map(function (p) {
				return { id: p.id, money: p.money, team: p.teamNumber,
					commander: [Boolean(p.commander.isLive), nn(p.commander.name), p.commander.xp || 0, p.commander.deadCount || 0] };
			}),
			units: model.get('units').map(function (u) {
				return [u.get('id'), u.get('type'), u.get('x'), u.get('y'), nn(u.get('ownerId')), nn(u.get('teamNumber')),
					u.get('color'), u.get('health'), u.get('xp'), u.get('level'), Boolean(u.get('isActive')),
					Boolean(u.get('didMove')), u.get('poisonCount'), Boolean(u.get('underWispAura'))];
			}),
			buildings: model.get('buildings').map(function (b) {
				return [b.type, b.x, b.y, b.state === 'destroyed', nn(b.ownerId), nn(b.teamNumber)];
			}),
			graves: model.get('graves').map(function (g) { return [g.x, g.y, g.currentTime]; })
		};
	}`;
}

/**
 * Play a battle in the original code.
 * opts: { www, map (object), jsMapKey, seed, difficulty, money, unitLimit, players, maxTurns }
 * Returns { trace, error }.
 */
export function runReference(opts) {
	const jsDir = path.join(opts.www, 'js');
	const ctx = vm.createContext({ console });
	ctx.window = ctx;
	vm.runInContext(`
		var document = { documentElement: { style: {}, clientWidth: 320, clientHeight: 480 },
			querySelector: function () { return { style: {} }; } };
		var APP = { BB: {}, bb: {} };
		var log = function () {};
		Math.random = (${MULBERRY})(${opts.seed >>> 0});
		var __timers = [];
		var setTimeout = function (f) { __timers.push(f); return __timers.length; };
		var clearTimeout = function () {};
		var Deferred = ${syncDeferredSource()};
		var $ = { Deferred: Deferred };
		var jQuery = $;
		APP.BB.BaseView = {
			extend: function (proto) { return { prototype: proto }; },
			prototype: { util: { copyJSON: function (o) { return JSON.parse(JSON.stringify(o)); } } }
		};
	`, ctx);

	for (const s of SCRIPTS) {
		vm.runInContext(fs.readFileSync(path.join(jsDir, s), 'utf8'), ctx, { filename: s });
	}

	ctx.__opts = opts;
	ctx.__map = JSON.parse(JSON.stringify(opts.map));
	return vm.runInContext(`(function () {
		var opts = __opts;
		var settings = { difficult: opts.difficulty, autoSave: 'off', confirmMove: 'off', confirmAttack: 'off', confirmTurn: 'off' };
		APP.info = { get: function (k) { return settings[k]; }, set: function (k, v) { settings[k] = v; }, actionTime: function () { return 0; } };
		APP.soundMaster = { play: function () {} };
		APP.androidAds = { showAd: function () {} };
		APP.lang = { get: function (k) { return k; } };
		APP.map.db = { openMap: function () {}, setMapDone: function () {} };

		var snapshot = ${snapshotSource()};
		var trace = [];
		var stop = false;

		var origTurnUnit = APP.Cpu.prototype.turnUnit;
		APP.Cpu.prototype.turnUnit = function () {
			if (stop) { return; }
			trace.push(snapshot(this.get('model'), 'turnUnit'));
			return origTurnUnit.apply(this, arguments);
		};
		var origNewTurn = APP.BB.BattleModel.prototype.newTurn;
		APP.BB.BattleModel.prototype.newTurn = function () {
			if (stop) { return; }
			trace.push(snapshot(this, 'newTurn'));
			if (this.get('turnCount') >= opts.maxTurns) { stop = true; return; }
			return origNewTurn.apply(this, arguments);
		};

		var map = __map;
		var attrs = { map: map };
		var moveBack = {
			pushUnit: function (unit) { this.unitSavedData = unit.toJSON(); this.unit = unit; },
			clear: function () { delete this.unitSavedData; delete this.unit; }
		};
		var resolved = function () { return Deferred().resolve(); };
		var view = new Proxy({
			info: APP.info,
			moveBack: moveBack,
			get: function (k) { return attrs[k]; },
			set: function (k, v) { attrs[k] = v; },
			popupIsOpen: function () { return false; },
			moveUnitTo: function (data) { moveBack.pushUnit(data.unit); return resolved(); },
			hidePopups: function () { var d = Deferred(); setTimeout(function () { d.resolve(); }); return d; }
		}, {
			get: function (target, key) {
				if (key in target) { return target[key]; }
				return resolved;
			}
		});

		var model = new APP.BB.BattleModel({
			view: view,
			map: map,
			args: { jsMapKey: opts.jsMapKey, type: map.type, money: opts.money, unitLimit: opts.unitLimit, players: opts.players }
		});
		attrs.model = model;

		var error = null;
		try {
			model.appendBuildings();
			model.appendUnits();
			model.startGame();
			var steps = 0;
			while (__timers.length && !stop && steps < 1000000) {
				steps += 1;
				__timers.shift()();
			}
		} catch (e) {
			error = String(e && e.stack || e);
		}
		return { trace: JSON.parse(JSON.stringify(trace)), error: error };
	}())`, ctx);
}

/** Skirmish players for a map: every slot filled, each on its own team. */
export function skirmishPlayers(maxPlayers, types) {
	const colors = ['blue', 'red', 'green', 'black'];
	const players = [];
	for (let i = 0; i < maxPlayers; i++) {
		players.push({ teamNumber: i + 1, id: i, type: types[i] || 'cpu', color: colors[i] });
	}
	return players;
}
