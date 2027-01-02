const TURBO_NOTIF_CATEGORY_KEYS = {
    login: ['buddyOnlineTitle', 'buddyOnlineMessage'],
    gifts: ['makeGiftNotificationMessage', 'makeOfflineGiftNotificationMessage', 'takeGiftMessage'],
    shop: ['buyCompleteMessage', 'specialOfferBuyMessage'],
    pets: ['newPetCongratulations', 'removePetNotificationMessage'],
    rent: ['iceRinkRentNotificationTitle', 'iceRinkHockeyRentNotificationTitle', 'snowboardRaceRentNotificationTitle'],
    craft: ['craftFriendRequestCreated'],
    fireworks: ['fireworkManyRequestTitle'],
    moderation: [
        'abuseSendComplete',
        'eventComplainComplete',
        'complaintSendSuccess',
        'complaintSendFail',
        'createTicketComplete',
        'addTicketReplyComplete',
        'cancelTicketComplete',
        'mailLeaveMessageSuccess',
        'moderatorBanComplete',
        'moderatorBanRequestComplete',
        'moderatorMessageComplete',
        'Chat banned succesfully',
        'Chat unbanned succesfully'
    ],
    misc: [
        'weddingCancelledMessage',
        'senderBirthdayNotifyMessage',
        'senderWeddingBeachNotifyMessage',
        'chatDecorSaveModelMessage',
        'transferGameItemsDescription',
        'transferGameResourcesDescription',
        'mobileAdPublic',
        'mobileSaveAppearanceMessage',
        'fd16GiveTrophyMessage',
        'fd24GiveTrophyMessage',
        'fd25GiveTrophyMessage'
    ]
};

// Fingerprint constructed notification panel classes by stable UI/lang strings
// so categorization survives SWF obfuscation changes across game updates.
const TURBO_NOTIF_CLASS_STR_MAP = {
    'JackpotNotificationBg@ui': 'fortune_jackpot',
    'jackpotNotificationButtonText': 'fortune_jackpot',
    'cityEventNotification': 'events_created',
    'clanCreateEventNotification': 'events_created',
    'buyVipNotification': 'vip',
    'presentedVipNotification': 'vip',
    'vipNewLevelNotificationMessage': 'vip',
    'vipNotificationTitle': 'vip',
    'NewVipDroneNotification': 'vip',
    'ClanNotificationsCloseIcon': 'clan',
    'newRelationsNotification': 'social_status',
    'achievementNotification': 'social_status',
    'ReputationNotificationSign@ui': 'social_status',
    'joinTopUserRatingAvatarTitle': 'social_status',
    'joinClanChallengeTopAvatarMessage': 'social_status',
    'respectBattleNotificationTitle': 'social_status',
    'viewMailMessage': 'mail_gifts',
    'senderBirthdayMessage': 'mail_gifts',
    'senderBottleMessage': 'mail_gifts',
    'makeGiftRequestNotificationPanelTitle': 'mail_gifts',
    'takeGiftWithSenderMessage': 'mail_gifts',
    'resourcesPresentedFromMessage': 'mail_gifts',
    'transferItemFromMessage': 'mail_gifts',
    'transferCompleteNotificationTitle': 'mail_gifts',
    'inventoryItemReceived': 'mail_gifts',
    'NewWorkSession': 'activities',
    'iceRinkLabel': 'activities',
    'skiResortLocationTitle': 'activities',
    'MeerkatHeadAsset@canyon': 'activities',
    'cafeTipsNotificationTitle': 'activities',
    'printer3dNotificationTitle': 'activities',
    'mfTreeAddedNotificationTitle': 'activities',
    'warningCakeTitle': 'fun_pranks',
    'holyNotifyTitle': 'fun_pranks',
    'paintBombTitle': 'fun_pranks',
    'paintBombResultTitle': 'fun_pranks',
    'enchantPlayerNotificationTitle': 'fun_pranks',
    'useJokeHintMessage': 'fun_pranks',
    'receiveIceCreamNotificationTitle': 'fun_pranks',
    'lostTrophyNotificationTitle': 'fun_pranks',
    'petNeedsHelpNotify': 'pets',
    'cityPetTravelNotification': 'pets',
    'greetNotificationTitle': 'events_info',
    'fa25NewSecretTitle': 'events_info',
    'mobileSelfieDoneTitle': 'misc'
};

