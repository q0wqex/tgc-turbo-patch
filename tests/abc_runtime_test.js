'use strict';

const assert = require('assert');
const fs = require('fs');
const path = require('path');
const vm = require('vm');
const crypto = require('crypto');

const RUNTIME_DIR = path.join(__dirname, '..', 'src', 'js', 'runtime');

function getRuntimeParts() {
    const files = fs.readdirSync(RUNTIME_DIR).filter((f) => f.endsWith('.js')).sort();
    return files;
}

function readSubstitutedRuntimeBody(opts) {
    const o = Object.assign({
        http2: true,
        autoPrio: true,
        liteDrones: true,
        fixSwfTimers: true,
        muteNotifs: [
            'shop', 'request_sent', 'friend_help', 'invite_result',
            'fireworks', 'snowballs', 'fortune_jackpot', 'rate_limit',
        ],
        editableTransfer: true,
        vkFriendsToken: true,
        bridge: false,
        swfDiskCache: true,
        abcMemCaches: true,
        abcWorldGc: true,
        abcWorldLag: true,
        abcNoWaterRipple: true,
        stripLayerBlend: false,
        wmodeOpaque: false,
    }, opts || {});

    const parts = getRuntimeParts();
    return parts
        .map((f) => fs.readFileSync(path.join(RUNTIME_DIR, f), 'utf8').replace(/\r\n/g, '\n'))
        .join('\n')
        .replace(/__TURBO_USE_HTTP2__/g, String(o.http2))
        .replace(/__TURBO_AUTO_PRIO__/g, String(o.autoPrio))
        .replace(/__TURBO_LITE_DRONES__/g, String(o.liteDrones))
        .replace(/__TURBO_FIX_SWF_TIMERS__/g, String(o.fixSwfTimers))
        .replace(/__TURBO_MUTE_NOTIFS__/g, JSON.stringify(o.muteNotifs))
        .replace(/__TURBO_EDITABLE_TRANSFER__/g, String(o.editableTransfer))
        .replace(/__TURBO_VK_FRIENDS_TOKEN__/g, String(o.vkFriendsToken))
        .replace(/__TURBO_BRIDGE__/g, String(o.bridge))
        .replace(/__TURBO_SWF_DISK_CACHE__/g, String(o.swfDiskCache))
        .replace(/__TURBO_ABC_MEM_CACHES__/g, String(o.abcMemCaches))
        .replace(/__TURBO_ABC_WORLD_GC__/g, String(o.abcWorldGc))
        .replace(/__TURBO_ABC_WORLD_LAG__/g, String(o.abcWorldLag))
        .replace(/__TURBO_ABC_NO_WATER_RIPPLE__/g, String(o.abcNoWaterRipple))
        .replace(/__TURBO_STRIP_LAYER_BLEND__/g, String(o.stripLayerBlend))
        .replace(/__TURBO_WMODE_OPAQUE__/g, String(o.wmodeOpaque));
}

function createSandbox(timerStubs) {
    const noopTimer = () => ({ unref() {} });
    const sandbox = {
        Buffer,
        console,
        process: { env: {}, platform: 'win32', versions: { node: '12.0.0' }, execPath: 'node' },
        global: {},
        __dirname: __dirname,
        setTimeout: timerStubs ? noopTimer : setTimeout,
        clearTimeout: timerStubs ? () => {} : clearTimeout,
        setInterval: timerStubs ? noopTimer : setInterval,
        clearInterval: timerStubs ? () => {} : clearInterval,
        fs: { existsSync: () => false, mkdirSync: () => {}, readdirSync: () => [], rmdirSync: () => {} },
        path,
        URL: { parse: () => ({}) },
        https: { Agent: function () {}, request: () => ({ on: () => ({}), end: () => {} }) },
        PassThrough: function () { this.end = () => {}; this.on = () => {}; this.pipe = () => {}; },
        log: { info: () => {}, warn: () => {}, error: () => {} },
        app: {
            getPath: () => __dirname,
            on: () => {},
            getAppMetrics: () => [],
            commandLine: { hasSwitch: () => false, getSwitchValue: () => '' },
        },
        protocol: { interceptStreamProtocol: () => {} },
        IpcController: { instance: () => ({ closeBillingWindow: () => {} }) },
        require: (name) => {
            if (name === 'os') return require('os');
            if (name === 'zlib') return require('zlib');
            if (name === 'http2') return null;
            return require(name);
        },
    };
    sandbox.global = sandbox;
    vm.createContext(sandbox);
    return sandbox;
}

function loadRuntime(opts) {
    const body = readSubstitutedRuntimeBody(opts);
    const src =
        "const __rt = (function () {\n'use strict';\n" +
        body +
        "\nreturn {\n" +
        "    turboParseAbc,\n" +
        "    turboWalkAbcOps,\n" +
        "    turboPatchAbcTimers,\n" +
        "    turboPatchAbcAvatarCache,\n" +
        "    turboPatchAbcFurnitureCache,\n" +
        "    turboPatchAbcIconCache,\n" +
        "    turboPatchAbcWorldPerf,\n" +
        "    turboPatchAbcNoWaterRipple,\n" +
        "    turboFixSwfTimersFromBody,\n" +
        "    turboPatchedPath,\n" +
        "    turboPatchedSig,\n" +
        "    turboPatchedWriteAsync,\n" +
        "    turboPatchAbcHideInfoNotifs,\n" +
        "    turboPatchAbcEditableTransfer,\n" +
        "    reimplementProtocols,\n" +
        "    turboSchedulePriorityBoost\n" +
        "};\n})();\n__rt;";
    const sandbox = createSandbox(false);
    return vm.runInContext(src, sandbox, { filename: 'tgc-runtime-bundle.js' });
}

// ============================================================================
// Minimal synthetic ABC binary builder
// ============================================================================

function u30(v) {
    const out = [];
    v >>>= 0;
    do {
        let b = v & 0x7f;
        v >>>= 7;
        if (v) b |= 0x80;
        out.push(b);
    } while (v);
    return Buffer.from(out);
}

class AbcBuilder {
    constructor() {
        this.ints = [];
        this.strings = [];
        this.namespaces = []; // { kind, name }
        this.nsSets = [];
        this.multinames = []; // { kind, ... }
        this.methods = []; // { paramTypes, returnType, name, flags }
        this.instances = []; // { name, superName, flags, protectedNs, interfaces, iinit, traits }
        this.classes = []; // { cinit, traits }
        this.scripts = []; // { init, traits }
        this.bodies = []; // { method, maxStack, localCount, initScope, maxScope, code, exceptions, traits }
    }

    addInt(v) {
        this.ints.push(v >>> 0);
        return this.ints.length; // 1-based
    }

    addStr(s) {
        const idx = this.strings.indexOf(s);
        if (idx >= 0) return idx + 1;
        this.strings.push(s);
        return this.strings.length; // 1-based
    }

    addNs(kind, name) {
        const nmIdx = name === '' ? 0 : this.addStr(name);
        const existing = this.namespaces.findIndex((n) => n.kind === kind && n.nmIdx === nmIdx);
        if (existing >= 0) return existing + 1;
        this.namespaces.push({ kind, nmIdx });
        return this.namespaces.length; // 1-based
    }

    addQName(nsName, name, nsKind = 0x16) {
        const nsIdx = this.addNs(nsKind, nsName);
        const nmIdx = this.addStr(name);
        const existing = this.multinames.findIndex((m) => m.kind === 7 && m.nsIdx === nsIdx && m.nmIdx === nmIdx);
        if (existing >= 0) return existing + 1;
        this.multinames.push({ kind: 7, nsIdx, nmIdx });
        return this.multinames.length; // 1-based
    }

