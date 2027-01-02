function turboPatchAbcAvatarCache(abc, limit, preParsed) {
    if (!abc || abc.length < 16) return null;
    if (abc.indexOf('removeSkeleton') < 0) return null;
    const parsed = (preParsed && preParsed.ints && preParsed.classes && preParsed.classes.length > 0 && preParsed.classes[0].traits)
        ? preParsed
        : turboParseAbc(abc, { parseInts: true, parseClassTraits: true });
    if (!parsed) return null;

    const { ints, strs, mns, classes, bodies } = parsed;
    let remSkelStrIdx = -1;
    let intStrIdx = -1;
    let lengthStrIdx = -1;
    for (let i = 1; i < strs.length; i++) {
        const s = strs[i];
        if (s === 'removeSkeleton' && remSkelStrIdx < 0) remSkelStrIdx = i;
        else if (s === 'int' && intStrIdx < 0) intStrIdx = i;
        else if (s === 'length' && lengthStrIdx < 0) lengthStrIdx = i;
    }
    if (remSkelStrIdx < 0 || lengthStrIdx < 0) return null;

    const mnNameIdx = (idx) => (idx < mns.length ? mns[idx].nameIdx : 0);

    let target = null;
    for (let i = 0; i < classes.length; i++) {
        const cls = classes[i];
        let hasRemoveSkeleton = false;
        const intConsts = [];
        const staticMethods = [];
        for (let t = 0; t < cls.traits.length; t++) {
            const tr = cls.traits[t];
            if (tr.kind === 0 || tr.kind === 6) {
                if (intStrIdx >= 0 && mnNameIdx(tr.typeIdx) === intStrIdx) {
                    const val = (tr.vkind === 3 && tr.vindex < ints.length) ? ints[tr.vindex] : -1;
                    intConsts.push({ mnIdx: tr.nameIdx, val: val });
                }
            } else if (tr.kind >= 1 && tr.kind <= 3) {
                if (tr.kind === 1) {
                    staticMethods.push(tr.val);
                    if (mnNameIdx(tr.nameIdx) === remSkelStrIdx) {
                        hasRemoveSkeleton = true;
                    }
                }
            }
        }
        if (hasRemoveSkeleton && intConsts.length >= 1 && staticMethods.length >= 3) {
            let chosen = null;
            for (let j = 0; j < intConsts.length; j++) {
                if (intConsts[j].val >= 20 && intConsts[j].val <= 1000) {
                    chosen = intConsts[j];
                    break;
                }
            }
            if (!chosen && intConsts.length === 1) chosen = intConsts[0];
            if (chosen) {
                target = {
                    cinit: cls.cinit,
                    constMnIdx: chosen.mnIdx,
                    origLimit: chosen.val,
                    staticMethodSet: new Set(staticMethods)
                };
            }
        }
    }
    if (!target) return null;

    const patches = [];
    let cinitPatched = false;
    let putPatched = false;
    let origLimit = target.origLimit > 0 ? target.origLimit : 100;

    for (let i = 0; i < bodies.length; i++) {
        const b = bodies[i];
        if (b.mi !== target.cinit && !target.staticMethodSet.has(b.mi)) continue;
        const code = abc.slice(b.codeStart, b.codeEnd);
        const ops = turboWalkAbcOps(code);
        if (!ops) continue;

        if (b.mi === target.cinit) {
            for (let k = 0; k <= ops.length - 3; k++) {
                if (
                    ops[k].op === 0x5e && ops[k].arg1 === target.constMnIdx &&
                    ops[k + 1].op === 0x24 && ops[k + 1].arg1 > limit &&
                    ops[k + 2].op === 0x68 && ops[k + 2].arg1 === target.constMnIdx
                ) {
                    origLimit = ops[k + 1].arg1;
                    patches.push({ absOff: b.codeStart + ops[k + 1].pos + 1, bytes: [limit] });
                    cinitPatched = true;
                }
            }
        }
        if (target.staticMethodSet.has(b.mi)) {
            for (let k = 0; k <= ops.length - 3; k++) {
                if (
                    ops[k].op === 0x66 && mnNameIdx(ops[k].arg1) === lengthStrIdx &&
                    ops[k + 1].op === 0x60 && ops[k + 1].arg1 === target.constMnIdx &&
                    (ops[k + 2].op === 0x0e || ops[k + 2].op === 0x16)
                ) {
                    const len = ops[k + 1].end - ops[k + 1].pos;
                    if (len >= 2) {
                        const rep = new Array(len);
                        rep[0] = 0x24;
                        rep[1] = limit;
                        for (let z = 2; z < len; z++) rep[z] = 0x02;
                        patches.push({ absOff: b.codeStart + ops[k + 1].pos, bytes: rep });
                        putPatched = true;
                    }
                }
            }
        }
    }

    if (!putPatched) return null;
    return { patches: patches, origLimit: origLimit, newLimit: limit, cinitPatched: cinitPatched };
}

