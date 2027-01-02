function turboPatchAbcTimers(abc) {
    if (!abc || abc.length < 16) return null;
    if (abc.indexOf('setTimeout') < 0 && abc.indexOf('setInterval') < 0) return null;
    const parsed = turboParseAbc(abc);
    if (!parsed) return null;
    const {
        strs, strCount, strCountPos, strStart, strEnd,
        nss, mns, mnCount, mnCountPos, mnStart, mnEnd,
        bodies
    } = parsed;

    let stageStrIdx = -1;
    for (let i = 1; i < strs.length; i++) {
        if (strs[i] === 'stage') {
            stageStrIdx = i;
            break;
        }
    }

    let pubEmptyNs = -1;
    for (let i = 1; i < nss.length; i++) {
        if (nss[i] && nss[i].kind === 0x16 && nss[i].name === '') {
            pubEmptyNs = i;
            break;
        }
    }
    if (pubEmptyNs < 0) return null;

    const stMns = new Set();
    let stageMnIdx = -1;
    for (let i = 1; i < mns.length; i++) {
        const m = mns[i];
        if (m.kind === 7 || m.kind === 13) {
            if (m.kind === 7 && m.nsIdx === pubEmptyNs && m.name === 'stage' && stageMnIdx < 0) stageMnIdx = i;
            if ((m.name === 'setTimeout' || m.name === 'setInterval') && (m.ns === 'flash.utils' || m.ns === '')) {
                stMns.add(i);
            }
        } else if (m.kind === 9 || m.kind === 14) {
            if (m.name === 'setTimeout' || m.name === 'setInterval') stMns.add(i);
        }
    }
    if (stMns.size === 0) return null;

    // Pass 1: find setTimeout/setInterval closures and unconditional duplicate fork-bombs.
    const closureTargets = new Set();
    const forkBombs = new Map();
    for (let bi = 0; bi < bodies.length; bi++) {
        const b = bodies[bi];
        if (b.ec > 0) continue;
        const ops = turboWalkAbcOps(abc.slice(b.codeStart, b.codeEnd));
        if (!ops) continue;
        const stFindIdx = [];
        const stCallIdx = [];
        const fnsInMethod = [];
        let hasBranch = false;
        for (let k = 0; k < ops.length; k++) {
            const o = ops[k];
            if (o.op >= 0x0c && o.op <= 0x1a) hasBranch = true;
            if (o.op === 0x40) fnsInMethod.push(o.arg1);
            if (o.op === 0x5d && stMns.has(o.arg1)) stFindIdx.push(k);
            if ((o.op === 0x4f || o.op === 0x46) && stMns.has(o.arg1)) stCallIdx.push(k);
        }
        if (stCallIdx.length > 0) {
            for (let f = 0; f < fnsInMethod.length; f++) {
                closureTargets.add(fnsInMethod[f]);
            }
            if (!hasBranch && stCallIdx.length >= 2 && stFindIdx.length === stCallIdx.length) {
                const ranges = [];
                for (let j = 1; j < stCallIdx.length; j++) {
                    const fs = stFindIdx[j];
                    const cs = stCallIdx[j];
                    if (fs <= stCallIdx[j - 1] || cs <= fs) continue;
                    if (ops[cs].op !== 0x4f || ops[cs].arg2 !== 2) continue;
                    let hasSideEffectWrite = false;
                    for (let m = fs; m <= cs; m++) {
                        const mop = ops[m].op;
                        if (mop === 0x61 || mop === 0x68 || mop === 0x63 || (mop >= 0xd4 && mop <= 0xd7)) {
                            hasSideEffectWrite = true;
                            break;
                        }
                    }
                    if (!hasSideEffectWrite) {
                        ranges.push([ops[fs].pos, ops[cs].end]);
                    }
                }
                if (ranges.length > 0) {
                    forkBombs.set(bi, ranges);
                }
            }
        }
    }

    // Pass 2: select unguarded closures to prepend `getlex :stage; iftrue +1; returnvoid`.
    const bodyPatch = new Map();
    let closuresFixed = 0;
    let forksFixed = 0;
    for (let bi = 0; bi < bodies.length; bi++) {
        const b = bodies[bi];
        if (!closureTargets.has(b.mi) || b.ec > 0 || b.maxStack < 1) continue;
        const ops = turboWalkAbcOps(abc.slice(b.codeStart, b.codeEnd));
        if (!ops) continue;
        if (
            stageMnIdx >= 0 &&
            ops.length >= 3 &&
            ops[0].op === 0x60 && ops[0].arg1 === stageMnIdx &&
            ops[1].op === 0x11 &&
            ops[2].op === 0x47
        ) {
            continue;
        }
        let hasBranch = false;
        for (let k = 0; k < ops.length; k++) {
            if (ops[k].op >= 0x0c && ops[k].op <= 0x1a) {
                hasBranch = true;
                break;
            }
        }
        if (hasBranch) continue;
        bodyPatch.set(bi, 'guard');
        closuresFixed += 1;
    }

    forkBombs.forEach((ranges, bi) => {
        if (!bodyPatch.has(bi)) {
            bodyPatch.set(bi, ranges);
            forksFixed += ranges.length;
        }
    });

    if (closuresFixed === 0 && forksFixed === 0) return null;

    const needAddStr = stageStrIdx < 0 && closuresFixed > 0;
    const needAddMn = stageMnIdx < 0 && closuresFixed > 0;
    const finalStrIdx = needAddStr ? (strCount === 0 ? 1 : strCount) : stageStrIdx;
    const finalMnIdx = needAddMn ? (mnCount === 0 ? 1 : mnCount) : stageMnIdx;
    const guardBytes = Buffer.concat([
        Buffer.from([0x60]),
        turboWriteU30(finalMnIdx),
        Buffer.from([0x11, 0x01, 0x00, 0x00, 0x47])
    ]);

    const parts = [];
    parts.push(abc.slice(0, strCountPos));
    if (needAddStr) {
        parts.push(turboWriteU30(finalStrIdx + 1));
        parts.push(abc.slice(strStart, strEnd));
        parts.push(Buffer.from([5, 0x73, 0x74, 0x61, 0x67, 0x65]));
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

    let cur = mnEnd;
    for (let bi = 0; bi < bodies.length; bi++) {
        const act = bodyPatch.get(bi);
        if (!act) continue;
        const b = bodies[bi];
        if (act === 'guard') {
            parts.push(abc.slice(cur, b.clenPos));
            const origCode = abc.slice(b.codeStart, b.codeEnd);
            parts.push(turboWriteU30(guardBytes.length + origCode.length));
            parts.push(guardBytes, origCode);
            cur = b.codeEnd;
        } else {
            for (let ri = 0; ri < act.length; ri++) {
                const start = b.codeStart + act[ri][0];
                const end = b.codeStart + act[ri][1];
                parts.push(abc.slice(cur, start));
                parts.push(Buffer.alloc(end - start, 0x02));
                cur = end;
            }
        }
    }
    parts.push(abc.slice(cur));
    return { buf: Buffer.concat(parts), closuresFixed: closuresFixed, forksFixed: forksFixed };
}
function turboStripLayerBlendInSprite(tb) {
    let sp = 4;
    let count = 0;
    const subParts = [];
    let modified = false;
    while (sp + 2 <= tb.length) {
        const subStart = sp;
        const sth = tb.readUInt16LE(sp);
        sp += 2;
        const stc = sth >> 6;
        let stl = sth & 0x3f;
        if (stl === 0x3f) {
            if (sp + 4 > tb.length) return null;
            stl = tb.readUInt32LE(sp);
            sp += 4;
        }
        if (sp + stl > tb.length) return null;
        const stb = tb.slice(sp, sp + stl);
        sp += stl;

        if (stc === 70 && stl >= 5 && stb[1] === 0x02 && !(stb[0] & 0x80) && stb[stl - 1] === 2) {
            if (!modified) {
                modified = true;
                subParts.push(tb.slice(0, subStart));
            }
            const p2 = Buffer.allocUnsafe(stl - 2);
            p2[0] = stb[0];
            stb.copy(p2, 1, 2, stl - 1);
            const enc = turboEncodeSwfTag(26, p2);
            subParts.push(enc[0], enc[1]);
            count += 1;
            continue;
        }
        if (modified) {
            subParts.push(tb.slice(subStart, sp));
        }
        if (stc === 0) break;
    }
    if (!modified) return null;
    if (sp < tb.length) subParts.push(tb.slice(sp));
    return { payload: Buffer.concat(subParts), count: count };
}

function turboFixSwfTimersFromBody(body, ver, canStripRoot, stripLayerBlend) {
    try {
        if (!body || body.length < 12) return null;
        const hasTimerStrings = body.indexOf('setTimeout') >= 0 || body.indexOf('setInterval') >= 0;
        const doTimers = TURBO_FIX_SWF_TIMERS && hasTimerStrings;
        const doLayerBlend = !!stripLayerBlend;
        if (!doTimers && !canStripRoot && !doLayerBlend) return null;
        const nbits = body[0] >> 3;
        const hdrEnd = ((5 + 4 * nbits + 7) >> 3) + 4;
        if (hdrEnd > body.length) return null;

        let doStripRoot = false;
        let showFrameCount = 0;
        if (canStripRoot) {
            let scanPos = hdrEnd;
            let rootDisplayTags = 0;
            let hasDocClass = false;
            let hasExportedSym = false;
            let hasRootScript = false;
            while (scanPos + 2 <= body.length) {
                const th = body.readUInt16LE(scanPos);
                scanPos += 2;
                const tc = th >> 6;
                let tl = th & 0x3f;
                if (tl === 0x3f) {
                    if (scanPos + 4 > body.length) return null;
                    tl = body.readUInt32LE(scanPos);
                    scanPos += 4;
                }
                if (scanPos + tl > body.length) return null;
                const tagBodyStart = scanPos;
                scanPos += tl;
                if (tc === 0) break;
                if (tc === 1) {
                    showFrameCount += 1;
                } else if (tc === 4 || tc === 5 || tc === 26 || tc === 28 || tc === 70) {
                    rootDisplayTags += 1;
                } else if (tc === 12 || tc === 59) {
                    hasRootScript = true;
                } else if (tc === 82 && tl > 5) {
                    const mt = body.indexOf('MainTimeline', tagBodyStart);
                    if (mt >= 0 && mt < tagBodyStart + tl) {
                        hasRootScript = true;
                    }
                } else if (tc === 76 && tl >= 2) {
                    const cnt = body.readUInt16LE(tagBodyStart);
                    let sp = tagBodyStart + 2;
                    for (let i = 0; i < cnt && sp + 2 < tagBodyStart + tl; i++) {
                        const cid = body.readUInt16LE(sp);
                        sp += 2;
                        const nul = body.indexOf(0, sp);
                        if (nul < 0 || nul >= tagBodyStart + tl) break;
                        if (cid === 0) hasDocClass = true;
                        else hasExportedSym = true;
                        sp = nul + 1;
                    }
                }
            }
            doStripRoot = !!(rootDisplayTags > 0 && hasExportedSym && !hasDocClass && !hasRootScript);
            if (!doStripRoot && !doTimers && !doLayerBlend) return null;
        }

        const hdrBuf = Buffer.from(body.slice(0, hdrEnd));
        if (doStripRoot) {
            hdrBuf.writeUInt16LE(1, hdrEnd - 2);
        }
        let pos = hdrEnd;
        let totalClosures = 0;
        let totalForks = 0;
        let rootPlacesRemoved = 0;
        let rootFramesCollapsed = 0;
        let layerBlendsRemoved = 0;
        let seenShowFrames = 0;
        const outParts = [hdrBuf];

        while (pos + 2 <= body.length) {
            const tagStart = pos;
            const th = body.readUInt16LE(pos);
            pos += 2;
            const tc = th >> 6;
            let tl = th & 0x3f;
            if (tl === 0x3f) {
                if (pos + 4 > body.length) return null;
                tl = body.readUInt32LE(pos);
                pos += 4;
            }
            if (pos + tl > body.length) return null;
            const tb = body.slice(pos, pos + tl);
            pos += tl;

            if (doStripRoot && (tc === 4 || tc === 5 || tc === 26 || tc === 28 || tc === 70)) {
                rootPlacesRemoved += 1;
                continue;
            }
            if (doStripRoot && tc === 1) {
                seenShowFrames += 1;
                if (seenShowFrames < showFrameCount) {
                    rootFramesCollapsed += 1;
                    continue;
                }
            }
            if (doLayerBlend && tc === 39 && tl >= 4) {
                const sr = turboStripLayerBlendInSprite(tb);
                if (sr) {
                    const enc = turboEncodeSwfTag(39, sr.payload);
                    outParts.push(enc[0], enc[1]);
                    layerBlendsRemoved += sr.count;
                    continue;
                }
            }
            if (doLayerBlend && !doStripRoot && tc === 70 && tl >= 5 && tb[1] === 0x02 && !(tb[0] & 0x80) && tb[tl - 1] === 2) {
                const p2 = Buffer.allocUnsafe(tl - 2);
                p2[0] = tb[0];
                tb.copy(p2, 1, 2, tl - 1);
                const enc = turboEncodeSwfTag(26, p2);
                outParts.push(enc[0], enc[1]);
                layerBlendsRemoved += 1;
                continue;
            }
            if (doTimers && tc === 82 && tl > 5) {
                const nul = tb.indexOf(0, 4);
                if (nul > 0 && nul + 1 < tb.length) {
                    const abc = tb.slice(nul + 1);
                    const res = turboPatchAbcTimers(abc);
                    if (res) {
                        const newPayload = Buffer.concat([tb.slice(0, nul + 1), res.buf]);
                        const enc = turboEncodeSwfTag(82, newPayload);
                        outParts.push(enc[0], enc[1]);
                        totalClosures += res.closuresFixed;
                        totalForks += res.forksFixed;
                        continue;
                    }
                }
            }
            outParts.push(body.slice(tagStart, pos));
            if (tc === 0) break;
        }
        if (
            totalClosures === 0 &&
            totalForks === 0 &&
            rootPlacesRemoved === 0 &&
            rootFramesCollapsed === 0 &&
            layerBlendsRemoved === 0
        ) {
            return null;
        }

        const newBody = Buffer.concat(outParts);
        const swfHdr = Buffer.allocUnsafe(8);
        swfHdr.write('FWS', 0, 'ascii');
        swfHdr[3] = ver;
        swfHdr.writeUInt32LE(newBody.length + 8, 4);
        return {
            buf: Buffer.concat([swfHdr, newBody]),
            closures: totalClosures,
            forks: totalForks,
            rootPlaces: rootPlacesRemoved,
            rootFramesCollapsed: rootFramesCollapsed,
            layerBlendsRemoved: layerBlendsRemoved
        };
    } catch (_) {
        return null;
    }
}

function turboFixSwfTimers(rawBuf, canStripRoot, stripLayerBlend) {
    try {
        if (!turboZlib || !rawBuf || rawBuf.length < 16) return null;
        const sig = rawBuf.toString('ascii', 0, 3);
        const ver = rawBuf[3];
        if (ver < 8 || (sig !== 'CWS' && sig !== 'FWS')) return null;
        const body = sig === 'CWS' ? turboZlib.inflateSync(rawBuf.slice(8)) : rawBuf.slice(8);
        return turboFixSwfTimersFromBody(body, ver, canStripRoot, stripLayerBlend);
    } catch (_) {
        return null;
    }
}

function turboFixSwfTimersAsync(rawBuf, canStripRoot, stripLayerBlend, cb) {
    if (typeof stripLayerBlend === 'function') {
        cb = stripLayerBlend;
        stripLayerBlend = false;
    }
    turboInflateSwfBodyAsync(rawBuf, (body, ver) => {
        cb(body ? turboFixSwfTimersFromBody(body, ver, canStripRoot, stripLayerBlend) : null);
    });
}

