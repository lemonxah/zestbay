function persistHidden(graph) {
    var arr = [];
    for (var k in graph.hiddenNodes) {
        if (graph.hiddenNodes[k])
            arr.push(k);
    }
    for (var sk in graph.snapSuspended) {
        if (graph.dockedMeters[sk] && !graph.hiddenNodes[sk])
            arr.push(sk);
    }
    graph.controller.save_hidden(JSON.stringify(arr));
    var pruned = false;
    for (var dk in graph.dockedMeters) {
        if (!graph.hiddenNodes[dk] && !graph.snapSuspended[dk]) {
            delete graph.dockedMeters[dk];
            delete graph.snapUnanchoredSince[dk];
            pruned = true;
        }
    }
    if (pruned) {
        graph.dockedMeters = graph.dockedMeters;
        graph.persistDocked();
    }
}

function nodeStyle(graph, node) {
    return node && node.layoutKey ? (graph.nodeStyles[node.layoutKey] || null) : null;
}

function setNodeStyle(graph, node, field, value) {
    if (!node || !node.layoutKey)
        return;
    var key = node.layoutKey;
    var entry = graph.nodeStyles[key] || {};
    if (value === undefined || value === null || value === false || value === "")
        delete entry[field];
    else
        entry[field] = value;
    if (Object.keys(entry).length > 0)
        graph.nodeStyles[key] = entry;
    else
        delete graph.nodeStyles[key];
    graph.nodeStyles = graph.nodeStyles;
    graph.controller.save_node_styles(JSON.stringify(graph.nodeStyles));
    var lay = graph.computeNodeLayout(node, graph.getSortedPorts(node.id));
    graph.nodeLayouts[node.id] = lay;
    graph.nodeHeights[node.id] = lay.height;
    graph.elements.canvas.requestPaint();
}

function customNodeColor(graph, node) {
    var st = graph.nodeStyle(node);
    return st && st.color && graph.nodeColorTokens.indexOf(st.color) >= 0 ? graph.theme[st.color] : null;
}

function nodeColor(graph, node) {
    return graph.customNodeColor(node) || graph.nodeCategory(node).color;
}

function isConnectedOnly(graph, node) {
    var st = graph.nodeStyle(node);
    return !!(st && st.connectedOnly);
}

function persistPinned(graph) {
    var arr = [];
    for (var k in graph.pinnedNodes) {
        if (graph.pinnedNodes[k])
            arr.push(k);
    }
    var json = JSON.stringify(arr);
    if (graph.deferSaveDepth > 0)
        graph.pendingPinnedJson = json;
    else
        graph.controller.save_pinned(json);
}

function isNodeBypassed(graph, node) {
    if (node.id in graph.localBypassState)
        return graph.localBypassState[node.id];
    return node.pluginBypassed === true;
}

function isNodeEnabled(graph, node) {
    if (node.id in graph.localEnabledState)
        return graph.localEnabledState[node.id];
    return node.pluginEnabled !== false;
}

function nodeTitle(graph, node) {
    return node.mediaName ? node.name + " \u2014 " + node.mediaName : node.name;
}

function findNodeData(graph, nodeId) {
    for (var i = 0; i < graph.nodes.length; i++) {
        if (graph.nodes[i].id === nodeId)
            return graph.nodes[i];
    }
    return null;
}

function getNodeColumn(graph, type) {
    if (!type)
        return "stream";
    if (type === "Source")
        return "source";
    if (type === "Sink" || type === "Duplex")
        return "sink";
    return "stream";
}

function nodeCategory(graph, node) {
    var type = node.type;
    if (node.mediaType === "Midi" || (node.layoutKey || "").indexOf("MidiBridge:") === 0)
        return {
            color: graph.theme.catMidi,
            glyph: "din"
        };
    if (type === "Plugin")
        return {
            color: graph.theme.catPlugin,
            glyph: "plug"
        };
    if (type === "Subgraph")
        return {
            color: graph.theme.catSubgraph,
            glyph: "subgraph"
        };
    if (type === "SubgraphInput" || type === "SubgraphOutput")
        return {
            color: graph.theme.catSubgraph,
            glyph: "arrow"
        };
    if (type === "StreamOutput" || type === "StreamInput")
        return {
            color: graph.theme.catApp,
            glyph: "wave"
        };
    if (node.mediaType === "Video")
        return {
            color: graph.theme.catHardware,
            glyph: "camera"
        };
    if (node.isVirtual)
        return {
            color: graph.theme.catVirtual,
            glyph: type === "Source" ? "mic" : "speaker"
        };
    if (type === "Source")
        return {
            color: graph.theme.catHardware,
            glyph: "mic"
        };
    if (type === "Sink" || type === "Duplex")
        return {
            color: graph.theme.catHardware,
            glyph: "headphones"
        };
    return {
        color: graph.theme.catHardware,
        glyph: "speaker"
    };
}