const TURBO_EVENTS_INFO_SUFFIXES = [
    'ShopItemNotification',
    'BoughtNotification',
    'BuyCandyNotification',
    'BuySeedNotification',
    'BuyItemNotification',
    'BuyBoosterNotification',
    'BuyFurnitureNotification',
    'ReceivedNotification',
    'GreetNotification',
    'DailyBonusReceivedNotification',
    'SecretFoundedNotification',
    'BreakingNotification',
    'GiveAwardNotification',
    'BarbecueNotification',
    'TreatCocktailNotification',
    'TreatNotification',
    'TreatPancakeNotification',
    'TreatBarbecueNotification',
    'DropPancakeNotification',
    'CoalCollectedNotification',
    'ParkGiftNotification',
    'BonusPiastresNotification',
    'CurseTargetNotification',
    'KillEliteMonsterNotification',
    'RecueFromCocktailNotification',
    'RescueNotification',
    'TrickAddedNotification',
    'FirReceivingNotification',
    'TinselNotification',
    'CelebrateNotification',
    'ScrollNotification',
    'ShootingNotification',
    'ReceiveBouquetNotification',
    'EpaulettesResultNotification',
    'FuelNotificationPanel',
    'TrickNotificationPanel',
    'GetCheatNotificationPanel',
    'ConjureNotificationPanel',
    'FD16NotificationPanel',
    'FD24NotificationPanel',
    'FD25NotificationPanel'
];

function turboMatchesEventInfoClass(name) {
    for (let i = 0; i < TURBO_EVENTS_INFO_SUFFIXES.length; i++) {
        if (name.endsWith(TURBO_EVENTS_INFO_SUFFIXES[i])) return true;
    }
    return false;
}

function turboBuildMuteNotifKeySet() {
    const keys = new Set();
    for (const cat of Object.keys(TURBO_NOTIF_CATEGORY_KEYS)) {
        if (TURBO_MUTE_NOTIFS.has(cat)) {
            const list = TURBO_NOTIF_CATEGORY_KEYS[cat];
            for (let i = 0; i < list.length; i++) keys.add(list[i]);
        }
    }
    return keys;
}

