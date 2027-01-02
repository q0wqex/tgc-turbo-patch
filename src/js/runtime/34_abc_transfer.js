function turboPatchAbcEditableTransfer(abc, preParsed) {
    if (!abc || abc.length < 32) return null;
    if (abc.indexOf('TransferResourceNumericStepperBg@ui') < 0) return null;
    try {
        const parsed = (preParsed && preParsed.instances && (preParsed.instances.length === 0 || preParsed.instances[0].traits))
            ? preParsed
            : turboParseAbc(abc, { parseInstanceTraits: true });
        if (!parsed) return null;
        const {
            strs, mns, instances,
            methodsCountPos, methodsCountEnd, methodsCount, methodsEnd,
            bodiesCountPos, bodiesCountEnd, bodiesCount, bodies
        } = parsed;

        let strBg = -1;
        let strDigits = -1;
        let strEmpty = 0;
        for (let i = 1; i < strs.length; i++) {
            const s = strs[i];
            if (s === 'TransferResourceNumericStepperBg@ui') strBg = i;
            else if (s === '0-9') strDigits = i;
            else if (s === '') strEmpty = i;
        }
        if (strBg < 0 || strDigits < 0) return null;

        const findQName = (ns, nm) => turboAbcFindQName(parsed, ns, nm);
        const mnTextField = findQName('flash.text', 'TextField');
        const mnTextFieldType = findQName('flash.text', 'TextFieldType');
        const mnINPUT = findQName('', 'INPUT');
        const mnTextFieldAutoSize = findQName('flash.text', 'TextFieldAutoSize');
        const mnNONE = findQName('', 'NONE');
        const mnEvent = findQName('flash.events', 'Event');
        const mnCHANGE = findQName('', 'CHANGE');
        const mnFocusEvent = findQName('flash.events', 'FocusEvent');
        const mnFOCUS_OUT = findQName('', 'FOCUS_OUT');
        const mnType = findQName('', 'type');
        const mnRestrict = findQName('', 'restrict');
        const mnMaxChars = findQName('', 'maxChars');
        const mnSelectable = findQName('', 'selectable');
        const mnMouseEnabled = findQName('', 'mouseEnabled');
        const mnMultiline = findQName('', 'multiline');
        const mnWordWrap = findQName('', 'wordWrap');
        const mnAutoSize = findQName('', 'autoSize');
        const mnWidth = findQName('', 'width');
        const mnHeight = findQName('', 'height');
        const mnAddEventListener = findQName('', 'addEventListener');
        const mnCurrentTarget = findQName('', 'currentTarget');
        const mnParent = findQName('', 'parent');
        const mnText = findQName('', 'text');
        const mnParseInt = findQName('', 'parseInt');
        const mnIsNaN = findQName('', 'isNaN');
        const mnMaxValue = findQName('', 'maxValue');
        const mnValue = findQName('', 'value');
        const mnVoid = findQName('', 'void');
        const mnObject = findQName('', 'Object');
        if (
            mnTextField < 0 || mnTextFieldType < 0 || mnINPUT < 0 ||
            mnTextFieldAutoSize < 0 || mnNONE < 0 || mnEvent < 0 || mnCHANGE < 0 ||
            mnFocusEvent < 0 || mnFOCUS_OUT < 0 || mnType < 0 || mnRestrict < 0 ||
            mnMaxChars < 0 || mnSelectable < 0 || mnMouseEnabled < 0 ||
            mnMultiline < 0 || mnWordWrap < 0 || mnAutoSize < 0 ||
            mnWidth < 0 || mnHeight < 0 || mnAddEventListener < 0 ||
            mnCurrentTarget < 0 || mnParent < 0 || mnText < 0 ||
            mnParseInt < 0 || mnIsNaN < 0 || mnMaxValue < 0 || mnValue < 0 ||
            mnVoid < 0 || mnObject < 0
        ) return null;

        const bodyMap = new Map();
        for (let i = 0; i < bodies.length; i++) bodyMap.set(bodies[i].mi, bodies[i]);

        // Locate the class whose drawNumericStepperBg uses 'TransferResourceNumericStepperBg@ui'
        let targetInst = null;
        for (let i = 0; i < instances.length; i++) {
            const inst = instances[i];
            let hasDrawBg = false;
            let createLabelM = -1;
            for (let j = 0; j < inst.traits.length; j++) {
                const tr = inst.traits[j];
                if (tr.kind !== 1) continue;
                const tnm = mns[tr.nameIdx] ? mns[tr.nameIdx].name : '';
                if (tnm === 'createStepperLabel') {
                    createLabelM = tr.val;
                } else if (tnm === 'drawNumericStepperBg') {
                    const b = bodyMap.get(tr.val);
                    if (!b) continue;
                    const needle = Buffer.concat([Buffer.from([0x2c]), turboWriteU30(strBg)]);
                    if (abc.slice(b.codeStart, b.codeEnd).indexOf(needle) >= 0) {
                        hasDrawBg = true;
                    }
                }
            }
            if (hasDrawBg && createLabelM >= 0) {
                targetInst = { inst: inst, createLabelM: createLabelM };
                break;
            }
        }
        if (!targetInst) return null;

        // Find base class (superIdx) and read _value private multiname from `get value`
        const baseInst = instances.find((x) => x.nameIdx === targetInst.inst.superIdx);
        if (!baseInst) return null;
        let getValueM = -1;
        for (let j = 0; j < baseInst.traits.length; j++) {
            const tr = baseInst.traits[j];
            if (tr.kind === 2 && mns[tr.nameIdx] && mns[tr.nameIdx].name === 'value') {
                getValueM = tr.val;
                break;
            }
        }
        if (getValueM < 0) return null;
        const getValBody = bodyMap.get(getValueM);
        if (!getValBody) return null;
        let mnValueObj = -1;
        {
            const code = abc.slice(getValBody.codeStart, getValBody.codeEnd);
            if (code.length >= 6 && code[0] === 0xd0 && code[1] === 0x30 && code[2] === 0xd0 && code[3] === 0x66) {
                const rr = turboReadU30(code, 4);
                if (rr) mnValueObj = rr[0];
            }
        }
        if (mnValueObj < 0) return null;

        const labelBody = bodyMap.get(targetInst.createLabelM);
        if (!labelBody || labelBody.ec !== 0) return null;
        const origCode = abc.slice(labelBody.codeStart, labelBody.codeEnd);
        if (origCode.length < 2 || origCode[origCode.length - 1] !== 0x48 || origCode[origCode.length - 2] !== 0xd1) {
            return null;
        }

        const onChangeM = methodsCount;
        const onFocusOutM = methodsCount + 1;
        const baseClassMn = targetInst.inst.superIdx;
        const childInitScope = labelBody.initScope + 1;
        const childMaxScope = childInitScope + 1;

        const buildHandlerCode = (isFocusOut) => {
            const e = turboCreateAbcEmitter();
            e.b(0xd0, 0x30);
            e.b(0xd1);
            e.opMn(0x66, mnCurrentTarget);
            e.opMn(0x86, mnTextField);
            e.opMn(0x80, mnTextField);
            e.b(0xd6);
            e.b(0xd2, 0x20, 0x14); e.s24(1);
            e.b(0x47);
            e.b(0xd2);
            e.opMn(0x66, mnParent);
            e.opMn(0x86, baseClassMn);
            e.opMn(0x80, baseClassMn);
            e.b(0xd7);
            e.b(0xd3, 0x20, 0x14); e.s24(1);
            e.b(0x47);
            e.b(0xd2);
            e.opMn(0x66, mnText);
            e.b(0x85);
            e.b(0x63, 4);

            let patchEmptyJmp = -1;
            const curLen = () => e.parts.reduce((a, x) => a + x.length, 0);
            if (!isFocusOut) {
                e.b(0x62, 4, 0x2c); e.u(strEmpty);
                e.b(0x14);
                patchEmptyJmp = curLen();
                e.s24(0);
                const emptyBodyStart = curLen();
                e.b(0xd3);
                e.opMn(0x66, mnValueObj);
                e.b(0x24, 0);
                e.opMn(0x61, mnValue);
                e.b(0x47);
                const emptyBodyEnd = curLen();
                const delta = emptyBodyEnd - emptyBodyStart;
                const pBuf = Buffer.allocUnsafe(3);
                pBuf[0] = delta & 0xff;
                pBuf[1] = (delta >> 8) & 0xff;
                pBuf[2] = (delta >> 16) & 0xff;
                let off = 0;
                for (let k = 0; k < e.parts.length; k++) {
                    if (off === patchEmptyJmp) {
                        e.parts[k] = pBuf;
                        break;
                    }
                    off += e.parts[k].length;
                }
            }

            e.opMn(0x5d, mnParseInt);
            e.b(0x62, 4, 0x24, 10);
            e.opMnU(0x46, mnParseInt, 2);
            e.b(0x75);
            e.b(0x63, 5);

            const e2 = turboCreateAbcEmitter();
            e2.b(0x24, 0, 0x75, 0x63, 5);
            const zeroBlock = e2.build();

            const e3 = turboCreateAbcEmitter();
            e3.b(0x62, 5, 0x73, 0x63, 6);
            e3.b(0xd3); e3.opMn(0x66, mnMaxValue); e3.b(0x73, 0x63, 7);
            const cmpTail = turboCreateAbcEmitter();
            if (isFocusOut) {
                cmpTail.b(0x62, 6, 0x62, 7, 0x16); cmpTail.s24(4);
                cmpTail.b(0x62, 7, 0x63, 6);
                cmpTail.b(0xd3, 0x62, 6); cmpTail.opMn(0x61, mnValue);
                cmpTail.b(0x47);
            } else {
                const setInner = turboCreateAbcEmitter();
                setInner.b(0xd3); setInner.opMn(0x66, mnValueObj); setInner.b(0x62, 6); setInner.opMn(0x61, mnValue); setInner.b(0x47);
                const setMax = turboCreateAbcEmitter();
                setMax.b(0xd3, 0x62, 7); setMax.opMn(0x61, mnValue); setMax.b(0x47);
                const setMaxBuf = setMax.build();
                cmpTail.b(0x62, 6, 0x62, 7, 0x16); cmpTail.s24(setMaxBuf.length);
                cmpTail.parts.push(setMaxBuf);
                cmpTail.parts.push(setInner.build());
            }
            const afterZero = Buffer.concat([e3.build(), cmpTail.build()]);

            const eJumpOverZero = turboCreateAbcEmitter();
            eJumpOverZero.b(0x10); eJumpOverZero.s24(zeroBlock.length);
            const jumpOverZeroBuf = eJumpOverZero.build();

            const eLtZero = turboCreateAbcEmitter();
            eLtZero.b(0x62, 5, 0x24, 0, 0x15); eLtZero.s24(jumpOverZeroBuf.length);
            const ltZeroBuf = eLtZero.build();

            e.opMn(0x5d, mnIsNaN);
            e.b(0x62, 5);
            e.opMnU(0x46, mnIsNaN, 1);
            e.b(0x11); e.s24(ltZeroBuf.length + jumpOverZeroBuf.length);
            e.parts.push(ltZeroBuf);
            e.parts.push(jumpOverZeroBuf);
            e.parts.push(zeroBlock);
            e.parts.push(afterZero);
            return e.build();
        };

        const onChangeCode = buildHandlerCode(false);
        const onFocusOutCode = buildHandlerCode(true);

        const patchLabel = turboCreateAbcEmitter();
        patchLabel.b(0xd1); patchLabel.opMn(0x60, mnTextFieldType); patchLabel.opMn(0x66, mnINPUT); patchLabel.opMn(0x61, mnType);
        patchLabel.b(0xd1, 0x2c); patchLabel.u(strDigits); patchLabel.opMn(0x61, mnRestrict);
        patchLabel.b(0xd1, 0x24, 9); patchLabel.opMn(0x61, mnMaxChars);
        patchLabel.b(0xd1, 0x26); patchLabel.opMn(0x61, mnSelectable);
        patchLabel.b(0xd1, 0x26); patchLabel.opMn(0x61, mnMouseEnabled);
        patchLabel.b(0xd1, 0x27); patchLabel.opMn(0x61, mnMultiline);
        patchLabel.b(0xd1, 0x27); patchLabel.opMn(0x61, mnWordWrap);
        patchLabel.b(0xd1); patchLabel.opMn(0x60, mnTextFieldAutoSize); patchLabel.opMn(0x66, mnNONE); patchLabel.opMn(0x61, mnAutoSize);
        patchLabel.b(0xd1, 0x24, 82); patchLabel.opMn(0x61, mnWidth);
        patchLabel.b(0xd1, 0x24, 28); patchLabel.opMn(0x61, mnHeight);
        patchLabel.b(0xd1); patchLabel.opMn(0x60, mnEvent); patchLabel.opMn(0x66, mnCHANGE);
        patchLabel.b(0x40); patchLabel.u(onChangeM);
        patchLabel.opMnU(0x4f, mnAddEventListener, 2);
        patchLabel.b(0xd1); patchLabel.opMn(0x60, mnFocusEvent); patchLabel.opMn(0x66, mnFOCUS_OUT);
        patchLabel.b(0x40); patchLabel.u(onFocusOutM);
        patchLabel.opMnU(0x4f, mnAddEventListener, 2);
        const newLabelCode = Buffer.concat([origCode.slice(0, origCode.length - 1), patchLabel.build(), Buffer.from([0x48])]);

        const buildMethodInfo = () => Buffer.concat([
            turboWriteU30(1),
            turboWriteU30(mnVoid),
            turboWriteU30(mnObject),
            turboWriteU30(0),
            Buffer.from([0])
        ]);

        const buildMethodBody = (midx, maxStack, localCount, initScope, maxScope, code) => Buffer.concat([
            turboWriteU30(midx),
            turboWriteU30(maxStack),
            turboWriteU30(localCount),
            turboWriteU30(initScope),
            turboWriteU30(maxScope),
            turboWriteU30(code.length),
            code,
            turboWriteU30(0),
            turboWriteU30(0)
        ]);

        const newLabelBody = buildMethodBody(
            targetInst.createLabelM,
            Math.max(labelBody.maxStack, 4),
            Math.max(labelBody.localCount, 2),
            labelBody.initScope,
            Math.max(labelBody.maxScope, childInitScope),
            newLabelCode
        );
        const onChangeBody = buildMethodBody(onChangeM, 4, 8, childInitScope, childMaxScope, onChangeCode);
        const onFocusOutBody = buildMethodBody(onFocusOutM, 4, 8, childInitScope, childMaxScope, onFocusOutCode);

        const outAbc = Buffer.concat([
            abc.slice(0, methodsCountPos),
            turboWriteU30(methodsCount + 2),
            abc.slice(methodsCountEnd, methodsEnd),
            buildMethodInfo(),
            buildMethodInfo(),
            abc.slice(methodsEnd, bodiesCountPos),
            turboWriteU30(bodiesCount + 2),
            abc.slice(bodiesCountEnd, labelBody.bodyStart),
            newLabelBody,
            abc.slice(labelBody.bodyEnd),
            onChangeBody,
            onFocusOutBody
        ]);

        return { abc: outAbc };
    } catch (_) {
        return null;
    }
}