function signalColor(graph, mediaType) {
    if (mediaType === "Midi")
        return graph.theme.sigMidi;
    if (mediaType === "Video")
        return graph.theme.sigVideo;
    return graph.theme.sigAudio;
}

function visiblePortCount(graph, ports) {
    var last = -1;
    for (var i = 0; i < ports.length; i++) {
        if (graph.connectedPorts[ports[i].id])
            last = i;
    }
    return Math.min(ports.length, Math.max(last + 1, 3));
}

function hasVolume(graph, n) {
    return !!n && typeof n.volume === "number";
}

function volumeHasDb(graph, n) {
    return !!n && n.volumeScale !== "range";
}

function volumeInDb(graph, n) {
    return graph.volumeDb && volumeHasDb(graph, n);
}

function stepVolumeLevel(graph, n, kind, level, notches) {
    if (notches === 0)
        return level;
    if (kind === "hw" || !volumeInDb(graph, n)) {
        var pct = Math.max(1, graph.volumeStepPercent) / 100;
        var stepped = Math.round((level + notches * pct) / pct) * pct;
        return Math.max(0, Math.min(1, stepped));
    }
    var floor = -60;
    var step = Math.max(1, graph.volumeStepDb);
    var offset = volumeDbOffset(graph, n);
    if (level <= 0) {
        if (notches < 0)
            return 0;
        var first = Math.ceil((floor + offset) / step) * step;
        return Math.pow(10, Math.min(0, first + (notches - 1) * step - offset) / 60);
    }
    var db = 60 * Math.log(Math.min(1, level)) / Math.LN10 + offset;
    var grid = notches > 0 ? Math.floor(db / step + 1e-9) : Math.ceil(db / step - 1e-9);
    var target = (grid + notches) * step - offset;
    if (target < floor)
        return 0;
    return Math.pow(10, Math.min(0, target) / 60);
}

function volumeDbOffset(graph, n) {
    return n && typeof n.volumeDbOffset === "number" ? n.volumeDbOffset : 0;
}

function volumeDbText(graph, level, offset) {
    if (level <= 0.001)
        return "-\u221e dB";
    return (60 * Math.log(level) / Math.LN10 + (offset || 0)).toFixed(1) + " dB";
}

function hasHwVolume(graph, n) {
    return !!n && typeof n.hwVolume === "number";
}

function volumeKinds(graph, n) {
    var kinds = [];
    if (hasVolume(graph, n))
        kinds.push("pw");
    if (hasHwVolume(graph, n))
        kinds.push("hw");
    return kinds;
}

function nodeDevice(graph, n) {
    if (!n || n.deviceId === undefined)
        return null;
    for (var i = 0; i < graph.audioDevices.length; i++) {
        if (graph.audioDevices[i].id === n.deviceId)
            return graph.audioDevices[i];
    }
    return null;
}

function hasProfileRow(graph, n) {
    return !!n && n.type === "Sink" && nodeDevice(graph, n) !== null;
}

function currentProfileLabel(graph, n) {
    var dev = nodeDevice(graph, n);
    if (!dev)
        return "";
    for (var i = 0; i < dev.profiles.length; i++) {
        if (dev.profiles[i].index === dev.current)
            return dev.profiles[i].description;
    }
    return "Profile\u2026";
}

function hasMuteSwitch(graph, n, kind) {
    return kind !== "hw" || typeof n.hwMuted === "boolean";
}

function nodeVolume(graph, n, kind) {
    var local = graph.localVolume[kind + ":" + n.id];
    var dragging = graph.volumeDragNodeId === n.id && graph.volumeDragKind === kind;
    if (local && (dragging || Date.now() - local.t < 1000))
        return local.v;
    return kind === "hw" ? n.hwVolume : n.volume;
}

function nodeMuted(graph, n, kind) {
    var local = graph.localMute[kind + ":" + n.id];
    if (local && Date.now() - local.t < 1000)
        return local.m;
    return kind === "hw" ? !!n.hwMuted : !!n.muted;
}

