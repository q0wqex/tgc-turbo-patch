function turboFixAvatarCacheFromBody(body, ver) {
    try {
        if (!body || body.length < 12) return null;
        const wantSkel = TURBO_FIX_SWF_TIMERS && body.indexOf('removeSkeleton') >= 0;
        const wantMemCaches = TURBO_FIX_SWF_TIMERS && TURBO_ABC_MEM_CACHES && (
            body.indexOf('furnitureList') >= 0 ||
            body.indexOf('addIconToCache') >= 0
        );
        const wantWorld = TURBO_FIX_SWF_TIMERS && (TURBO_ABC_WORLD_GC || TURBO_ABC_WORLD_LAG) && body.indexOf('maxTicksPerFrame') >= 0;
        const wantWater = TURBO_ABC_NO_WATER_RIPPLE && body.indexOf('DisplacementMapFilter') >= 0 && body.indexOf('perlinNoise') >= 0;
        const wantNotifs = TURBO_HIDE_INFO_NOTIFS && body.indexOf('buddyOnlineTitle') >= 0;
        const wantTransfer = TURBO_EDITABLE_TRANSFER && body.indexOf('TransferResourceNumericStepperBg@ui') >= 0;
        if (!wantSkel && !wantMemCaches && !wantWorld && !wantWater && !wantNotifs && !wantTransfer) return null;
        const nbits = body[0] >> 3;
        const hdrEnd = ((5 + 4 * nbits + 7) >> 3) + 4;
        if (hdrEnd > body.length) return null;

        let pos = hdrEnd;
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
            const tbStart = pos;
            pos += tl;

            if (tc === 82 && tl > 5) {
                const tb = body.slice(tbStart, tbStart + tl);
                const nul = tb.indexOf(0, 4);
                if (nul > 0 && nul + 1 < tb.length) {
                    const abcOrig = tb.slice(nul + 1);
                    const preParsed = turboParseAbc(abcOrig, {
                        parseInts: true,
                        parseInstanceTraits: true,
                        parseClassTraits: true
                    });
                    const resAv = wantSkel ? turboPatchAbcAvatarCache(abcOrig, TURBO_AVATAR_CACHE_LIMIT, preParsed) : null;
                    const resFurn = wantMemCaches ? turboPatchAbcFurnitureCache(abcOrig, TURBO_FURNITURE_CACHE_LIMIT, preParsed) : null;
                    const resIcon = wantMemCaches ? turboPatchAbcIconCache(abcOrig, TURBO_ICON_CACHE_LIMIT, preParsed) : null;
                    const resWater = wantWater ? turboPatchAbcNoWaterRipple(abcOrig, preParsed) : null;
                    const resNf = wantNotifs ? turboPatchAbcHideInfoNotifs(abcOrig, preParsed) : null;
                    let abcWork = abcOrig;
                    if (resAv || resFurn || resIcon || resWater || resNf) {
                        abcWork = Buffer.from(abcOrig);
                        if (resAv) turboApplyAbcInPlacePatches(abcWork, resAv.patches);
                        if (resFurn) turboApplyAbcInPlacePatches(abcWork, resFurn.patches);
                        if (resIcon) turboApplyAbcInPlacePatches(abcWork, resIcon.patches);
                        if (resWater) turboApplyAbcInPlacePatches(abcWork, resWater.patches);
                        if (resNf) turboApplyAbcInPlacePatches(abcWork, resNf.patches);
                    }
                    const resWorld = wantWorld
                        ? turboPatchAbcWorldPerf(abcWork, preParsed, { gc: TURBO_ABC_WORLD_GC, lag: TURBO_ABC_WORLD_LAG })
                        : null;
                    if (resWorld) abcWork = resWorld.abc;
                    const resTr = wantTransfer ? turboPatchAbcEditableTransfer(abcWork, resWorld ? null : preParsed) : null;
                    if (resTr) abcWork = resTr.abc;
                    if (resAv || resFurn || resIcon || resWater || resNf || resWorld || resTr) {
                        let outBody;
                        if (resWorld || resTr) {
                            const newTagPayload = Buffer.concat([tb.slice(0, nul + 1), abcWork]);
                            const newTag = turboEncodeSwfTag(82, newTagPayload);
                            outBody = Buffer.concat([body.slice(0, tagStart), newTag[0], newTag[1], body.slice(pos)]);
                        } else {
                            const tagAbcOffset = tbStart + nul + 1;
                            outBody = Buffer.from(body);
                            abcWork.copy(outBody, tagAbcOffset);
                        }
                        const swfHdr = Buffer.allocUnsafe(8);
                        swfHdr.write('FWS', 0, 'ascii');
                        swfHdr[3] = ver;
                        swfHdr.writeUInt32LE(outBody.length + 8, 4);
                        return {
                            buf: Buffer.concat([swfHdr, outBody]),
                            origLimit: resAv ? resAv.origLimit : 0,
                            newLimit: resAv ? resAv.newLimit : 0,
                            furnOrigLimit: resFurn ? resFurn.origLimit : 0,
                            furnNewLimit: resFurn ? resFurn.newLimit : 0,
                            iconOrigLimit: resIcon ? resIcon.origLimit : 0,
                            iconNewLimit: resIcon ? resIcon.newLimit : 0,
                            worldGc: resWorld && resWorld.worldGc ? 1 : 0,
                            maxLagClamp: resWorld && resWorld.maxLagClamp ? 1 : 0,
                            waterRipple: resWater ? 1 : 0,
                            mutedNotifs: resNf ? resNf.mutedNotifs : 0,
                            editableTransfer: resTr ? 1 : 0
                        };
                    }
                }
            }
        }
        return null;
    } catch (_) {
        return null;
    }
}