function turboPatchIntConstCache(abc, parsed, target, limit) {
    const { strs, mns, bodies } = parsed;
    let lengthStrIdx = -1;
    for (let i = 1; i < strs.length; i++) {
        if (strs[i] === 'length') {
            lengthStrIdx = i;
            break;
        }
    }
    if (lengthStrIdx < 0) return null;
    const mnNameIdx = (idx) => (idx < mns.length ? mns[idx].nameIdx : 0);

    const patches = [];
    let cinitPatched = false;
    let checkPatched = false;
    let origLimit = target.origLimit > 0 ? target.origLimit : 100;

    for (let i = 0; i < bodies.length; i++) {
        const b = bodies[i];
        const isCinit = b.mi === target.cinit;
        const isMethod = target.methodSet.has(b.mi);
        if (!isCinit && !isMethod) continue;
        const code = abc.slice(b.codeStart, b.codeEnd);
        const ops = turboWalkAbcOps(code);
        if (!ops) continue;

        if (isCinit) {
            for (let k = 0; k <= ops.length - 3; k++) {
                const pushOp = ops[k + 1];
                if (
                    ops[k].op === 0x5e && ops[k].arg1 === target.constMnIdx &&
                    (pushOp.op === 0x24 || pushOp.op === 0x25) && pushOp.arg1 > limit &&
                    ops[k + 2].op === 0x68 && ops[k + 2].arg1 === target.constMnIdx
                ) {
                    const len = pushOp.end - pushOp.pos;
                    if (len >= 2) {
                        origLimit = pushOp.arg1;
                        const rep = new Array(len);
                        rep[0] = 0x24;
                        rep[1] = limit;
                        for (let z = 2; z < len; z++) rep[z] = 0x02;
                        patches.push({ absOff: b.codeStart + pushOp.pos, bytes: rep });
                        cinitPatched = true;
                    }
                }
            }
        }
        if (isMethod) {
            for (let k = 0; k <= ops.length - 3; k++) {
                const getOp = ops[k + 1];
                const brOp = ops[k + 2];
                if (
                    ops[k].op === 0x66 && mnNameIdx(ops[k].arg1) === lengthStrIdx &&
                    getOp.op === 0x60 && getOp.arg1 === target.constMnIdx &&
                    brOp.op >= 0x0c && brOp.op <= 0x18
                ) {
                    const len = getOp.end - getOp.pos;
                    if (len >= 2) {
                        const rep = new Array(len);
                        rep[0] = 0x24;
                        rep[1] = limit;
                        for (let z = 2; z < len; z++) rep[z] = 0x02;
                        patches.push({ absOff: b.codeStart + getOp.pos, bytes: rep });
                        checkPatched = true;
                    }
                }
            }
        }
    }

    if (!checkPatched) return null;
    return { patches: patches, origLimit: origLimit, newLimit: limit, cinitPatched: cinitPatched };
}