function sendVolume(graph, nodeId, v, kind) {
    graph.volumeSentAt = Date.now();
    if (kind === "hw")
        graph.controller.set_node_hw_volume(nodeId, v);
    else
        graph.controller.set_node_volume(nodeId, v);
}

function setVolume(graph, nodeId, value, force, kind) {
    var v = Math.max(0, Math.min(1, value));
    graph.localVolume[kind + ":" + nodeId] = {
        v: v,
        t: Date.now()
    };
    if (force || Date.now() - graph.volumeSentAt > 30) {
        sendVolume(graph, nodeId, v, kind);
    } else {
        graph.volumePending = {
            id: nodeId,
            v: v,
            kind: kind
        };
        graph.elements.volumeTimer.restart();
    }
    graph.elements.canvas.requestPaint();
}

function flushVolume(graph) {
    var p = graph.volumePending;
    graph.volumePending = null;
    if (p)
        sendVolume(graph, p.id, p.v, p.kind);
}

function toggleMute(graph, n, kind) {
    if (!n || !hasMuteSwitch(graph, n, kind))
        return;
    var m = !graph.nodeMuted(n, kind);
    graph.localMute[kind + ":" + n.id] = {
        m: m,
        t: Date.now()
    };
    if (kind === "hw")
        graph.controller.set_node_hw_mute(n.id, m);
    else
        graph.controller.set_node_mute(n.id, m);
    graph.elements.canvas.requestPaint();
}

function volumeAt(graph, n, sx, kind) {
    var pos = graph.nodePositions[n.id];
    if (!pos)
        return graph.nodeVolume(n, kind);
    var vr = graph.volumeRects(n, pos.x, pos.y, graph.calculateNodeHeight(n), kind);
    var c = graph.toCanvas(sx, 0);
    return Math.max(0, Math.min(1, (c.x - vr.track.x) / vr.track.w));
}

function isMeterNode(graph, n) {
    return !!n && n.type === "Plugin" && (n.meterChannels || 0) > 0;
}

function computeNodeLayout(graph, node, sorted) {
    var ins = sorted.inputs;
    var outs = sorted.outputs;
    var hiddenIn = 0;
    var hiddenOut = 0;
    var meter = graph.isMeterNode(node);
    if (!meter && graph.isConnectedOnly(node)) {
        ins = ins.filter(function (p) {
            return !!graph.connectedPorts[p.id];
        });
        outs = outs.filter(function (p) {
            return !!graph.connectedPorts[p.id];
        });
    } else if (node.type === "Plugin" && !meter) {
        hiddenIn = ins.length - graph.visiblePortCount(ins);
        hiddenOut = outs.length - graph.visiblePortCount(outs);
        if (hiddenIn < graph.collapseMinHidden)
            hiddenIn = 0;
        if (hiddenOut < graph.collapseMinHidden)
            hiddenOut = 0;
    }
    var expandable = hiddenIn + hiddenOut > 0;
    var expanded = expandable && !!(node.layoutKey && graph.expandedNodes[node.layoutKey]);
    var visIn = expandable && !expanded ? ins.slice(0, ins.length - hiddenIn) : ins;
    var visOut = expandable && !expanded ? outs.slice(0, outs.length - hiddenOut) : outs;
    var rows = Math.max(visIn.length, visOut.length, 1);
    var h = graph.theme.nodeHeader + graph.theme.nodePortsTop + graph.theme.nodePortRow * (rows + (expandable ? 1 : 0)) + graph.theme.nodePortsBottom + 2;
    if ((node.type === "Plugin" && !meter) || node.type === "Subgraph")
        h += graph.theme.nodeFooter;
    if (node.type === "Plugin" && !meter)
        h += graph.theme.nodePresetRow;
    h += graph.theme.nodeVolumeRow * (graph.volumeKinds(node).length + (graph.hasProfileRow(node) ? 1 : 0));
    return {
        inputs: visIn,
        outputs: visOut,
        rows: rows,
        expandable: expandable,
        expanded: expanded,
        hiddenIn: hiddenIn,
        hiddenOut: hiddenOut,
        height: h
    };
}

function nodeLayout(graph, node) {
    return graph.nodeLayouts[node.id] || graph.computeNodeLayout(node, graph.getSortedPorts(node.id));
}

function calculateNodeHeight(graph, node) {
    var cached = graph.nodeHeights[node.id];
    if (cached !== undefined)
        return cached;
    return graph.nodeLayout(node).height;
}