    addMethod(paramCount = 0, returnType = 0) {
        const idx = this.methods.length;
        this.methods.push({ paramTypes: new Array(paramCount).fill(0), returnType });
        return idx; // 0-based
    }

    addBody(method, code, opts = {}) {
        const body = {
            method,
            maxStack: opts.maxStack !== undefined ? opts.maxStack : 4,
            localCount: opts.localCount !== undefined ? opts.localCount : 2,
            initScope: opts.initScope !== undefined ? opts.initScope : 1,
            maxScope: opts.maxScope !== undefined ? opts.maxScope : 2,
            code: Buffer.isBuffer(code) ? code : Buffer.from(code),
            exceptions: opts.exceptions || [],
            traits: opts.traits || [],
        };
        this.bodies.push(body);
        return this.bodies.length - 1;
    }

    addClass(nameMn, superMn, iinit, instTraits, cinit, clsTraits) {
        const idx = this.instances.length;
        this.instances.push({ name: nameMn, superName: superMn, iinit, traits: instTraits || [] });
        this.classes.push({ cinit, traits: clsTraits || [] });
        return idx;
    }

    encodeTraits(traits) {
        const parts = [u30(traits.length)];
        for (const t of traits) {
            parts.push(u30(t.name));
            const kind = t.kind & 0x0f;
            parts.push(Buffer.from([t.kind]));
            if (kind === 0 || kind === 6) {
                parts.push(u30(t.slotId || 0), u30(t.typeName || 0), u30(t.vindex || 0));
                if (t.vindex) parts.push(Buffer.from([t.vkind || 0]));
            } else if (kind === 1 || kind === 2 || kind === 3) {
                parts.push(u30(t.dispId || 0), u30(t.method || 0));
            } else if (kind === 4 || kind === 5) {
                parts.push(u30(t.slotId || 0), u30(t.val || 0));
            }
            if (t.kind & 0x40) {
                const md = t.metadata || [];
                parts.push(u30(md.length));
                for (const m of md) parts.push(u30(m));
            }
        }
        return Buffer.concat(parts);
    }

    build() {
        const parts = [Buffer.from([16, 0, 46, 0])]; // minor 16, major 46

        // ints
        parts.push(u30(this.ints.length ? this.ints.length + 1 : 0));
        for (const v of this.ints) parts.push(u30(v));
        // uints
        parts.push(u30(0));
        // doubles
        parts.push(u30(0));
        // strings
        parts.push(u30(this.strings.length ? this.strings.length + 1 : 0));
        for (const s of this.strings) {
            const sb = Buffer.from(s, 'utf8');
            parts.push(u30(sb.length), sb);
        }
        // namespaces
        parts.push(u30(this.namespaces.length ? this.namespaces.length + 1 : 0));
        for (const ns of this.namespaces) {
            parts.push(Buffer.from([ns.kind]), u30(ns.nmIdx));
        }
        // ns_sets
        parts.push(u30(0));
        // multinames
        parts.push(u30(this.multinames.length ? this.multinames.length + 1 : 0));
        for (const m of this.multinames) {
            parts.push(Buffer.from([m.kind]));
            if (m.kind === 7 || m.kind === 13) {
                parts.push(u30(m.nsIdx), u30(m.nmIdx));
            }
        }
        // methods
        parts.push(u30(this.methods.length));
        for (const m of this.methods) {
            parts.push(u30(m.paramTypes.length), u30(m.returnType));
            for (const pt of m.paramTypes) parts.push(u30(pt));
            parts.push(u30(0), Buffer.from([0])); // name=0, flags=0
        }
        // metadata
        parts.push(u30(0));
        // instances
        parts.push(u30(this.instances.length));
        for (const inst of this.instances) {
            parts.push(u30(inst.name), u30(inst.superName), Buffer.from([0]), u30(0), u30(inst.iinit));
            parts.push(this.encodeTraits(inst.traits));
        }
        // classes
        for (const cls of this.classes) {
            parts.push(u30(cls.cinit), this.encodeTraits(cls.traits));
        }
        // scripts
        parts.push(u30(this.scripts.length));
        for (const sc of this.scripts) {
            parts.push(u30(sc.init), this.encodeTraits(sc.traits));
        }
        // method bodies
        parts.push(u30(this.bodies.length));
        for (const b of this.bodies) {
            parts.push(
                u30(b.method),
                u30(b.maxStack),
                u30(b.localCount),
                u30(b.initScope),
                u30(b.maxScope),
                u30(b.code.length),
                b.code,
                u30(b.exceptions.length),
            );
            for (const ex of b.exceptions) {
                for (const val of ex) parts.push(u30(val));
            }
            parts.push(this.encodeTraits(b.traits));
        }
        return Buffer.concat(parts);
    }
}

function sha256(buf) {
    return crypto.createHash('sha256').update(buf).digest('hex');
}

// ============================================================================
// Fixture Builders & Tests
// ============================================================================

function buildTimersAbc() {
    const b = new AbcBuilder();
    b.addNs(0x16, '');
    const mnSetTimeout = b.addQName('flash.utils', 'setTimeout');
    const mCaller = b.addMethod();
    const mClosure = b.addMethod();
    const mFork = b.addMethod();

    // Caller: newfunction(mClosure); findpropstrict(setTimeout); pushbyte 10; callpropvoid(setTimeout, 2); returnvoid
    const callerCode = Buffer.concat([
        Buffer.from([0x40]), u30(mClosure),
        Buffer.from([0x5d]), u30(mnSetTimeout),
        Buffer.from([0x24, 10]),
        Buffer.from([0x4f]), u30(mnSetTimeout), u30(2),
        Buffer.from([0x47]),
    ]);
    // Closure (unguarded, no branch): returnvoid
    const closureCode = Buffer.from([0xd0, 0x30, 0x47]);
    // Fork-bomb: two unconditional setTimeout calls
    const forkCode = Buffer.concat([
        Buffer.from([0x5d]), u30(mnSetTimeout),
        Buffer.from([0x24, 10]),
        Buffer.from([0x24, 20]),
        Buffer.from([0x4f]), u30(mnSetTimeout), u30(2),
        Buffer.from([0x5d]), u30(mnSetTimeout),
        Buffer.from([0x24, 30]),
        Buffer.from([0x24, 40]),
        Buffer.from([0x4f]), u30(mnSetTimeout), u30(2),
        Buffer.from([0x47]),
    ]);

    b.addBody(mCaller, callerCode);
    b.addBody(mClosure, closureCode);
    b.addBody(mFork, forkCode);
    return b.build();
}

function buildAvatarCacheAbc() {
    const b = new AbcBuilder();
    const intIdx = b.addInt(100);
    const mnCls = b.addQName('', 'SkeletonCache');
    const mnObj = b.addQName('', 'Object');
    const mnInt = b.addQName('', 'int');
    const mnMax = b.addQName('', 'MAX_SKEL');
    const mnRem = b.addQName('', 'removeSkeleton');
    const mnPut = b.addQName('', 'put');
    const mnDummy = b.addQName('', 'dummy');
    const mnLen = b.addQName('', 'length');

    const mIinit = b.addMethod();
    const mCinit = b.addMethod();
    const mRem = b.addMethod();
    const mPut = b.addMethod();
    const mDummy = b.addMethod();

    b.addClass(
        mnCls, mnObj, mIinit, [],
        mCinit,
        [
            { kind: 6, name: mnMax, typeName: mnInt, vindex: intIdx, vkind: 3 }, // const MAX_SKEL:int = 100
            { kind: 1, name: mnRem, method: mRem },
            { kind: 1, name: mnPut, method: mPut },
            { kind: 1, name: mnDummy, method: mDummy },
        ]
    );

    const cinitCode = Buffer.concat([
        Buffer.from([0x5e]), u30(mnMax),
        Buffer.from([0x24, 100]),
        Buffer.from([0x68]), u30(mnMax),
        Buffer.from([0x47]),
    ]);
    const putCode = Buffer.concat([
        Buffer.from([0x66]), u30(mnLen),
        Buffer.from([0x60]), u30(mnMax),
        Buffer.from([0x16, 0x01, 0x00, 0x00]), // ifle +1
        Buffer.from([0x47]),
    ]);

    b.addBody(mIinit, Buffer.from([0x47]));
    b.addBody(mCinit, cinitCode);
    b.addBody(mRem, Buffer.from([0x47]));
    b.addBody(mPut, putCode);
    b.addBody(mDummy, Buffer.from([0x47]));
    return b.build();
}