function turboFixAvatarCacheAsync(rawBuf, cb) {
    if (!TURBO_FIX_SWF_TIMERS && !TURBO_HIDE_INFO_NOTIFS && !TURBO_EDITABLE_TRANSFER && !TURBO_ABC_NO_WATER_RIPPLE) {
        cb(null);
        return;
    }
    turboInflateSwfBodyAsync(rawBuf, (body, ver) => {
        cb(body ? turboFixAvatarCacheFromBody(body, ver) : null);
    });
}

function turboOptimizeVipDroneSwfBody(body) {
    try {
        if (!body || body.length < 12) return null;
        const nbits = body[0] >> 3;
        const hdrEnd = ((5 + 4 * nbits + 7) >> 3) + 4;
        if (hdrEnd > body.length) return null;

        // Pass 1: parse SymbolClass (tag 76) to preserve exported assets and locate Drone*F/B clips.
        const symbols = new Map();
        const tags = [];
        let pos = hdrEnd;
        while (pos + 2 <= body.length) {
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
            const payload = body.slice(pos, pos + tl);
            tags.push([tc, payload]);
            pos += tl;
            if (tc === 76 && payload.length >= 2) {
                const cnt = payload.readUInt16LE(0);
                let sp = 2;
                for (let i = 0; i < cnt && sp + 2 < payload.length; i++) {
                    const cid = payload.readUInt16LE(sp);
                    sp += 2;
                    const nul = payload.indexOf(0, sp);
                    if (nul < 0) break;
                    symbols.set(cid, payload.toString('utf8', sp, nul));
                    sp = nul + 1;
                }
            }
            if (tc === 0) break;
        }

        // Sanity check: confirm this really is VipDrone.swf before mutating.
        let hasDroneSym = false;
        const droneFbCids = new Set();
        symbols.forEach((name, cid) => {
            if (name.startsWith('VipDrone') || name.startsWith('DroneBase')) hasDroneSym = true;
            if (/^Drone(Base|Allie|SteamBoy)\d+[FB]$/.test(name)) droneFbCids.add(cid);
        });
        if (!hasDroneSym || droneFbCids.size === 0) return null;

        const outParts = [body.slice(0, hdrEnd)];
        const showFrameTag = Buffer.from([0x40, 0x00]); // tag 1, len 0
        const endTag = Buffer.from([0x00, 0x00]);       // tag 0, len 0

        for (let i = 0; i < tags.length; i++) {
            const tc = tags[i][0];
            const tb = tags[i][1];
            if (tc !== 39 || tb.length < 4) {
                const enc = turboEncodeSwfTag(tc, tb);
                outParts.push(enc[0], enc[1]);
                continue;
            }
            const cid = tb.readUInt16LE(0);
            const fc = tb.readUInt16LE(2);
            const sym = symbols.get(cid) || '';
            const freeze = fc > 1 && (!sym || sym.startsWith('VipDrone_fla'));
            const addCache = droneFbCids.has(cid);

            const subParts = [];
            let sp = 4;
            while (sp + 2 <= tb.length) {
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

                if (freeze && stc === 1) {
                    subParts.push(showFrameTag, endTag);
                    break;
                }
                if (stc === 70 && stb.length >= 5) {
                    const f1 = stb[0];
                    const f2 = stb[1];
                    // Strip PlaceObject3 BlendMode-only (blendMode=layer) -> PlaceObject2.
                    if (f2 === 0x02 && !(f1 & 0x80)) {
                        const p2 = Buffer.allocUnsafe(stb.length - 2);
                        p2[0] = f1;
                        stb.copy(p2, 1, 2, stb.length - 1);
                        const enc = turboEncodeSwfTag(26, p2);
                        subParts.push(enc[0], enc[1]);
                        continue;
                    }
                } else if (stc === 26 && addCache && stb.length >= 3) {
                    const f1 = stb[0];
                    // Add cacheAsBitmap=1 via PlaceObject3 on Drone*F/B state placements.
                    if ((f1 & 0x02) && !(f1 & 0x80)) {
                        const p3 = Buffer.allocUnsafe(stb.length + 2);
                        p3[0] = f1;
                        p3[1] = 0x04;
                        stb.copy(p3, 2, 1);
                        p3[p3.length - 1] = 0x01;
                        const enc = turboEncodeSwfTag(70, p3);
                        subParts.push(enc[0], enc[1]);
                        continue;
                    }
                }
                const enc = turboEncodeSwfTag(stc, stb);
                subParts.push(enc[0], enc[1]);
                if (stc === 0) break;
            }
            const spriteHdr = Buffer.allocUnsafe(4);
            spriteHdr.writeUInt16LE(cid, 0);
            spriteHdr.writeUInt16LE(freeze ? 1 : fc, 2);
            const spritePayload = Buffer.concat([spriteHdr].concat(subParts));
            const enc = turboEncodeSwfTag(39, spritePayload);
            outParts.push(enc[0], enc[1]);
        }

        const newBody = Buffer.concat(outParts);
        return newBody;
    } catch (_) {
        return null;
    }
}

function turboOptimizeVipDroneSwfAsync(rawBuf, cb) {
    turboInflateSwfBodyAsync(rawBuf, (body, ver) => {
        if (!body) {
            cb(null);
            return;
        }
        const newBody = turboOptimizeVipDroneSwfBody(body);
        if (!newBody) {
            cb(null);
            return;
        }
        turboZlib.deflate(newBody, { level: 6 }, (err, comp) => {
            if (err || !comp) {
                cb(null);
                return;
            }
            const swfHdr = Buffer.allocUnsafe(8);
            swfHdr.write('CWS', 0, 'ascii');
            swfHdr[3] = ver;
            swfHdr.writeUInt32LE(newBody.length + 8, 4);
            cb(Buffer.concat([swfHdr, comp]));
        });
    });
}