function textWidth(graph, ctx, font, text) {
    var key = font + "\u0001" + text;
    var cached = graph.textWidthCache[key];
    if (cached !== undefined)
        return cached;
    if (graph.textWidthCacheSize > 4000) {
        graph.textWidthCache = {};
        graph.textWidthCacheSize = 0;
    }
    ctx.font = font;
    var w = ctx.measureText(text).width;
    graph.textWidthCache[key] = w;
    graph.textWidthCacheSize++;
    return w;
}

function headerNeed(graph, ctx, node) {
    var t = graph.theme;
    var isMeter = graph.isMeterNode(node);
    var tagFont = graph.fontSpec(500, t.sizeNodeTag, true);
    var tag = function (text) {
        return textWidth(graph, ctx, tagFont, text) + 8 + 6;
    };
    var need = 10 + t.nodeChip + 8 + 2;
    need += textWidth(graph, ctx, graph.fontSpec(600, t.sizeNodeTitle, false), graph.nodeTitle(node));
    need += 8 + 18 + 4;
    if (node.layoutKey && !isMeter)
        need += 16;
    if (node.type === "Plugin" && node.pluginFormat && !isMeter)
        need += tag(node.pluginFormat);
    if (node.type === "Subgraph") {
        var present = (node.memberCount || 0) - (node.missing || 0);
        need += tag(node.missing > 0 ? present + "/" + node.memberCount : "" + (node.memberCount || 0));
        if (node.asSink || node.asSource)
            need += tag("DEV");
        if (node.off === true || node.subgraphOff === true)
            need += tag("OFF");
    }
    if (graph.defaultNodeKey !== "" && node.layoutKey === graph.defaultNodeKey)
        need += textWidth(graph, ctx, tagFont, "default") + 17 + 6;
    return need;
}

function portsNeed(graph, ctx, node) {
    if (graph.isMeterNode(node))
        return 0;
    var lay = graph.nodeLayout(node);
    var font = graph.fontSpec(400, graph.theme.sizeMono, true);
    var widest = function (ports) {
        var w = 0;
        for (var i = 0; i < ports.length; i++)
            w = Math.max(w, textWidth(graph, ctx, font, ports[i].name || ""));
        return w;
    };
    var inW = widest(lay.inputs);
    var outW = widest(lay.outputs);
    var pad = 2 * graph.theme.nodePadX + 2;
    if (lay.inputs.length > 0 && lay.outputs.length > 0)
        return pad + 8 + 2 * Math.max(inW, outW);
    return pad + Math.max(inW, outW);
}

function fittedNodeWidth(graph, ctx, node, base) {
    var max = Math.max(base, graph.nodeMaxWidth);
    if (!ctx || max <= base)
        return base;
    var need = Math.max(headerNeed(graph, ctx, node), portsNeed(graph, ctx, node));
    return Math.min(max, Math.max(base, Math.ceil(need)));
}

function calculateNodeWidths(graph) {
    var canvas = graph.elements.canvas;
    var ctx = canvas && canvas.available ? canvas.getContext("2d") : null;
    if (ctx)
        ctx.save();
    var newWidths = {};
    for (var ni = 0; ni < graph.nodes.length; ni++) {
        var node = graph.nodes[ni];
        var base = node.type === "Plugin" || node.type === "Subgraph" ? graph.theme.nodeWidthPlugin : graph.theme.nodeWidth;
        newWidths[node.id] = fittedNodeWidth(graph, ctx, node, base);
    }
    if (ctx)
        ctx.restore();
    graph.nodeWidths = newWidths;
}

function getNodeWidth(graph, nodeId) {
    return graph.nodeWidths[nodeId] || graph.minNodeWidth;
}

function toggleExpanded(graph, node) {
    if (!node.layoutKey)
        return;
    if (graph.expandedNodes[node.layoutKey])
        delete graph.expandedNodes[node.layoutKey];
    else
        graph.expandedNodes[node.layoutKey] = true;
    graph.expandedNodes = graph.expandedNodes;
    var lay = graph.computeNodeLayout(node, graph.getSortedPorts(node.id));
    graph.nodeLayouts[node.id] = lay;
    graph.nodeHeights[node.id] = lay.height;
    graph.elements.canvas.requestPaint();
}