function turboPatchAbcFurnitureCache(abc, limit, preParsed) {
    if (!abc || abc.length < 16 || abc.indexOf('furnitureList') < 0) return null;
    const parsed = (preParsed && preParsed.ints && preParsed.classes && preParsed.classes.length > 0 && preParsed.classes[0].traits)
        ? preParsed
        : turboParseAbc(abc, { parseInts: true, parseClassTraits: true });
    if (!parsed) return null;
    const { ints, strs, mns, classes } = parsed;
    let furnStrIdx = -1;
    let intStrIdx = -1;
    let uintStrIdx = -1;
    for (let i = 1; i < strs.length; i++) {
        const s = strs[i];
        if (s === 'furnitureList' && furnStrIdx < 0) furnStrIdx = i;
        else if (s === 'int' && intStrIdx < 0) intStrIdx = i;
        else if (s === 'uint' && uintStrIdx < 0) uintStrIdx = i;
    }
    if (furnStrIdx < 0) return null;
    const mnNameIdx = (idx) => (idx < mns.length ? mns[idx].nameIdx : 0);

    let target = null;
    for (let i = 0; i < classes.length; i++) {
        const cls = classes[i];
        let hasFurnList = false;
        const intConsts = [];
        const staticMethods = [];
        for (let t = 0; t < cls.traits.length; t++) {
            const tr = cls.traits[t];
            if (tr.kind === 0 || tr.kind === 6) {
                if (mnNameIdx(tr.nameIdx) === furnStrIdx) hasFurnList = true;
                const tNameIdx = mnNameIdx(tr.typeIdx);
                if ((intStrIdx >= 0 && tNameIdx === intStrIdx) || (uintStrIdx >= 0 && tNameIdx === uintStrIdx)) {
                    const val = (tr.vkind === 3 && tr.vindex < ints.length) ? ints[tr.vindex] : -1;
                    intConsts.push({ mnIdx: tr.nameIdx, val: val });
                }
            } else if (tr.kind === 1) {
                staticMethods.push(tr.val);
            }
        }
        if (hasFurnList && intConsts.length >= 1 && staticMethods.length >= 1) {
            let chosen = null;
            for (let j = 0; j < intConsts.length; j++) {
                if (intConsts[j].val > limit && intConsts[j].val <= 1000) {
                    chosen = intConsts[j];
                    break;
                }
            }
            if (chosen) {
                target = {
                    cinit: cls.cinit,
                    constMnIdx: chosen.mnIdx,
                    origLimit: chosen.val,
                    methodSet: new Set(staticMethods)
                };
                break;
            }
        }
    }
    if (!target) return null;
    return turboPatchIntConstCache(abc, parsed, target, limit);
}

function turboPatchAbcIconCache(abc, limit, preParsed) {
    if (!abc || abc.length < 16 || abc.indexOf('addIconToCache') < 0) return null;
    const parsed = (preParsed && preParsed.ints && preParsed.instances && preParsed.classes &&
        (preParsed.instances.length === 0 || preParsed.instances[0].traits) &&
        (preParsed.classes.length === 0 || preParsed.classes[0].traits))
        ? preParsed
        : turboParseAbc(abc, { parseInts: true, parseInstanceTraits: true, parseClassTraits: true });
    if (!parsed) return null;
    const { ints, strs, mns, instances, classes } = parsed;
    let addIconStrIdx = -1;
    let intStrIdx = -1;
    let uintStrIdx = -1;
    for (let i = 1; i < strs.length; i++) {
        const s = strs[i];
        if (s === 'addIconToCache' && addIconStrIdx < 0) addIconStrIdx = i;
        else if (s === 'int' && intStrIdx < 0) intStrIdx = i;
        else if (s === 'uint' && uintStrIdx < 0) uintStrIdx = i;
    }
    if (addIconStrIdx < 0) return null;
    const mnNameIdx = (idx) => (idx < mns.length ? mns[idx].nameIdx : 0);

    let target = null;
    for (let i = 0; i < instances.length; i++) {
        const inst = instances[i];
        const cls = classes[i];
        let addIconMi = -1;
        for (let t = 0; t < inst.traits.length; t++) {
            const tr = inst.traits[t];
            if (tr.kind === 1 && mnNameIdx(tr.nameIdx) === addIconStrIdx) {
                addIconMi = tr.val;
                break;
            }
        }
        if (addIconMi < 0) continue;
        let chosen = null;
        for (let t = 0; t < cls.traits.length; t++) {
            const tr = cls.traits[t];
            if (tr.kind === 0 || tr.kind === 6) {
                const tNameIdx = mnNameIdx(tr.typeIdx);
                if ((intStrIdx >= 0 && tNameIdx === intStrIdx) || (uintStrIdx >= 0 && tNameIdx === uintStrIdx)) {
                    const val = (tr.vkind === 3 && tr.vindex < ints.length) ? ints[tr.vindex] : -1;
                    if (val > limit && val <= 1000) {
                        chosen = { mnIdx: tr.nameIdx, val: val };
                        break;
                    }
                }
            }
        }
        if (chosen) {
            target = {
                cinit: cls.cinit,
                constMnIdx: chosen.mnIdx,
                origLimit: chosen.val,
                methodSet: new Set([addIconMi])
            };
            break;
        }
    }
    if (!target) return null;
    return turboPatchIntConstCache(abc, parsed, target, limit);
}