function buildNotifsAbc() {
    const b = new AbcBuilder();
    const sBuddyT = b.addStr('buddyOnlineTitle');
    const sBuddyM = b.addStr('buddyOnlineMessage');
    const sBuy = b.addStr('buyCompleteMessage');
    const sHelp = b.addStr('friendHelpRequestSendedMessage');
    const sTooFreq = b.addStr('tooFrequentlyRequests');
    const sJackpot = b.addStr('JackpotNotificationBg@ui');

    const mnObj = b.addQName('', 'Object');
    const mnNotify = b.addQName('', 'showNotify');
    const mnAddNotif = b.addQName('', 'addNotif');
    const mnConfirm = b.addQName('', 'userConfirm');
    const mnIconType = b.addQName('', 'iconType');
    const mnAlert = b.addQName('', 'showAlert');
    const mnFirework = b.addQName('', 'FireworkExplodeNotification');
    const mnSnowball = b.addQName('', 'BigSnowballNotification');
    const mnJackpotPanel = b.addQName('', 'JackpotPanel');
    const mnHelper = b.addQName('', 'helper');

    const mIinit = b.addMethod();
    const mCinit = b.addMethod();
    const mBuddy = b.addMethod();
    const mShop = b.addMethod();
    const mConfirm = b.addMethod();
    const mHelp = b.addMethod();
    const mInvite = b.addMethod();
    const mPanels = b.addMethod();
    const mRate = b.addMethod();
    const mJpInit = b.addMethod();
    const mJpCinit = b.addMethod();

    b.addClass(mnJackpotPanel, mnObj, mJpInit, [], mJpCinit, []);
    b.addClass(mnObj, mnObj, mIinit, [], mCinit, []);

    // buddyOnlineTitle + buddyOnlineMessage -> discovers notifyMn
    b.addBody(mBuddy, Buffer.concat([
        Buffer.from([0x2c]), u30(sBuddyT),
        Buffer.from([0x2c]), u30(sBuddyM),
        Buffer.from([0x4f]), u30(mnNotify), u30(2),
        Buffer.from([0x47]),
    ]));
    // shop string-keyed notify call
    b.addBody(mShop, Buffer.concat([
        Buffer.from([0x2c]), u30(sBuy),
        Buffer.from([0x2c]), u30(sBuy),
        Buffer.from([0x4f]), u30(mnNotify), u30(2),
        Buffer.from([0x47]),
    ]));
    // request_sent (userConfirm)
    b.addBody(mConfirm, Buffer.concat([
        Buffer.from([0x4f]), u30(mnConfirm), u30(3),
        Buffer.from([0xd0]),
        Buffer.from([0x2c]), u30(sBuddyT),
        Buffer.from([0x2c]), u30(sBuddyM),
        Buffer.from([0x4f]), u30(mnNotify), u30(2),
        Buffer.from([0x47]),
    ]));
    // friend_help -> discovers addNotifMn
    b.addBody(mHelp, Buffer.concat([
        Buffer.from([0x2c]), u30(sHelp),
        Buffer.from([0x4f]), u30(mnAddNotif), u30(1),
        Buffer.from([0x47]),
    ]));
    // invite_result
    b.addBody(mInvite, Buffer.concat([
        Buffer.from([0xd0, 0x66]), u30(mnIconType),
        Buffer.from([0x46]), u30(mnHelper), u30(3),
        Buffer.from([0x4f]), u30(mnAddNotif), u30(1),
        Buffer.from([0x47]),
    ]));
    // JackpotPanel iinit references JackpotNotificationBg@ui
    b.addBody(mJpInit, Buffer.concat([
        Buffer.from([0x2c]), u30(sJackpot),
        Buffer.from([0x47]),
    ]));
    b.addBody(mJpCinit, Buffer.from([0x47]));
    // Constructed panel enqueue calls
    b.addBody(mPanels, Buffer.concat([
        Buffer.from([0x4a]), u30(mnFirework), u30(0),
        Buffer.from([0x4f]), u30(mnAddNotif), u30(1),
        Buffer.from([0x4a]), u30(mnSnowball), u30(0),
        Buffer.from([0x4f]), u30(mnAddNotif), u30(1),
        Buffer.from([0x4a]), u30(mnJackpotPanel), u30(0),
        Buffer.from([0x4f]), u30(mnAddNotif), u30(1),
        Buffer.from([0x47]),
    ]));
    // rate_limit
    b.addBody(mRate, Buffer.concat([
        Buffer.from([0x2c]), u30(sTooFreq),
        Buffer.from([0x2c]), u30(sTooFreq),
        Buffer.from([0x4f]), u30(mnAlert), u30(2),
        Buffer.from([0x47]),
    ]));
    b.addBody(mIinit, Buffer.from([0x47]));
    b.addBody(mCinit, Buffer.from([0x47]));

    return b.build();
}

function buildEditableTransferAbc() {
    const b = new AbcBuilder();
    const sBg = b.addStr('TransferResourceNumericStepperBg@ui');
    b.addStr('0-9');
    b.addStr('');

    const mnObj = b.addQName('', 'Object');
    const mnBase = b.addQName('', 'BaseStepper');
    const mnSub = b.addQName('', 'TransferStepper');
    const mnDrawBg = b.addQName('', 'drawNumericStepperBg');
    const mnCreateLabel = b.addQName('', 'createStepperLabel');
    const mnValObj = b.addQName('', '_value');

    // Required QNames
    b.addQName('flash.text', 'TextField');
    b.addQName('flash.text', 'TextFieldType');
    b.addQName('', 'INPUT');
    b.addQName('flash.text', 'TextFieldAutoSize');
    b.addQName('', 'NONE');
    b.addQName('flash.events', 'Event');
    b.addQName('', 'CHANGE');
    b.addQName('flash.events', 'FocusEvent');
    b.addQName('', 'FOCUS_OUT');
    b.addQName('', 'type');
    b.addQName('', 'restrict');
    b.addQName('', 'maxChars');
    b.addQName('', 'selectable');
    b.addQName('', 'mouseEnabled');
    b.addQName('', 'multiline');
    b.addQName('', 'wordWrap');
    b.addQName('', 'autoSize');
    b.addQName('', 'width');
    b.addQName('', 'height');
    b.addQName('', 'addEventListener');
    b.addQName('', 'currentTarget');
    b.addQName('', 'parent');
    b.addQName('', 'text');
    b.addQName('', 'parseInt');
    b.addQName('', 'isNaN');
    b.addQName('', 'maxValue');
    const mnValue = b.addQName('', 'value');
    b.addQName('', 'void');

    const mBaseIinit = b.addMethod();
    const mBaseCinit = b.addMethod();
    const mGetValue = b.addMethod();
    const mSubIinit = b.addMethod();
    const mSubCinit = b.addMethod();
    const mDrawBg = b.addMethod();
    const mCreateLabel = b.addMethod();

    b.addClass(
        mnBase, mnObj, mBaseIinit,
        [{ kind: 2, name: mnValue, method: mGetValue }],
        mBaseCinit, []
    );
    b.addClass(
        mnSub, mnBase, mSubIinit,
        [
            { kind: 1, name: mnDrawBg, method: mDrawBg },
            { kind: 1, name: mnCreateLabel, method: mCreateLabel },
        ],
        mSubCinit, []
    );

    b.addBody(mBaseIinit, Buffer.from([0x47]));
    b.addBody(mBaseCinit, Buffer.from([0x47]));
    // getlocal_0 pushscope getlocal_0 getproperty _value getproperty value returnvalue
    b.addBody(mGetValue, Buffer.concat([
        Buffer.from([0xd0, 0x30, 0xd0, 0x66]), u30(mnValObj),
        Buffer.from([0x66]), u30(mnValue),
        Buffer.from([0x48]),
    ]));
    b.addBody(mSubIinit, Buffer.from([0x47]));
    b.addBody(mSubCinit, Buffer.from([0x47]));
    b.addBody(mDrawBg, Buffer.concat([Buffer.from([0x2c]), u30(sBg), Buffer.from([0x47])]));
    b.addBody(mCreateLabel, Buffer.from([0xd0, 0x30, 0x20, 0xd5, 0xd1, 0x48]), { initScope: 2, maxScope: 3 });
    return b.build();
}