function turboPatchAbcHideInfoNotifs(abc, preParsed) {
    if (!abc || abc.length < 32 || TURBO_MUTE_NOTIFS.size === 0) return null;
    if (abc.indexOf('buddyOnlineTitle') < 0 || abc.indexOf('buddyOnlineMessage') < 0) return null;
    const muteKeySet = turboBuildMuteNotifKeySet();
    const muteRequestSent = TURBO_MUTE_NOTIFS.has('request_sent');
    const muteFriendHelp = TURBO_MUTE_NOTIFS.has('friend_help');
    const muteInviteResult = TURBO_MUTE_NOTIFS.has('invite_result');
    const muteCraft = TURBO_MUTE_NOTIFS.has('craft');
    const muteFireworks = TURBO_MUTE_NOTIFS.has('fireworks');
    const muteEventsInfo = TURBO_MUTE_NOTIFS.has('events_info');
    const muteSnowballs = TURBO_MUTE_NOTIFS.has('snowballs');
    const muteRateLimit = TURBO_MUTE_NOTIFS.has('rate_limit');
    const wantClassFilter =
        muteCraft || muteFireworks || muteEventsInfo || muteSnowballs ||
        TURBO_MUTE_NOTIFS.has('fortune_jackpot') ||
        TURBO_MUTE_NOTIFS.has('events_created') ||
        TURBO_MUTE_NOTIFS.has('vip') ||
        TURBO_MUTE_NOTIFS.has('clan') ||
        TURBO_MUTE_NOTIFS.has('social_status') ||
        TURBO_MUTE_NOTIFS.has('mail_gifts') ||
        TURBO_MUTE_NOTIFS.has('activities') ||
        TURBO_MUTE_NOTIFS.has('fun_pranks') ||
        TURBO_MUTE_NOTIFS.has('pets') ||
        TURBO_MUTE_NOTIFS.has('misc');
    const wantQueueFilter = muteFriendHelp || muteInviteResult || wantClassFilter;
    if (muteKeySet.size === 0 && !muteRequestSent && !muteRateLimit && !wantQueueFilter) return null;
    try {
        const parsed = (preParsed && (!wantClassFilter || (preParsed.instances && (preParsed.instances.length === 0 || preParsed.instances[0].traits))))
            ? preParsed
            : turboParseAbc(abc, { parseInstanceTraits: wantClassFilter });
        if (!parsed) return null;
        const { strs, mns, instances, bodies } = parsed;

        const targetStrIds = new Set();
        const fpStrIdToCat = new Map();
        let strBuddyTitle = -1;
        let strBuddyMsg = -1;
        let strFriendHelp = -1;
        let strUserConfirm = -1;
        let strIconType = -1;
        let strCraftDone = -1;
        let strCraftCollect = -1;
        let strTooFreq = -1;
        for (let i = 1; i < strs.length; i++) {
            const s = strs[i];
            if (s === 'buddyOnlineTitle') strBuddyTitle = i;
            if (s === 'buddyOnlineMessage') strBuddyMsg = i;
            if (s === 'friendHelpRequestSendedMessage') strFriendHelp = i;
            if (s === 'userConfirm') strUserConfirm = i;
            if (s === 'iconType') strIconType = i;
            if (s === 'craftNotificationDone') strCraftDone = i;
            if (s === 'craftNotificationCollect') strCraftCollect = i;
            if (s === 'tooFrequentlyRequests') strTooFreq = i;
            if (muteKeySet.has(s)) targetStrIds.add(i);
            const fpCat = TURBO_NOTIF_CLASS_STR_MAP[s];
            if (fpCat && TURBO_MUTE_NOTIFS.has(fpCat)) fpStrIdToCat.set(i, fpCat);
        }
        if (strBuddyTitle < 0 || strBuddyMsg < 0) return null;

        const userConfirmMns = new Set();
        const iconTypeMns = new Set();
        const fireworkMns = new Set();
        const eventInfoMns = new Set();
        const snowballMns = new Set();
        for (let i = 1; i < mns.length; i++) {
            const m = mns[i];
            if (m.nameIdx > 0) {
                if (strUserConfirm >= 0 && m.nameIdx === strUserConfirm) userConfirmMns.add(i);
                if (strIconType >= 0 && m.nameIdx === strIconType) iconTypeMns.add(i);
                const nm = m.name;
                if (nm === 'FireworkExplodeNotification') fireworkMns.add(i);
                else if (nm.endsWith('SnowballNotification')) snowballMns.add(i);
                else if (nm && turboMatchesEventInfoClass(nm)) eventInfoMns.add(i);
            }
        }

        const methodToClassName = new Map();
        if (wantClassFilter) {
            for (let i = 0; i < instances.length; i++) {
                const inst = instances[i];
                const clsName = (mns[inst.nameIdx] && mns[inst.nameIdx].name) || '';
                if (!clsName) continue;
                methodToClassName.set(inst.iinit, clsName);
                for (let j = 0; j < inst.traits.length; j++) {
                    const tr = inst.traits[j];
                    if (tr.kind === 1 || tr.kind === 2 || tr.kind === 3) {
                        methodToClassName.set(tr.val, clsName);
                    }
                }
            }
        }

        const candidates = [];
        const confirmCandidates = [];
        const friendHelpCandidates = [];
        const resultPanelCandidates = [];
        const queuePanelCandidates = [];
        const rateLimitCandidates = [];
        const craftPanelClassNames = new Set();
        const matchedClassNames = new Set();
        let notifyMn = -1;
        let addNotifMn = -1;

        for (let i = 0; i < bodies.length; i++) {
            const b = bodies[i];
            const code = abc.slice(b.codeStart, b.codeEnd);
            if (code.length < 3) continue;
            const hasCallVoid = code.indexOf(0x4f) >= 0;
            const hasPushStr = code.indexOf(0x2c) >= 0;
            const hasGetProp = code.indexOf(0x66) >= 0;
            const hasConstruct = code.indexOf(0x4a) >= 0;
            if (!hasCallVoid && !hasPushStr) continue;
            if (!hasPushStr && !hasGetProp && !hasConstruct) continue;
            const ops = turboWalkAbcOps(code);
            if (!ops) continue;

            if (notifyMn < 0 && hasPushStr && hasCallVoid && code.length <= 200) {
                let hasT = false;
                let hasM = false;
                for (let j = 0; j < ops.length; j++) {
                    if (ops[j].op === 0x2c) {
                        if (ops[j].arg1 === strBuddyTitle) hasT = true;
                        else if (ops[j].arg1 === strBuddyMsg) hasM = true;
                    }
                }
                if (hasT && hasM) {
                    for (let j = 0; j < ops.length; j++) {
                        if (ops[j].op === 0x4f && ops[j].arg2 === 2) {
                            notifyMn = ops[j].arg1;
                            break;
                        }
                    }
                }
            }

            let hasTargetStr = false;
            let hasFriendHelp = false;
            let hasUserConfirm = false;
            let hasIconType = false;
            let hasCraftDone = false;
            let hasCraftCollect = false;
            let hasTooFreq = false;
            let hasAnyEnqueue = false;
            for (let j = 0; j < ops.length; j++) {
                const o = ops[j];
                if (o.op === 0x2c) {
                    if (targetStrIds.has(o.arg1)) hasTargetStr = true;
                    if (strFriendHelp >= 0 && o.arg1 === strFriendHelp) hasFriendHelp = true;
                    if (strCraftDone >= 0 && o.arg1 === strCraftDone) hasCraftDone = true;
                    if (strCraftCollect >= 0 && o.arg1 === strCraftCollect) hasCraftCollect = true;
                    if (muteRateLimit && strTooFreq >= 0 && o.arg1 === strTooFreq) hasTooFreq = true;
                    if (wantClassFilter && fpStrIdToCat.has(o.arg1)) {
                        const cn = methodToClassName.get(b.mi);
                        if (cn) matchedClassNames.add(cn);
                    }
                } else if (o.op === 0x4f) {
                    if (o.arg2 === 3 && userConfirmMns.has(o.arg1)) hasUserConfirm = true;
                    if (o.arg2 === 1) hasAnyEnqueue = true;
                } else if (o.op === 0x66 && iconTypeMns.has(o.arg1)) {
                    hasIconType = true;
                }
            }
            if (hasTooFreq) rateLimitCandidates.push({ codeStart: b.codeStart, ops: ops });
            if (muteCraft && hasCraftDone && hasCraftCollect) {
                const cn = methodToClassName.get(b.mi);
                if (cn) craftPanelClassNames.add(cn);
            }
            if (hasTargetStr) candidates.push({ codeStart: b.codeStart, ops: ops });
            if (hasUserConfirm) confirmCandidates.push({ codeStart: b.codeStart, ops: ops });
            if (hasFriendHelp) {
                friendHelpCandidates.push({ codeStart: b.codeStart, ops: ops });
                if (addNotifMn < 0) {
                    for (let j = 0; j < ops.length; j++) {
                        if (ops[j].op === 0x2c && ops[j].arg1 === strFriendHelp) {
                            for (let k = j + 1; k < ops.length; k++) {
                                if (ops[k].op === 0x4f && ops[k].arg2 === 1) {
                                    addNotifMn = ops[k].arg1;
                                    break;
                                }
                            }
                            break;
                        }
                    }
                }
            }
            if (hasIconType && code.length <= 320) resultPanelCandidates.push({ codeStart: b.codeStart, ops: ops });
            if (wantClassFilter && hasAnyEnqueue && hasConstruct) queuePanelCandidates.push({ codeStart: b.codeStart, ops: ops });
        }
        if (notifyMn < 0) return null;

        const patches = [];
        const patchedOffs = new Set();
        const pushPopPatch = (codeStart, o, pops) => {
            const absOff = codeStart + o.pos;
            if (patchedOffs.has(absOff)) return;
            const len = o.end - o.pos;
            if (len < pops) return;
            const repl = new Array(len).fill(0x02);
            for (let k = 0; k < pops; k++) repl[k] = 0x29;
            patchedOffs.add(absOff);
            patches.push({ absOff: absOff, bytes: repl });
        };

        // 1) Info-only string-keyed calls to notifyMn(title, message)
        for (let i = 0; i < candidates.length; i++) {
            const c = candidates[i];
            const ops = c.ops;
            for (let j = 0; j < ops.length; j++) {
                const o = ops[j];
                if (o.op === 0x4f && o.arg1 === notifyMn && o.arg2 === 2) {
                    let matched = false;
                    const stopAt = Math.max(-1, j - 30);
                    for (let k = j - 1; k > stopAt; k--) {
                        const prev = ops[k];
                        if (prev.op === 0x4f || prev.op === 0x47 || prev.op === 0x48) break;
                        if (prev.op === 0x2c && targetStrIds.has(prev.arg1)) {
                            matched = true;
                            break;
                        }
                    }
                    if (matched) pushPopPatch(c.codeStart, o, 3);
                }
            }
        }

        // 2) "Request sent" popup inside confirm()
        if (muteRequestSent) {
            for (let i = 0; i < confirmCandidates.length; i++) {
                const c = confirmCandidates[i];
                const ops = c.ops;
                for (let j = 0; j < ops.length; j++) {
                    const o = ops[j];
                    if (o.op === 0x4f && o.arg1 === notifyMn && o.arg2 === 2) {
                        pushPopPatch(c.codeStart, o, 3);
                    }
                }
            }
        }

        // 3) friendHelpRequestSendedMessage direct enqueue calls
        if (addNotifMn >= 0) {
            if (muteFriendHelp) {
                for (let i = 0; i < friendHelpCandidates.length; i++) {
                    const c = friendHelpCandidates[i];
                    const ops = c.ops;
                    for (let j = 0; j < ops.length; j++) {
                        if (ops[j].op === 0x2c && ops[j].arg1 === strFriendHelp) {
                            for (let k = j + 1; k < ops.length; k++) {
                                if (ops[k].op === 0x4f && ops[k].arg1 === addNotifMn && ops[k].arg2 === 1) {
                                    pushPopPatch(c.codeStart, ops[k], 2);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            // 4) Custom result panel callback
            if (muteInviteResult) {
                for (let i = 0; i < resultPanelCandidates.length; i++) {
                    const c = resultPanelCandidates[i];
                    const ops = c.ops;
                    for (let j = 1; j < ops.length - 1; j++) {
                        if (
                            ops[j - 1].op === 0x46 && ops[j - 1].arg2 === 3 &&
                            ops[j].op === 0x4f && ops[j].arg1 === addNotifMn && ops[j].arg2 === 1 &&
                            ops[j + 1].op === 0x47
                        ) {
                            pushPopPatch(c.codeStart, ops[j], 2);
                        }
                    }
                }
            }
            // 5) Constructed panel classes routed through addNotifMn
            if (wantClassFilter) {
                const matchedClassMns = new Set();
                if (craftPanelClassNames.size > 0 || matchedClassNames.size > 0) {
                    for (let i = 1; i < mns.length; i++) {
                        const m = mns[i];
                        if (m.nameIdx > 0) {
                            if ((muteCraft && craftPanelClassNames.has(m.name)) || matchedClassNames.has(m.name)) {
                                matchedClassMns.add(i);
                            }
                        }
                    }
                }
                for (let i = 0; i < queuePanelCandidates.length; i++) {
                    const c = queuePanelCandidates[i];
                    const ops = c.ops;
                    for (let j = 0; j < ops.length; j++) {
                        const o = ops[j];
                        if (o.op === 0x4f && o.arg1 === addNotifMn && o.arg2 === 1) {
                            const stopAt = Math.max(-1, j - 12);
                            for (let k = j - 1; k > stopAt; k--) {
                                if (ops[k].op === 0x4a) {
                                    const cm = ops[k].arg1;
                                    const match =
                                        matchedClassMns.has(cm) ||
                                        (muteFireworks && fireworkMns.has(cm)) ||
                                        (muteEventsInfo && eventInfoMns.has(cm)) ||
                                        (muteSnowballs && snowballMns.has(cm));
                                    if (match) pushPopPatch(c.codeStart, o, 2);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
        // 6) Global rate-limit popup: "tooFrequentlyRequests"
        if (muteRateLimit && strTooFreq >= 0) {
            for (let i = 0; i < rateLimitCandidates.length; i++) {
                const c = rateLimitCandidates[i];
                const ops = c.ops;
                for (let j = 0; j < ops.length; j++) {
                    if (ops[j].op === 0x2c && ops[j].arg1 === strTooFreq) {
                        const stopAt = Math.min(ops.length, j + 6);
                        for (let k = j + 1; k < stopAt; k++) {
                            if (ops[k].op === 0x4f && ops[k].arg2 === 2) {
                                pushPopPatch(c.codeStart, ops[k], 3);
                                break;
                            }
                            if (ops[k].op === 0x47 || ops[k].op === 0x48) break;
                        }
                    }
                }
            }
        }
        if (patches.length === 0) return null;
        return { patches: patches, mutedNotifs: patches.length };
    } catch (_) {
        return null;
    }
}