function nodeMatchesSearch(graph, node) {
    if (graph.searchText.length === 0)
        return true;
    var q = graph.searchText.toLowerCase();
    if ((node.name || "").toLowerCase().indexOf(q) >= 0)
        return true;
    if ((node.mediaName || "").toLowerCase().indexOf(q) >= 0)
        return true;
    var ports = graph.portsByNode[node.id] || [];
    for (var i = 0; i < ports.length; i++) {
        if ((ports[i].name || "").toLowerCase().indexOf(q) >= 0)
            return true;
    }
    return false;
}

function portMatchesSearch(graph, port) {
    return graph.searchText.length > 0 && (port.name || "").toLowerCase().indexOf(graph.searchText.toLowerCase()) >= 0;
}

function connectFromNodeId(graph) {
    if (graph.dragSourcePortId !== graph.connectFromPortId) {
        graph.dragSourceNodeId = graph.getPortNodeId(graph.connectFromPortId);
        graph.dragSourcePortId = graph.connectFromPortId;
    }
    return graph.dragSourceNodeId;
}

function portById(graph, portId) {
    for (var nid in graph.portsByNode) {
        var ports = graph.portsByNode[nid];
        for (var i = 0; i < ports.length; i++) {
            if (ports[i].id === portId)
                return ports[i];
        }
    }
    return null;
}

function mediaCompatible(a, b) {
    return !a || a === "Unknown" || !b || b === "Unknown" || a === b;
}

function connectAllSources(graph, fromPortId, fromDir) {
    var nodeId = graph.getPortNodeId(fromPortId);
    if (nodeId < 0)
        return [];
    var sorted = graph.getSortedPorts(nodeId);
    var mt = graph.portMediaTypes[fromPortId];
    return (fromDir === "Output" ? sorted.outputs : sorted.inputs).filter(function (p) {
        return mediaCompatible(mt, p.mediaType);
    });
}

function connectAllPlan(graph, fromPortId, fromDir, dropPortId) {
    var drop = portById(graph, dropPortId);
    if (!drop)
        return [];
    var dropNode = graph.getPortNodeId(dropPortId);
    if (!graph.isValidDropTarget(drop, dropNode))
        return [];
    var mt = graph.portMediaTypes[fromPortId];
    var sorted = graph.getSortedPorts(dropNode);
    var targets = (fromDir === "Output" ? sorted.inputs : sorted.outputs).filter(function (p) {
        return mediaCompatible(mt, p.mediaType);
    });
    var start = -1;
    for (var i = 0; i < targets.length; i++) {
        if (targets[i].id === dropPortId) {
            start = i;
            break;
        }
    }
    if (start < 0)
        return [];
    var sources = connectAllSources(graph, fromPortId, fromDir);
    var pairs = [];
    for (var k = 0; k < sources.length && start + k < targets.length; k++) {
        var from = sources[k].id;
        var to = targets[start + k].id;
        pairs.push({
            from: from,
            to: to,
            blocked: graph.blockedReasonFor(from, fromDir, to) !== ""
        });
    }
    return pairs;
}

function refreshConnectAll(graph) {
    var active = graph.connectFromPortId >= 0 && !graph.connectBlocking && graph.shiftHeld && graph.connectAllCount > 1;
    graph.connectAllPairs = active && graph.connectHoverPortId >= 0 ? connectAllPlan(graph, graph.connectFromPortId, graph.connectFromDir, graph.connectHoverPortId) : [];
}

function connectAllText(graph) {
    var n = graph.connectAllCount;
    if (!graph.shiftHeld)
        return "Hold Shift to connect all " + n + " ports";
    var pairs = graph.connectAllPairs;
    if (pairs.length === 0)
        return "Drop on the first port to connect all " + n;
    var blocked = 0;
    for (var i = 0; i < pairs.length; i++) {
        if (pairs[i].blocked)
            blocked++;
    }
    var text = pairs.length === n ? "Connect all " + n + " ports" : "Connect " + pairs.length + " of " + n + " ports";
    if (blocked > 0)
        text += " (" + blocked + " blocked by rules)";
    return text;
}

function isValidDropTarget(graph, port, nodeId) {
    if (graph.connectFromPortId < 0 || port.id === graph.connectFromPortId)
        return false;
    if (port.direction === graph.connectFromDir)
        return false;
    if (graph.connectFromNodeId() === nodeId)
        return false;
    var fromMt = graph.portMediaTypes[graph.connectFromPortId];
    return !fromMt || fromMt === "Unknown" || !port.mediaType || port.mediaType === fromMt;
}