function runSuite() {
    const rt = loadRuntime();

    // 1) Timers + fork-bomb + idempotency
    const timersSrc = buildTimersAbc();
    const timersRes = rt.turboPatchAbcTimers(timersSrc);
    assert(timersRes, 'turboPatchAbcTimers must return a patch result');
    assert.strictEqual(timersRes.closuresFixed, 1, 'expected 1 guarded closure');
    assert.strictEqual(timersRes.forksFixed, 1, 'expected 1 removed fork-bomb');
    assert(timersRes.buf.indexOf('stage') >= 0, 'expected stage string added');
    // Idempotency: second run returns null
    const timersRes2 = rt.turboPatchAbcTimers(timersRes.buf);
    assert.strictEqual(timersRes2, null, 'turboPatchAbcTimers must be idempotent');

    // 2) Avatar cache limit
    const avSrc = buildAvatarCacheAbc();
    const avRes = rt.turboPatchAbcAvatarCache(avSrc, 6);
    assert(avRes, 'turboPatchAbcAvatarCache must return a patch result');
    assert.strictEqual(avRes.origLimit, 100);
    assert.strictEqual(avRes.newLimit, 6);
    assert.strictEqual(avRes.cinitPatched, true);
    assert.strictEqual(avRes.patches.length, 2);

    // 3) Hide info notifications
    const nfSrc = buildNotifsAbc();
    const nfRes = rt.turboPatchAbcHideInfoNotifs(nfSrc);
    assert(nfRes, 'turboPatchAbcHideInfoNotifs must return a patch result');
    assert.strictEqual(nfRes.patches.length, 8, 'expected 8 muted notification call sites');

    // 4) Editable transfer
    const trSrc = buildEditableTransferAbc();
    const trRes = rt.turboPatchAbcEditableTransfer(trSrc);
    assert(trRes, 'turboPatchAbcEditableTransfer must return a patch result');
    assert(trRes.abc.length > trSrc.length, 'expected expanded ABC buffer');

    // Verify every method body in the patched EditableTransfer ABC parses cleanly with turboWalkAbcOps
    if (typeof rt.turboParseAbc === 'function') {
        const parsed = rt.turboParseAbc(trRes.abc, { parseInstanceTraits: true });
        assert(parsed, 'patched EditableTransfer ABC must re-parse cleanly');
        assert.strictEqual(parsed.methodsCount, 9);
        assert.strictEqual(parsed.bodiesCount, 9);
        for (const body of parsed.bodies) {
            const ops = rt.turboWalkAbcOps(trRes.abc.slice(body.codeStart, body.codeEnd));
            assert(ops, 'body ' + body.mi + ' ops must parse cleanly');
        }
    }

    const digest = {
        timers: { len: timersRes.buf.length, sha: sha256(timersRes.buf) },
        avatar: { patches: avRes.patches, sha: sha256(Buffer.from(JSON.stringify(avRes.patches))) },
        notifs: { patches: nfRes.patches, sha: sha256(Buffer.from(JSON.stringify(nfRes.patches))) },
        transfer: { len: trRes.abc.length, sha: sha256(trRes.abc) },
    };

    const plain = JSON.parse(JSON.stringify(digest));
    if (process.argv.includes('--print-golden')) {
        console.log(JSON.stringify(plain, null, 2));
        return;
    }

    const goldenPath = path.join(__dirname, 'abc_golden.json');
    if (fs.existsSync(goldenPath)) {
        const golden = JSON.parse(fs.readFileSync(goldenPath, 'utf8'));
        assert.deepStrictEqual(plain.timers, golden.timers, 'timers golden mismatch');
        assert.deepStrictEqual(plain.avatar, golden.avatar, 'avatar golden mismatch');
        assert.deepStrictEqual(plain.notifs, golden.notifs, 'notifs golden mismatch');
        assert.deepStrictEqual(plain.transfer, golden.transfer, 'transfer golden mismatch');
    }

    console.log('abc_runtime_test OK:', JSON.stringify({
        timersSha: digest.timers.sha.slice(0, 12),
        avatarPatches: digest.avatar.patches.length,
        notifsPatches: digest.notifs.patches.length,
        transferSha: digest.transfer.sha.slice(0, 12),
    }));
}

function testNotifsMultinameKind9() {
    // Build an ABC containing a kind=9 (Multiname) reference to FireworkExplodeNotification.
    const rt = loadRuntime({ muteNotifs: ['fireworks', 'friend_help'] });
    const sBuddyT = 'buddyOnlineTitle';
    const sBuddyM = 'buddyOnlineMessage';
    const sHelp = 'friendHelpRequestSendedMessage';
    const sFirework = 'FireworkExplodeNotification';
    const strs = [sBuddyT, sBuddyM, sHelp, sFirework, 'showNotify', 'addNotif'];
    // ns: 1=public("")
    const parts = [Buffer.from([16, 0, 46, 0])];
    parts.push(u30(0), u30(0), u30(0)); // ints, uints, doubles
    parts.push(u30(strs.length + 1));
    for (const s of strs) {
        const sb = Buffer.from(s, 'utf8');
        parts.push(u30(sb.length), sb);
    }
    parts.push(u30(2), Buffer.from([0x16]), u30(0)); // 1 namespace: public ""
    parts.push(u30(2), u30(1), u30(1)); // 1 ns_set: [ns 1]
    // multinames: 1=QName(showNotify), 2=QName(addNotif), 3=Multiname(kind=9, FireworkExplodeNotification, ns_set=1)
    parts.push(u30(4));
    parts.push(Buffer.from([7]), u30(1), u30(5));
    parts.push(Buffer.from([7]), u30(1), u30(6));
    parts.push(Buffer.from([9]), u30(4), u30(1));
    // 3 methods
    parts.push(u30(3));
    for (let i = 0; i < 3; i++) parts.push(u30(0), u30(0), u30(0), Buffer.from([0]));
    // metadata, instances, classes, scripts
    parts.push(u30(0), u30(0), u30(0));
    // 3 method bodies
    const makeBody = (mi, code) => Buffer.concat([
        u30(mi), u30(4), u30(2), u30(1), u30(2), u30(code.length), code, u30(0), u30(0),
    ]);
    parts.push(u30(3));
    parts.push(makeBody(0, Buffer.from([0x2c, 1, 0x2c, 2, 0x4f, 1, 2, 0x47]))); // notifyMn=1
    parts.push(makeBody(1, Buffer.from([0x2c, 3, 0x4f, 2, 1, 0x47]))); // addNotifMn=2
    parts.push(makeBody(2, Buffer.from([0x4a, 3, 0, 0x4f, 2, 1, 0x47]))); // constructprop Multiname(3) -> addNotif(2)
    const abc = Buffer.concat(parts);
    const res = rt.turboPatchAbcHideInfoNotifs(abc);
    assert(res, 'Multiname (kind=9) firework notification must be patched');
    assert.strictEqual(res.patches.length, 2, 'expected friend_help + kind=9 firework call sites muted');
    console.log('notifs_multiname_kind9_test OK');
}