function turboAbcHasJumpTo(code, ops, targetPos) {
    for (let k = 0; k < ops.length; k++) {
        const o = ops[k];
        if (o.op >= 0x0c && o.op <= 0x1a) {
            let off = code[o.pos + 1] | (code[o.pos + 2] << 8) | (code[o.pos + 3] << 16);
            if (off & 0x800000) off |= ~0xffffff;
            if (o.end + off === targetPos) return true;
        }
    }
    return false;
}

function turboPatchAbcWorldPerf(abc, preParsed, opts) {
    if (!abc || abc.length < 32 || abc.indexOf('maxTicksPerFrame') < 0 || abc.indexOf('initLayers') < 0) {
        return null;
    }
    const wantGc = !opts || opts.gc !== false;
    const wantLag = !opts || opts.lag !== false;
    if (!wantGc && !wantLag) return null;
    try {
        const parsed = (preParsed && preParsed.instances && (preParsed.instances.length === 0 || preParsed.instances[0].traits))
            ? preParsed
            : turboParseAbc(abc, { parseInstanceTraits: true });
        if (!parsed) return null;
        const {
            strs, strCount, strCountPos, strStart, strEnd,
            nss, mns, mnCount, mnCountPos, mnStart, mnEnd,
            instances, bodies
        } = parsed;

        const mnName = (idx) => (idx < mns.length ? mns[idx].name : '');
        let destroyMi = -1;
        let playMi = -1;
        for (let i = 0; i < instances.length; i++) {
            const traits = instances[i].traits;
            let hasInitLayers = false;
            let hasGetLayer = false;
            let hasOnEnterFrame = false;
            let hasMaxTicks = false;
            let dMi = -1;
            let pMi = -1;
            for (let t = 0; t < traits.length; t++) {
                const tr = traits[t];
                const nm = mnName(tr.nameIdx);
                if (nm === 'initLayers') hasInitLayers = true;
                else if (nm === 'getLayer') hasGetLayer = true;
                else if (nm === 'onEnterFrame') hasOnEnterFrame = true;
                else if (nm === 'maxTicksPerFrame') hasMaxTicks = true;
                else if (nm === 'destroy' && tr.kind === 1) dMi = tr.val;
                else if (nm === 'play' && tr.kind === 1) pMi = tr.val;
            }
            if (hasInitLayers && hasGetLayer && hasOnEnterFrame && hasMaxTicks && dMi >= 0 && pMi >= 0) {
                destroyMi = dMi;
                playMi = pMi;
                break;
            }
        }
        if (destroyMi < 0 || playMi < 0) return null;

        const bodyMap = new Map();
        for (let i = 0; i < bodies.length; i++) bodyMap.set(bodies[i].mi, bodies[i]);

        const replacements = [];
        let patchedDestroy = false;
        let patchedPlay = false;
        let needAddStr = false;
        let needAddMn = false;
        let finalStrIdx = -1;
        let finalMnIdx = -1;

        const buildBody = (b, maxStack, newCode) => Buffer.concat([
            turboWriteU30(b.mi),
            turboWriteU30(maxStack),
            turboWriteU30(b.localCount),
            turboWriteU30(b.initScope),
            turboWriteU30(b.maxScope),
            turboWriteU30(newCode.length),
            newCode,
            abc.slice(b.codeEnd, b.bodyEnd)
        ]);

        // 1) World::destroy -> System.pauseForGCIfCollectionImminent(0.25)
        const mnSystem = turboAbcFindQName(parsed, 'flash.system', 'System');
        let pubEmptyNs = -1;
        for (let i = 1; i < nss.length; i++) {
            if (nss[i] && nss[i].kind === 0x16 && nss[i].name === '') {
                pubEmptyNs = i;
                break;
            }
        }
        const destroyBody = wantGc ? bodyMap.get(destroyMi) : null;
        if (mnSystem >= 0 && pubEmptyNs >= 0 && destroyBody && destroyBody.ec === 0) {
            const dCode = abc.slice(destroyBody.codeStart, destroyBody.codeEnd);
            const dOps = turboWalkAbcOps(dCode);
            if (dOps && dOps.length > 0) {
                const lastOp = dOps[dOps.length - 1];
                if (lastOp.op === 0x47 && !turboAbcHasJumpTo(dCode, dOps, lastOp.pos)) {
                    const gcName = 'pauseForGCIfCollectionImminent';
                    let gcStrIdx = -1;
                    for (let i = 1; i < strs.length; i++) {
                        if (strs[i] === gcName) {
                            gcStrIdx = i;
                            break;
                        }
                    }
                    let gcMnIdx = turboAbcFindQName(parsed, '', gcName);
                    let alreadyPatched = false;
                    if (gcMnIdx >= 0) {
                        for (let k = 0; k < dOps.length; k++) {
                            if ((dOps[k].op === 0x4f || dOps[k].op === 0x46) && dOps[k].arg1 === gcMnIdx) {
                                alreadyPatched = true;
                                break;
                            }
                        }
                    }
                    if (!alreadyPatched) {
                        needAddStr = gcStrIdx < 0;
                        needAddMn = gcMnIdx < 0;
                        finalStrIdx = needAddStr ? (strCount === 0 ? 1 : strCount) : gcStrIdx;
                        finalMnIdx = needAddMn ? (mnCount === 0 ? 1 : mnCount) : gcMnIdx;
                        const e = turboCreateAbcEmitter();
                        e.opMn(0x60, mnSystem);
                        e.b(0x24, 0x01, 0x24, 0x04, 0xa3);
                        e.opMnU(0x4f, finalMnIdx, 1);
                        const newDestroyCode = Buffer.concat([dCode.slice(0, lastOp.pos), e.build(), Buffer.from([0x47])]);
                        replacements.push({
                            bodyStart: destroyBody.bodyStart,
                            bodyEnd: destroyBody.bodyEnd,
                            buf: buildBody(destroyBody, Math.max(destroyBody.maxStack, 4), newDestroyCode)
                        });
                        patchedDestroy = true;
                    }
                }
            }
        }

        // 2) World::play -> clamp negative maxLagTime to frameTime * 5 to prevent Error #1502 spiral-of-death
        const playBody = wantLag ? bodyMap.get(playMi) : null;
        if (playBody && playBody.ec === 0) {
            const pCode = abc.slice(playBody.codeStart, playBody.codeEnd);
            const pOps = turboWalkAbcOps(pCode);
            if (pOps && pOps.length > 0) {
                const lastOp = pOps[pOps.length - 1];
                if (lastOp.op === 0x47 && !turboAbcHasJumpTo(pCode, pOps, lastOp.pos)) {
                    let hasMsg = false;
                    let mnFrameTime = -1;
                    let mnMaxLag = -1;
                    for (let k = 0; k < pOps.length; k++) {
                        const o = pOps[k];
                        if (o.op === 0x2c && strs[o.arg1] === 'maxLagTime cannot be less than frameTime') {
                            hasMsg = true;
                        }
                        if (
                            mnFrameTime < 0 && k + 3 < pOps.length &&
                            o.op === 0x25 && o.arg1 === 1000 &&
                            pOps[k + 1].op === 0xd1 &&
                            pOps[k + 2].op === 0xa3 &&
                            (pOps[k + 3].op === 0x68 || pOps[k + 3].op === 0x61)
                        ) {
                            mnFrameTime = pOps[k + 3].arg1;
                        }
                        if (
                            mnMaxLag < 0 && k + 3 < pOps.length &&
                            o.op === 0xd0 &&
                            pOps[k + 1].op === 0x66 &&
                            pOps[k + 2].op === 0x24 && pOps[k + 2].arg1 === 0 &&
                            pOps[k + 3].op === 0xb0
                        ) {
                            mnMaxLag = pOps[k + 1].arg1;
                        }
                    }
                    if (hasMsg && mnFrameTime >= 0 && mnMaxLag >= 0) {
                        let alreadyClamped = false;
                        for (let k = 0; k < pOps.length; k++) {
                            if ((pOps[k].op === 0x61 || pOps[k].op === 0x68) && pOps[k].arg1 === mnMaxLag) {
                                alreadyClamped = true;
                                break;
                            }
                        }
                        if (!alreadyClamped) {
                            const se = turboCreateAbcEmitter();
                            se.b(0xd0, 0xd0);
                            se.opMn(0x66, mnFrameTime);
                            se.b(0x24, 0x05, 0xa2);
                            se.opMn(0x61, mnMaxLag);
                            const setBlock = se.build();

                            const ie = turboCreateAbcEmitter();
                            ie.b(0xd0);
                            ie.opMn(0x66, mnMaxLag);
                            ie.b(0x24, 0x00, 0x18);
                            ie.s24(setBlock.length);
                            ie.parts.push(setBlock);

                            const newPlayCode = Buffer.concat([pCode.slice(0, lastOp.pos), ie.build(), Buffer.from([0x47])]);
                            replacements.push({
                                bodyStart: playBody.bodyStart,
                                bodyEnd: playBody.bodyEnd,
                                buf: buildBody(playBody, Math.max(playBody.maxStack, 4), newPlayCode)
                            });
                            patchedPlay = true;
                        }
                    }
                }
            }
        }

        if (!patchedDestroy && !patchedPlay) return null;

        const parts = [];
        parts.push(abc.slice(0, strCountPos));
        if (needAddStr) {
            const gcBuf = Buffer.from('pauseForGCIfCollectionImminent', 'utf8');
            parts.push(turboWriteU30(finalStrIdx + 1));
            parts.push(abc.slice(strStart, strEnd));
            parts.push(turboWriteU30(gcBuf.length), gcBuf);
        } else {
            parts.push(abc.slice(strCountPos, strEnd));
        }
        parts.push(abc.slice(strEnd, mnCountPos));
        if (needAddMn) {
            parts.push(turboWriteU30(finalMnIdx + 1));
            parts.push(abc.slice(mnStart, mnEnd));
            parts.push(Buffer.from([0x07]), turboWriteU30(pubEmptyNs), turboWriteU30(finalStrIdx));
        } else {
            parts.push(abc.slice(mnCountPos, mnEnd));
        }

        replacements.sort((a, b) => a.bodyStart - b.bodyStart);
        let cur = mnEnd;
        for (let i = 0; i < replacements.length; i++) {
            const rep = replacements[i];
            parts.push(abc.slice(cur, rep.bodyStart));
            parts.push(rep.buf);
            cur = rep.bodyEnd;
        }
        parts.push(abc.slice(cur));

        return {
            abc: Buffer.concat(parts),
            worldGc: patchedDestroy,
            maxLagClamp: patchedPlay
        };
    } catch (_) {
        return null;
    }
}