function testRuntimeIsolation() {
    const body = readSubstitutedRuntimeBody();
    const src =
        "/* TGC_TURBO_PATCH_PROTO */\n" +
        "const { reimplementProtocols, turboSchedulePriorityBoost } = (function () {\n" +
        "'use strict';\n" +
        body +
        "\nglobal.__turboClearCache = turboClearCacheNow;\n" +
        "return {\n" +
        "    reimplementProtocols: reimplementProtocols,\n" +
        "    turboSchedulePriorityBoost: turboSchedulePriorityBoost\n" +
        "};\n})();\n";
    const sandbox = createSandbox(true);
    vm.runInContext(src, sandbox, { filename: 'tgc-runtime-iife.js' });

    assert.strictEqual(vm.runInContext('typeof reimplementProtocols', sandbox), 'function');
    assert.strictEqual(vm.runInContext('typeof turboSchedulePriorityBoost', sandbox), 'function');
    assert.strictEqual(typeof sandbox.global.__turboClearCache, 'function');

    const leaked = [
        'turboParseAbc',
        'turboWalkAbcOps',
        'turboPatchAbcTimers',
        'turboPatchAbcAvatarCache',
        'turboPatchAbcFurnitureCache',
        'turboPatchAbcIconCache',
        'turboPatchAbcWorldPerf',
        'turboPatchAbcNoWaterRipple',
        'turboStripLayerBlendInSprite',
        'turboPatchedDir',
        'turboPatchedSig',
        'turboPatchedPath',
        'turboPatchedWriteAsync',
        'turboPatchedDropFile',
        'turboServePatchedDisk',
        'TURBO_SWF_DISK_CACHE',
        'TURBO_ABC_MEM_CACHES',
        'TURBO_ABC_WORLD_GC',
        'TURBO_ABC_WORLD_LAG',
        'TURBO_ABC_NO_WATER_RIPPLE',
        'TURBO_STRIP_LAYER_BLEND',
        'TURBO_WMODE_OPAQUE',
        'TURBO_PATCHED_DISK_MIN_ORIG',
        'TURBO_PATCHED_DISK_MAX_TOTAL',
        'TURBO_FURNITURE_CACHE_LIMIT',
        'TURBO_ICON_CACHE_LIMIT',
        'turboPatchAbcHideInfoNotifs',
        'turboPatchAbcEditableTransfer',
        'turboStats',
        'turboCacheIndex',
        'turboClearCacheNow',
        'TURBO_USE_HTTP2',
        'TURBO_BRIDGE',
        'turboBridgeAgent',
        'turboBridgeDestroyAgent',
        'turboBridgeGetPort',
        'turboBridgeProxy',
        'turboBridgeTransformSwf',
    ];
    for (const sym of leaked) {
        assert.strictEqual(
            vm.runInContext('typeof ' + sym, sandbox),
            'undefined',
            'internal symbol leaked from IIFE: ' + sym
        );
    }

    vm.runInContext('reimplementProtocols(); turboSchedulePriorityBoost(); global.__turboClearCache();', sandbox);
    console.log('runtime_isolation_test OK');
}

function readStreamToBuffer(stream) {
    return new Promise((resolve, reject) => {
        const chunks = [];
        stream.on('data', (c) => chunks.push(c));
        stream.on('error', reject);
        stream.on('end', () => resolve(Buffer.concat(chunks)));
    });
}

function loadBridgeRuntime(bridgeEnabled, userDataDir) {
    const http = require('http');
    const os = require('os');
    const urlMod = require('url');
    const { PassThrough } = require('stream');
    const body = readSubstitutedRuntimeBody({ bridge: bridgeEnabled });
    const src =
        "const __br = (function () {\n'use strict';\n" +
        body +
        "\nreturn {\n" +
        "    turboBridgeIsProxyUrl,\n" +
        "    turboBridgeGetPort,\n" +
        "    turboBridgeDropCache,\n" +
        "    turboBridgeProxy,\n" +
        "    turboBridgeTransformSwf\n" +
        "};\n})();\n__br;";
    const sandbox = {
        Buffer,
        console,
        process: {
            env: {},
            platform: process.platform,
            kill: process.kill.bind(process),
            versions: { node: '12.0.0' },
            execPath: 'node',
        },
        global: {},
        __dirname: __dirname,
        setTimeout,
        clearTimeout,
        setInterval,
        clearInterval,
        fs,
        path,
        URL: urlMod,
        https: { Agent: function () {}, request: () => ({ on: () => ({}), end: () => {} }) },
        PassThrough,
        log: { info: () => {}, warn: () => {}, error: () => {} },
        app: {
            getPath: () => userDataDir || os.tmpdir(),
            on: () => {},
            getAppMetrics: () => [],
            commandLine: { hasSwitch: () => false, getSwitchValue: () => '' },
        },
        protocol: { interceptStreamProtocol: () => {} },
        IpcController: { instance: () => ({ closeBillingWindow: () => {} }) },
        require: (name) => {
            if (name === 'os') return os;
            if (name === 'zlib') return require('zlib');
            if (name === 'http') return http;
            if (name === 'http2') return null;
            return require(name);
        },
    };
    sandbox.global = sandbox;
    vm.createContext(sandbox);
    return vm.runInContext(src, sandbox, { filename: 'tgc-bridge-runtime-test.js' });
}

async function testBridgeRuntime() {
    const http = require('http');
    const os = require('os');

    // Disabled bridge: URL detection must stay false
    const disabled = loadBridgeRuntime(false, os.tmpdir());
    assert.strictEqual(disabled.turboBridgeIsProxyUrl('https://tgc-clicker.local/api/poll'), false);
    assert.strictEqual(disabled.turboBridgeIsProxyUrl('https://cdn-sp.tortugasocial.com/__tgc_clicker__/api/poll'), false);

    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'tgc-bridge-test-'));
    const manifestPath = path.join(tmpDir, 'tgc-bridge.json');
    let server = null;
    try {
        const br = loadBridgeRuntime(true, tmpDir);
        assert.strictEqual(br.turboBridgeIsProxyUrl('https://tgc-clicker.local/api/poll'), true);
        assert.strictEqual(br.turboBridgeIsProxyUrl('https://tgc-bridge.local/api/ping'), true);
        assert.strictEqual(br.turboBridgeIsProxyUrl('https://cdn-sp.tortugasocial.com/__tgc_clicker__/api/poll'), true);
        assert.strictEqual(br.turboBridgeIsProxyUrl('https://cdn-sp.tortugasocial.com/app/__tgc_bridge__/api/poll'), true);
        assert.strictEqual(br.turboBridgeIsProxyUrl('https://cdn-sp.tortugasocial.com/app/pnz-city_1.swf'), false);

        const transformedPayload = Buffer.from('FWS\x0aTRANSFORMED_SWF_PAYLOAD_BYTES');
        server = http.createServer((req, res) => {
            if (req.url === '/crossdomain.xml') {
                res.writeHead(200, { 'content-type': 'text/x-cross-domain-policy' });
                res.end('<cross-domain-policy/>');
                return;
            }
            if (req.url === '/api/poll?x=1' && req.method === 'GET') {
                res.writeHead(200, { 'content-type': 'application/json' });
                res.end(JSON.stringify({ ok: true, url: req.url }));
                return;
            }
            if (req.url === '/api/click' && req.method === 'POST') {
                const chunks = [];
                req.on('data', (c) => chunks.push(c));
                req.on('end', () => {
                    res.writeHead(200, { 'content-type': 'application/json' });
                    res.end(JSON.stringify({
                        ok: true,
                        body: Buffer.concat(chunks).toString('utf8'),
                        ct: req.headers['content-type'] || '',
                    }));
                });
                return;
            }
            if (req.url.startsWith('/api/transform-swf?rel=ok')) {
                res.writeHead(200, { 'content-type': 'application/octet-stream' });
                res.end(transformedPayload);
                return;
            }
            if (req.url.startsWith('/api/transform-swf?rel=skip')) {
                res.writeHead(204);
                res.end();
                return;
            }
            res.writeHead(404);
            res.end();
        });

        await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
        let serverConnections = 0;
        let lastSock = null;
        server.on('connection', (sock) => {
            serverConnections += 1;
            lastSock = sock;
        });
        const port = server.address().port;
        fs.writeFileSync(manifestPath, JSON.stringify({ port, pid: process.pid, version: 1 }));

        // crossdomain.xml
        const xdResp = await new Promise((resolve) =>
            br.turboBridgeProxy({ url: 'https://tgc-clicker.local/crossdomain.xml', method: 'GET' }, resolve)
        );
        assert.strictEqual(xdResp.statusCode, 200);
        const xdBody = (await readStreamToBuffer(xdResp.data)).toString('utf8');
        assert.ok(xdBody.includes('cross-domain-policy'));

        // Nested __tgc_clicker__ path normalization
        const getResp = await new Promise((resolve) =>
            br.turboBridgeProxy({ url: 'https://cdn-sp.tortugasocial.com/app/__tgc_clicker__/api/poll?x=1', method: 'GET' }, resolve)
        );
        assert.strictEqual(getResp.statusCode, 200);
        const getJson = JSON.parse((await readStreamToBuffer(getResp.data)).toString('utf8'));
        assert.deepStrictEqual(getJson, { ok: true, url: '/api/poll?x=1' });
        const connBefore = serverConnections;

        // POST forwarding with uploadData (should reuse keep-alive socket)
        const postResp = await new Promise((resolve) =>
            br.turboBridgeProxy({
                url: 'https://tgc-clicker.local/api/click',
                method: 'POST',
                headers: { 'content-type': 'application/json' },
                uploadData: [{ bytes: Buffer.from('{"id":1}') }],
            }, resolve)
        );
        assert.strictEqual(postResp.statusCode, 200);
        const postJson = JSON.parse((await readStreamToBuffer(postResp.data)).toString('utf8'));
        assert.deepStrictEqual(postJson, { ok: true, body: '{"id":1}', ct: 'application/json' });

        // Second GET should reuse the same keep-alive socket
        const getResp2 = await new Promise((resolve) =>
            br.turboBridgeProxy({ url: 'https://tgc-clicker.local/api/poll?x=1', method: 'GET' }, resolve)
        );
        assert.strictEqual(getResp2.statusCode, 200);
        const getJson2 = JSON.parse((await readStreamToBuffer(getResp2.data)).toString('utf8'));
        assert.deepStrictEqual(getJson2, { ok: true, url: '/api/poll?x=1' });
        assert.strictEqual(serverConnections, connBefore, 'expected keep-alive socket reuse');

        // Stale keep-alive socket retry
        if (lastSock && !lastSock.destroyed) {
            lastSock.destroy();
        }
        await new Promise((resolve) => setTimeout(resolve, 20));
        const retryResp = await new Promise((resolve) =>
            br.turboBridgeProxy({ url: 'https://tgc-clicker.local/api/poll?x=1', method: 'GET' }, resolve)
        );
        assert.strictEqual(retryResp.statusCode, 200);
        const retryJson = JSON.parse((await readStreamToBuffer(retryResp.data)).toString('utf8'));
        assert.deepStrictEqual(retryJson, { ok: true, url: '/api/poll?x=1' });

        // transformSwf: 200 replaces buffer, 204 keeps original
        const rawSwf = Buffer.from('CWS\x0aORIGINAL_SWF_PAYLOAD_BYTES');
        const outOk = await new Promise((resolve) => br.turboBridgeTransformSwf(rawSwf, 'ok', resolve));
        assert.ok(outOk.equals(transformedPayload));
        const outSkip = await new Promise((resolve) => br.turboBridgeTransformSwf(rawSwf, 'skip', resolve));
        assert.ok(outSkip.equals(rawSwf));

        // Dead PID in manifest -> port 0, noop reply, pass-through SWF
        fs.writeFileSync(manifestPath, JSON.stringify({ port, pid: 99999999, version: 1 }));
        assert.strictEqual(br.turboBridgeGetPort(true), 0);
        const deadResp = await new Promise((resolve) =>
            br.turboBridgeProxy({ url: 'https://tgc-clicker.local/api/poll', method: 'GET' }, resolve)
        );
        assert.strictEqual((await readStreamToBuffer(deadResp.data)).toString('utf8'), '{"action":"noop"}');
        const deadSwf = await new Promise((resolve) => br.turboBridgeTransformSwf(rawSwf, 'ok', resolve));
        assert.ok(deadSwf.equals(rawSwf));

        // Connection refused -> callback invoked exactly once with rawBuf
        br.turboBridgeDropCache();
        if (typeof server.closeAllConnections === 'function') server.closeAllConnections();
        await new Promise((resolve) => server.close(resolve));
        server = null;
        fs.writeFileSync(manifestPath, JSON.stringify({ port, pid: process.pid, version: 1 }));
        let calls = 0;
        const refusedSwf = await new Promise((resolve) => {
            br.turboBridgeTransformSwf(rawSwf, 'ok', (buf) => {
                calls += 1;
                resolve(buf);
            });
        });
        assert.strictEqual(calls, 1);
        assert.ok(refusedSwf.equals(rawSwf));
    } finally {
        if (server) {
            if (typeof server.closeAllConnections === 'function') server.closeAllConnections();
            await new Promise((resolve) => server.close(resolve));
        }
        try {
            fs.rmSync(tmpDir, { recursive: true, force: true });
        } catch (_) {}
    }

    console.log('bridge_runtime_test OK');
}