function turboPatchAbcNoWaterRipple(abc, preParsed) {
    if (!abc || abc.length < 32 || abc.indexOf('DisplacementMapFilter') < 0 || abc.indexOf('perlinNoise') < 0) {
        return null;
    }
    try {
        const parsed = (preParsed && preParsed.instances && (preParsed.instances.length === 0 || preParsed.instances[0].traits))
            ? preParsed
            : turboParseAbc(abc, { parseInstanceTraits: true });
        if (!parsed) return null;
        const { mns, instances, bodies } = parsed;
        const mnDisp = turboAbcFindQName(parsed, 'flash.filters', 'DisplacementMapFilter');
        const mnEvent = turboAbcFindQName(parsed, 'flash.events', 'Event');
        if (mnDisp < 0 || mnEvent < 0) return null;
        const mnName = (idx) => (idx < mns.length ? mns[idx].name : '');

        let initMi = -1;
        let onEnterMi = -1;
        for (let i = 0; i < instances.length; i++) {
            const traits = instances[i].traits;
            let hasDisp = false;
            let iMi = -1;
            let eMi = -1;
            for (let t = 0; t < traits.length; t++) {
                const tr = traits[t];
                if ((tr.kind === 0 || tr.kind === 6) && tr.typeIdx === mnDisp) {
                    hasDisp = true;
                } else if (tr.kind === 1) {
                    const nm = mnName(tr.nameIdx);
                    if (nm === 'init') iMi = tr.val;
                    else if (nm === 'onEnterFrame') eMi = tr.val;
                }
            }
            if (hasDisp && iMi >= 0 && eMi >= 0) {
                initMi = iMi;
                onEnterMi = eMi;
                break;
            }
        }
        if (initMi < 0 || onEnterMi < 0) return null;

        let initBody = null;
        let onEnterBody = null;
        for (let i = 0; i < bodies.length; i++) {
            const b = bodies[i];
            if (b.mi === initMi) initBody = b;
            else if (b.mi === onEnterMi) onEnterBody = b;
            if (initBody && onEnterBody) break;
        }
        if (!initBody || !onEnterBody || initBody.ec !== 0) return null;

        const eOps = turboWalkAbcOps(abc.slice(onEnterBody.codeStart, onEnterBody.codeEnd));
        if (!eOps) return null;
        let callsPerlin = false;
        for (let k = 0; k < eOps.length; k++) {
            const o = eOps[k];
            if ((o.op === 0x46 || o.op === 0x4f) && mnName(o.arg1) === 'perlinNoise') {
                callsPerlin = true;
                break;
            }
        }
        if (!callsPerlin) return null;

        const iCode = abc.slice(initBody.codeStart, initBody.codeEnd);
        const iOps = turboWalkAbcOps(iCode);
        if (!iOps) return null;

        for (let k = 0; k <= iOps.length - 7; k++) {
            if (
                iOps[k].op === 0xd0 &&
                iOps[k + 1].op === 0x66 &&
                iOps[k + 2].op === 0x60 && iOps[k + 2].arg1 === mnEvent &&
                iOps[k + 3].op === 0x66 && mnName(iOps[k + 3].arg1) === 'ENTER_FRAME' &&
                iOps[k + 4].op === 0xd0 &&
                iOps[k + 5].op === 0x66 && mnName(iOps[k + 5].arg1) === 'onEnterFrame' &&
                iOps[k + 6].op === 0x4f && mnName(iOps[k + 6].arg1) === 'addEventListener' && iOps[k + 6].arg2 === 2
            ) {
                const startPos = iOps[k].pos;
                const endPos = iOps[k + 6].end;
                let hasInnerJump = false;
                for (let j = 0; j < iOps.length; j++) {
                    const o = iOps[j];
                    if (o.op >= 0x0c && o.op <= 0x1a) {
                        let off = iCode[o.pos + 1] | (iCode[o.pos + 2] << 8) | (iCode[o.pos + 3] << 16);
                        if (off & 0x800000) off |= ~0xffffff;
                        const tgt = o.end + off;
                        if (tgt > startPos && tgt < endPos) {
                            hasInnerJump = true;
                            break;
                        }
                    }
                }
                if (hasInnerJump) continue;
                const nops = new Array(endPos - startPos);
                for (let z = 0; z < nops.length; z++) nops[z] = 0x02;
                return {
                    patches: [{ absOff: initBody.codeStart + startPos, bytes: nops }],
                    patched: true
                };
            }
        }
        return null;
    } catch (_) {
        return null;
    }
}