function buildFurnitureCacheAbc() {
    const b = new AbcBuilder();
    const intIdx = b.addInt(100);
    const mnCls = b.addQName('', 'FurnitureCache');
    const mnObj = b.addQName('', 'Object');
    const mnUint = b.addQName('', 'uint');
    const mnMax = b.addQName('', 'MAX_FURN');
    const mnList = b.addQName('', 'furnitureList');
    const mnEvict = b.addQName('', 'evict');
    const mnLen = b.addQName('', 'length');

    const mIinit = b.addMethod();
    const mCinit = b.addMethod();
    const mEvict = b.addMethod();

    b.addClass(
        mnCls, mnObj, mIinit, [],
        mCinit,
        [
            { kind: 6, name: mnMax, typeName: mnUint, vindex: intIdx, vkind: 3 },
            { kind: 0, name: mnList, typeName: mnObj },
            { kind: 1, name: mnEvict, method: mEvict },
        ]
    );

    const cinitCode = Buffer.concat([
        Buffer.from([0x5e]), u30(mnMax),
        Buffer.from([0x24, 100]),
        Buffer.from([0x68]), u30(mnMax),
        Buffer.from([0x47]),
    ]);
    const evictCode = Buffer.concat([
        Buffer.from([0x66]), u30(mnLen),
        Buffer.from([0x60]), u30(mnMax),
        Buffer.from([0x0e, 0x01, 0x00, 0x00]), // ifngt +1
        Buffer.from([0x47]),
        Buffer.from([0x66]), u30(mnLen),
        Buffer.from([0x60]), u30(mnMax),
        Buffer.from([0x17, 0x01, 0x00, 0x00]), // ifgt +1
        Buffer.from([0x47]),
    ]);

    b.addBody(mIinit, Buffer.from([0x47]));
    b.addBody(mCinit, cinitCode);
    b.addBody(mEvict, evictCode);
    return b.build();
}

function buildIconCacheAbc() {
    const b = new AbcBuilder();
    const intIdx = b.addInt(150);
    const mnCls = b.addQName('', 'IconCache');
    const mnObj = b.addQName('', 'Object');
    const mnInt = b.addQName('', 'int');
    const mnMax = b.addQName('', 'MAX_ICONS');
    const mnAdd = b.addQName('', 'addIconToCache');
    const mnLen = b.addQName('', 'length');

    const mIinit = b.addMethod();
    const mCinit = b.addMethod();
    const mAdd = b.addMethod();

    b.addClass(
        mnCls, mnObj, mIinit,
        [{ kind: 1, name: mnAdd, method: mAdd }],
        mCinit,
        [{ kind: 6, name: mnMax, typeName: mnInt, vindex: intIdx, vkind: 3 }]
    );

    // pushshort 150 (0x25, u30(150) = 0x96, 0x01) -> 3 bytes
    const cinitCode = Buffer.concat([
        Buffer.from([0x5e]), u30(mnMax),
        Buffer.from([0x25]), u30(150),
        Buffer.from([0x68]), u30(mnMax),
        Buffer.from([0x47]),
    ]);
    const addCode = Buffer.concat([
        Buffer.from([0x66]), u30(mnLen),
        Buffer.from([0x60]), u30(mnMax),
        Buffer.from([0x0e, 0x01, 0x00, 0x00]), // ifngt +1
        Buffer.from([0x47]),
    ]);

    b.addBody(mIinit, Buffer.from([0x47]));
    b.addBody(mCinit, cinitCode);
    b.addBody(mAdd, addCode);
    return b.build();
}

function buildWorldPerfAbc() {
    const b = new AbcBuilder();
    b.addNs(0x16, '');
    b.addQName('flash.system', 'System');
    const sMsg = b.addStr('maxLagTime cannot be less than frameTime');

    const mnObj = b.addQName('', 'Object');
    const mnWorld = b.addQName('', 'World');
    const mnInitLayers = b.addQName('', 'initLayers');
    const mnGetLayer = b.addQName('', 'getLayer');
    const mnOnEnter = b.addQName('', 'onEnterFrame');
    const mnMaxTicks = b.addQName('', 'maxTicksPerFrame');
    const mnDestroy = b.addQName('', 'destroy');
    const mnPlay = b.addQName('', 'play');
    const mnFrameTime = b.addQName('', '_frameTime');
    const mnMaxLag = b.addQName('', '_maxLagTime');

    const mIinit = b.addMethod();
    const mCinit = b.addMethod();
    const mInitLayers = b.addMethod();
    const mGetLayer = b.addMethod();
    const mOnEnter = b.addMethod();
    const mDestroy = b.addMethod();
    const mPlay = b.addMethod();

    b.addClass(
        mnWorld, mnObj, mIinit,
        [
            { kind: 1, name: mnInitLayers, method: mInitLayers },
            { kind: 1, name: mnGetLayer, method: mGetLayer },
            { kind: 1, name: mnOnEnter, method: mOnEnter },
            { kind: 3, name: mnMaxTicks, method: mGetLayer },
            { kind: 1, name: mnDestroy, method: mDestroy },
            { kind: 1, name: mnPlay, method: mPlay },
        ],
        mCinit, []
    );

    const playCode = Buffer.concat([
        Buffer.from([0xd0, 0x30]),
        Buffer.from([0xd0, 0x25]), u30(1000), Buffer.from([0xd1, 0xa3, 0x68]), u30(mnFrameTime),
        Buffer.from([0xd0, 0x66]), u30(mnMaxLag), Buffer.from([0x24, 0x00, 0xb0]),
        Buffer.from([0x12, 0x03, 0x00, 0x00]),
        Buffer.from([0x2c]), u30(sMsg), Buffer.from([0x29]),
        Buffer.from([0x02, 0x47]),
    ]);

    b.addBody(mIinit, Buffer.from([0x47]));
    b.addBody(mCinit, Buffer.from([0x47]));
    b.addBody(mInitLayers, Buffer.from([0x47]));
    b.addBody(mGetLayer, Buffer.from([0x47]));
    b.addBody(mOnEnter, Buffer.from([0x47]));
    b.addBody(mDestroy, Buffer.from([0xd0, 0x30, 0x47]), { maxStack: 2 });
    b.addBody(mPlay, playCode, { maxStack: 3 });
    return b.build();
}

function testMemoryAndWorldAbcPatches() {
    const rt = loadRuntime();

    // 1) Furniture cache (2 branch sites + cinit)
    const furnSrc = buildFurnitureCacheAbc();
    const furnRes = rt.turboPatchAbcFurnitureCache(furnSrc, 30);
    assert(furnRes, 'turboPatchAbcFurnitureCache must match');
    assert.strictEqual(furnRes.origLimit, 100);
    assert.strictEqual(furnRes.newLimit, 30);
    assert.strictEqual(furnRes.cinitPatched, true);
    assert.strictEqual(furnRes.patches.length, 3, 'expected cinit + 2 branch checks patched');

    // 2) Icon cache (pushshort 150 -> 40 + 1 branch check)
    const iconSrc = buildIconCacheAbc();
    const iconRes = rt.turboPatchAbcIconCache(iconSrc, 40);
    assert(iconRes, 'turboPatchAbcIconCache must match');
    assert.strictEqual(iconRes.origLimit, 150);
    assert.strictEqual(iconRes.newLimit, 40);
    assert.strictEqual(iconRes.cinitPatched, true);
    assert.strictEqual(iconRes.patches.length, 2, 'expected cinit + 1 branch check patched');
    assert.deepStrictEqual(Array.from(iconRes.patches[0].bytes), [0x24, 40, 0x02], 'pushshort must be nop-padded');

    // 3) World perf (destroy GC + play maxLagTime clamp + idempotency)
    const worldSrc = buildWorldPerfAbc();
    const worldRes = rt.turboPatchAbcWorldPerf(worldSrc);
    assert(worldRes, 'turboPatchAbcWorldPerf must match');
    assert.strictEqual(worldRes.worldGc, true);
    assert.strictEqual(worldRes.maxLagClamp, true);
    const parsed = rt.turboParseAbc(worldRes.abc, { parseInstanceTraits: true });
    assert(parsed, 'patched World ABC must re-parse cleanly');
    assert(parsed.strs.indexOf('pauseForGCIfCollectionImminent') > 0);
    for (const body of parsed.bodies) {
        const ops = rt.turboWalkAbcOps(worldRes.abc.slice(body.codeStart, body.codeEnd));
        assert(ops, 'World body ' + body.mi + ' ops must walk cleanly');
    }
    assert.strictEqual(rt.turboPatchAbcWorldPerf(worldRes.abc), null, 'World perf patch must be idempotent');

    console.log('memory_and_world_abc_test OK');
}

function testPriorityBoostStopsPolling() {
    const body = readSubstitutedRuntimeBody();
    const src =
        "const __pr = (function () {\n'use strict';\n" +
        body +
        "\nreturn { turboSchedulePriorityBoost };\n})();\n__pr;";

    const listeners = {};
    let metricsList = [{ pid: 101, type: 'Pepper Plugin' }, { pid: 102, type: 'GPU' }];
    let activeIntervals = 0;
    let clearedIntervals = 0;
    let setIntervalCalls = 0;
    let nextId = 1;

    const sandbox = createSandbox(false);
    sandbox.app = {
        getPath: () => __dirname,
        on: (ev, fn) => { listeners[ev] = fn; },
        getAppMetrics: () => metricsList,
        commandLine: { hasSwitch: () => false, getSwitchValue: () => '' },
    };
    sandbox.setTimeout = () => ({ unref() {} });
    sandbox.clearTimeout = () => {};
    sandbox.setInterval = () => {
        setIntervalCalls += 1;
        activeIntervals += 1;
        return { id: nextId++, unref() {} };
    };
    sandbox.clearInterval = () => {
        clearedIntervals += 1;
        if (activeIntervals > 0) activeIntervals -= 1;
    };
    const origRequire = sandbox.require;
    sandbox.require = (name) => {
        if (name === 'os') {
            return {
                constants: { priority: { PRIORITY_HIGH: -14, PRIORITY_ABOVE_NORMAL: -7 } },
                setPriority: () => {},
            };
        }
        return origRequire(name);
    };

    const rt = vm.runInContext(src, sandbox, { filename: 'tgc-prio-test.js' });
    rt.turboSchedulePriorityBoost();
    assert.strictEqual(setIntervalCalls, 0, 'interval must not start when both processes already boosted');
    assert.strictEqual(activeIntervals, 0);

    // Simulate GPU crash with new unboosted PID -> should re-arm polling until new GPU appears
    metricsList = [{ pid: 101, type: 'Pepper Plugin' }];
    assert.strictEqual(typeof listeners['gpu-process-crashed'], 'function');
    listeners['gpu-process-crashed']();
    assert.strictEqual(setIntervalCalls, 1, 'polling must re-arm after gpu-process-crashed');
    assert.strictEqual(activeIntervals, 1);

    // New GPU appears -> next trigger (simulated via browser-window-created) clears it
    metricsList = [{ pid: 101, type: 'Pepper Plugin' }, { pid: 202, type: 'GPU' }];
    listeners['browser-window-created']();
    assert.strictEqual(clearedIntervals, 1, 'interval must clear once both processes are boosted again');
    assert.strictEqual(activeIntervals, 0);

    console.log('priority_boost_polling_test OK');
}

function testNoWaterRippleAbc() {
    const rt = loadRuntime();
    const b = new AbcBuilder();
    const mnObj = b.addQName('', 'Object');
    const mnCls = b.addQName('', 'WaterRipple');
    const mnDisp = b.addQName('flash.filters', 'DisplacementMapFilter');
    const mnEvent = b.addQName('flash.events', 'Event');
    const mnTarget = b.addQName('', '_target');
    const mnEnter = b.addQName('', 'ENTER_FRAME');
    const mnOnEnter = b.addQName('', 'onEnterFrame');
    const mnAddListener = b.addQName('', 'addEventListener');
    const mnPerlin = b.addQName('', 'perlinNoise');
    const mnInit = b.addQName('', 'init');

    const mIinit = b.addMethod();
    const mCinit = b.addMethod();
    const mInit = b.addMethod();
    const mOnEnter = b.addMethod();

    b.addClass(
        mnCls, mnObj, mIinit,
        [
            { kind: 0, name: mnTarget, typeName: mnDisp },
            { kind: 1, name: mnInit, method: mInit },
            { kind: 1, name: mnOnEnter, method: mOnEnter },
        ],
        mCinit, []
    );

    const initCode = Buffer.concat([
        Buffer.from([0xd0, 0x30]),
        Buffer.from([0xd0, 0x66]), u30(mnTarget),
        Buffer.from([0x60]), u30(mnEvent),
        Buffer.from([0x66]), u30(mnEnter),
        Buffer.from([0xd0, 0x66]), u30(mnOnEnter),
        Buffer.from([0x4f]), u30(mnAddListener), u30(2),
        Buffer.from([0x47]),
    ]);
    const enterCode = Buffer.concat([
        Buffer.from([0xd0, 0x30]),
        Buffer.from([0xd0, 0x4f]), u30(mnPerlin), u30(0),
        Buffer.from([0x47]),
    ]);

    b.addBody(mIinit, Buffer.from([0x47]));
    b.addBody(mCinit, Buffer.from([0x47]));
    b.addBody(mInit, initCode, { maxStack: 4 });
    b.addBody(mOnEnter, enterCode, { maxStack: 2 });

    const abc = b.build();
    const res = rt.turboPatchAbcNoWaterRipple(abc);
    assert(res && res.patched, 'turboPatchAbcNoWaterRipple must match');
    const patched = Buffer.from(abc);
    const patch = res.patches[0];
    for (let i = 0; i < patch.bytes.length; i++) {
        patched[patch.absOff + i] = patch.bytes[i];
    }
    assert.strictEqual(rt.turboPatchAbcNoWaterRipple(patched), null, 'water ripple patch must be idempotent');
    console.log('no_water_ripple_test OK');
}

function testStripLayerBlendSwf() {
    const rt = loadRuntime({ stripLayerBlend: true });
    // Build minimal uncompressed SWF body: 1-byte RECT (nbits=0 -> 1 byte) + 2-byte fps + 2-byte frameCount = 5 bytes
    const hdr = Buffer.from([0x00, 0x00, 0x19, 0x01, 0x00]);
    const encTag = (tc, payload) => {
        const th = Buffer.allocUnsafe(2);
        th.writeUInt16LE((tc << 6) | payload.length, 0);
        return Buffer.concat([th, payload]);
    };
    // PlaceObject3 blendMode=2 (layer) with f1=0x02 (hasCharacter), f2=0x02 (hasBlendMode)
    const po3Layer = Buffer.from([0x02, 0x02, 0x01, 0x00, 0x02]);
    // PlaceObject3 blendMode=8 (add) — MUST be preserved
    const po3Add = Buffer.from([0x02, 0x02, 0x02, 0x00, 0x08]);
    const spritePayload = Buffer.concat([
        Buffer.from([0x01, 0x00, 0x01, 0x00]),
        encTag(70, po3Layer),
        encTag(70, po3Add),
        Buffer.from([0x40, 0x00, 0x00, 0x00]),
    ]);
    const body = Buffer.concat([hdr, encTag(39, spritePayload), Buffer.from([0x40, 0x00, 0x00, 0x00])]);
    const res = rt.turboFixSwfTimersFromBody(body, 19, false, true);
    assert(res, 'stripLayerBlend must modify SWF');
    assert.strictEqual(res.layerBlendsRemoved, 1, 'must strip only blendMode=2 layer and preserve add=8');
    console.log('strip_layer_blend_test OK');
}

runSuite();
testNotifsMultinameKind9();
testMemoryAndWorldAbcPatches();
testNoWaterRippleAbc();
testStripLayerBlendSwf();
testPriorityBoostStopsPolling();
testRuntimeIsolation();
testBridgeRuntime().catch((err) => {
    console.error(err);
    process.exit(1);
});
