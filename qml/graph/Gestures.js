function openLinkMenu(graph, menuLinkId) {
    var menuLink = graph.findLinkData(menuLinkId);
    if (graph.selectedLinks[menuLinkId]) {
        var ids = [];
        for (var sk in graph.selectedLinks) {
            var sid = parseInt(sk);
            if (graph.linkMatchesSig(graph.findLinkData(sid), graph.selectedLinks[sk]))
                ids.push(sid);
        }
        graph.contextLinkIds = ids;
    } else {
        var one = {};
        if (menuLink)
            one[menuLinkId] = graph.linkSig(menuLink);
        graph.selectedLinks = one;
        graph.selectedNodes = {};
        graph.selectedBlocks = {};
        graph.contextLinkIds = [menuLinkId];
        graph.elements.canvas.requestPaint();
    }
    graph.elements.linkContextMenu.popup();
}

function openBlockMenu(graph, mouse) {
    graph.contextBlock = graph.findBlockAt(mouse.x, mouse.y);
    graph.elements.canvas.requestPaint();
    graph.elements.blockContextMenu.popup();
}

function openNodeMenu(graph, nodeId) {
    graph.contextNodeId = nodeId;
    graph.contextNode = graph.findNodeData(nodeId);
    graph.contextPortId = -1;
    graph.elements.nodeContextMenu.popup();
}

function openCanvasMenu(graph, mouse) {
    graph.contextNodeId = -1;
    graph.contextNode = null;
    var cPos = graph.toCanvas(mouse.x, mouse.y);
    graph.contextCanvasPos = {
        x: cPos.x,
        y: cPos.y
    };
    graph.elements.canvasContextMenu.popup();
}

function pressNodeButton(graph, btnHit, mouse) {
    if (btnHit.button === "profile") {
        graph.openNodeProfileMenu(graph.findNodeData(btnHit.nodeId));
        return;
    } else if (btnHit.button === "mute" || btnHit.button === "hwmute") {
        graph.toggleMute(graph.findNodeData(btnHit.nodeId), btnHit.kind);
        return;
    } else if (btnHit.button === "volume" || btnHit.button === "hwvolume") {
        var vn = graph.findNodeData(btnHit.nodeId);
        graph.volumeDragNodeId = btnHit.nodeId;
        graph.volumeDragKind = btnHit.kind;
        graph.setVolume(btnHit.nodeId, graph.volumeAt(vn, mouse.x, btnHit.kind), false, btnHit.kind);
        return;
    } else if (btnHit.button === "toggle") {
        var tn = graph.findNodeData(btnHit.nodeId);
        if (tn)
            graph.toggleExpanded(tn);
    } else if (btnHit.button === "pin") {
        graph.togglePinned(graph.findNodeData(btnHit.nodeId));
    } else if (btnHit.button === "ports") {
        var fn = graph.findNodeData(btnHit.nodeId);
        graph.setNodeStyle(fn, "connectedOnly", !graph.isConnectedOnly(fn));
    } else if (btnHit.button === "onoff") {
        var newEnabled = !btnHit.enabled;
        graph.localEnabledState[btnHit.nodeId] = newEnabled;
        graph.localEnabledState = graph.localEnabledState;
        graph.controller.set_plugin_enabled(btnHit.nodeId, newEnabled);
        graph.elements.canvas.requestPaint();
    } else if (btnHit.button === "bypass") {
        var newBypassed = !btnHit.bypassed;
        graph.localBypassState[btnHit.nodeId] = newBypassed;
        graph.localBypassState = graph.localBypassState;
        graph.controller.set_plugin_bypass(btnHit.nodeId, newBypassed);
        graph.elements.canvas.requestPaint();
    } else if (btnHit.button === "ui" && btnHit.hasUi) {
        graph.controller.open_plugin_ui(btnHit.nodeId);
    } else if (btnHit.button === "params") {
        graph.openPluginParams(btnHit.nodeId);
    } else if (btnHit.button === "preset") {
        graph.openPresetMenu(btnHit.nodeId);
    } else if (btnHit.button === "presetsave") {
        graph.openPresetSave(btnHit.nodeId);
    } else if (btnHit.button === "open") {
        graph.enterSubgraph(btnHit.subgraphId);
    } else if (btnHit.button === "sgbypass") {
        graph.controller.set_subgraph_bypass(btnHit.subgraphId, !btnHit.bypassed);
        graph.elements.canvas.requestPaint();
    }
}

function dragVolume(graph, mouse) {
    var dragged = graph.findNodeData(graph.volumeDragNodeId);
    if (dragged)
        graph.setVolume(dragged.id, graph.volumeAt(dragged, mouse.x, graph.volumeDragKind), false, graph.volumeDragKind);
}

function finishVolumeDrag(graph, mouse) {
    var released = graph.findNodeData(graph.volumeDragNodeId);
    var releasedKind = graph.volumeDragKind;
    graph.volumeDragNodeId = -1;
    graph.elements.volumeTimer.stop();
    graph.volumePending = null;
    if (released)
        graph.setVolume(released.id, graph.volumeAt(released, mouse.x, releasedKind), true, releasedKind);
}

function startBlockDrag(graph, blockPort, mouse) {
    graph.connectFromPortId = blockPort;
    graph.connectFromDir = graph.getPortDirection(blockPort);
    graph.connectBlocking = true;
    graph.connectPressX = mouse.x;
    graph.connectPressY = mouse.y;
    graph.connectMouseX = mouse.x;
    graph.connectMouseY = mouse.y;
}

function startConnectDrag(graph, portId, mouse) {
    graph.connectFromPortId = portId;
    graph.connectFromDir = graph.getPortDirection(portId);
    graph.connectMouseX = mouse.x;
    graph.connectMouseY = mouse.y;
    graph.connectAllCount = graph.connectAllSources(portId, graph.connectFromDir).length;
    graph.connectAllPairs = [];
}

function dragConnection(graph, mouse) {
    if (graph.spaceHeld) {
        graph.panX += mouse.x - graph.elements.mouseArea.lastX;
        graph.panY += mouse.y - graph.elements.mouseArea.lastY;
        graph.clampPan();
        if (!graph.spacePanning) {
            graph.spacePanning = true;
            graph.updateCursor();
        }
    }
    graph.elements.mouseArea.lastX = mouse.x;
    graph.elements.mouseArea.lastY = mouse.y;
    graph.connectMouseX = mouse.x;
    graph.connectMouseY = mouse.y;
    if (!graph.connectBlocking) {
        var hoverPort = graph.findPortAt(mouse.x, mouse.y);
        if (hoverPort !== graph.connectHoverPortId) {
            graph.connectHoverPortId = hoverPort;
            graph.connectTargetBlocked = hoverPort >= 0 && graph.getPortDirection(hoverPort) !== graph.connectFromDir && graph.blockedReasonFor(graph.connectFromPortId, graph.connectFromDir, hoverPort) !== "";
            graph.refreshConnectAll();
        }
    }
    graph.elements.canvas.requestPaint();
}

function finishBlockDrag(graph, mouse) {
    var moved = Math.abs(mouse.x - graph.connectPressX) > 4 || Math.abs(mouse.y - graph.connectPressY) > 4;
    var blockFrom = graph.connectFromPortId;
    var blockDir = graph.connectFromDir;
    graph.connectFromPortId = -1;
    graph.connectFromDir = "";
    graph.connectBlocking = false;
    graph.elements.canvas.requestPaint();
    if (!moved) {
        graph.openPortMenu(blockFrom);
        return;
    }
    var blockTo = graph.findPortAt(mouse.x, mouse.y);
    if (blockTo >= 0 && blockTo !== blockFrom && graph.getPortDirection(blockTo) !== blockDir && graph.getPortNodeId(blockTo) !== graph.getPortNodeId(blockFrom)) {
        if (blockDir === "Output")
            graph.controller.block_ports(blockFrom, blockTo);
        else
            graph.controller.block_ports(blockTo, blockFrom);
    }
}

function finishConnectAll(graph, mouse) {
    var allTarget = graph.findPortAt(mouse.x, mouse.y);
    graph.connectHoverPortId = allTarget;
    graph.shiftHeld = true;
    graph.refreshConnectAll();
    graph.connectAll(graph.connectAllPairs, graph.connectFromDir);
    graph.connectFromPortId = -1;
    graph.connectFromDir = "";
    graph.connectHoverPortId = -1;
    graph.connectTargetBlocked = false;
    graph.connectAllCount = 0;
    graph.connectAllPairs = [];
    graph.elements.canvas.requestPaint();
}

function finishConnect(graph, mouse) {
    var targetId = graph.findPortAt(mouse.x, mouse.y);
    if (targetId >= 0 && targetId !== graph.connectFromPortId) {
        var targetDir = graph.getPortDirection(targetId);
        var fromPort = graph.snapTargetPort(graph.connectFromPortId);
        var toPort = graph.snapTargetPort(targetId);
        var fromNodeId = graph.getPortNodeId(fromPort);
        var toNodeId = graph.getPortNodeId(toPort);
        if (targetDir !== graph.connectFromDir && fromNodeId !== toNodeId && fromPort !== toPort) {
            var why = graph.blockedReasonFor(fromPort, graph.connectFromDir, toPort);
            var outP = graph.connectFromDir === "Output" ? fromPort : toPort;
            var inP = graph.connectFromDir === "Output" ? toPort : fromPort;
            var origOut = graph.connectFromDir === "Output" ? graph.connectFromPortId : targetId;
            var origIn = graph.connectFromDir === "Output" ? targetId : graph.connectFromPortId;
            var skipping = (outP !== origOut || inP !== origIn) ? graph.findLinkByPorts(origOut, origIn) : null;
            if (why !== "") {
                graph.showToast("Blocked by rule " + why + ". Remove the block to connect.");
            } else if (skipping) {
                graph.connectReplacing(outP, inP, skipping);
            } else {
                graph.connectPorts(outP, inP);
            }
        }
    }
    graph.connectFromPortId = -1;
    graph.connectFromDir = "";
    graph.connectHoverPortId = -1;
    graph.connectTargetBlocked = false;
    graph.connectAllCount = 0;
    graph.connectAllPairs = [];
    graph.elements.canvas.requestPaint();
}

function pressNode(graph, nodeIdDrag, mouse) {
    var ctrlHeld = (mouse.modifiers & Qt.ControlModifier);
    var nodeIsSelected = !!graph.selectedNodes[nodeIdDrag];

    if (ctrlHeld) {
        toggleNodeSelected(graph, nodeIdDrag, nodeIsSelected);
        return;
    }

    if (nodeIsSelected && graph.selectedNodeIds().length > 1) {
        startGroupDrag(graph, mouse);
    } else {
        startNodeDrag(graph, nodeIdDrag, mouse);
    }
    graph.elements.canvas.requestPaint();
}

function toggleNodeSelected(graph, nodeIdDrag, nodeIsSelected) {
    var newSel = Object.assign({}, graph.selectedNodes);
    if (nodeIsSelected) {
        delete newSel[nodeIdDrag];
    } else {
        newSel[nodeIdDrag] = graph.nodeSig(graph.findNodeData(nodeIdDrag));
    }
    graph.selectedNodes = newSel;
    graph.selectedLinks = {};
    graph.selectedBlocks = {};
    graph.elements.canvas.requestPaint();
}

function startGroupDrag(graph, mouse) {
    graph.groupDragging = true;
    for (var agid in graph.selectedNodes) {
        if (graph.selectedNodes[agid])
            graph.markHandPlaced(agid);
    }
    var cg = graph.toCanvas(mouse.x, mouse.y);
    graph.groupDragStartX = cg.x;
    graph.groupDragStartY = cg.y;
    var starts = {};
    for (var gsid in graph.selectedNodes) {
        if (graph.selectedNodes[gsid] && graph.nodePositions[gsid])
            starts[gsid] = {
                x: graph.nodePositions[gsid].x,
                y: graph.nodePositions[gsid].y
            };
    }
    graph.groupDragStart = starts;
}

function startNodeDrag(graph, nodeIdDrag, mouse) {
    var only = {};
    only[nodeIdDrag] = graph.nodeSig(graph.findNodeData(nodeIdDrag));
    graph.selectedNodes = only;
    graph.selectedLinks = {};
    graph.selectedBlocks = {};
    graph.dragNodeId = nodeIdDrag;
    graph.markHandPlaced(nodeIdDrag);
    var c = graph.toCanvas(mouse.x, mouse.y);
    var pos = graph.nodePositions[nodeIdDrag];
    graph.dragOffsetX = c.x - pos.x;
    graph.dragOffsetY = c.y - pos.y;
    graph.dragStartPos = {
        x: pos.x,
        y: pos.y
    };
}

function movePlacingNode(graph, mouse) {
    var pc = graph.toCanvas(mouse.x, mouse.y);
    var pn = graph.findNodeData(graph.placingNodeId);
    var pw = (graph.getNodeWidth(graph.placingNodeId) || graph.minNodeWidth);
    var ph = pn ? graph.calculateNodeHeight(pn) : 80;
    graph.nodePositions[graph.placingNodeId] = {
        x: pc.x - pw / 2,
        y: pc.y - ph / 2
    };
    graph.elements.canvas.requestPaint();
}

function dragGroup(graph, mouse) {
    var cg = graph.toCanvas(mouse.x, mouse.y);
    var deltaX = cg.x - graph.groupDragStartX;
    var deltaY = cg.y - graph.groupDragStartY;
    var refId = -1;
    for (var rid in graph.groupDragStart) {
        refId = parseInt(rid);
        break;
    }
    var adjX = 0;
    var adjY = 0;
    graph.activeSnapLines = [];
    if (refId >= 0) {
        var rawGX = graph.groupDragStart[refId].x + deltaX;
        var rawGY = graph.groupDragStart[refId].y + deltaY;
        if (graph.snapToGrid) {
            var gp = graph.gridPos({
                x: rawGX,
                y: rawGY
            });
            adjX = gp.x - rawGX;
            adjY = gp.y - rawGY;
        } else if (mouse.modifiers & Qt.ShiftModifier) {
            var gsnap = graph.computeSnap(refId, rawGX, rawGY, graph.selectedNodes);
            adjX = gsnap.x - rawGX;
            adjY = gsnap.y - rawGY;
            graph.activeSnapLines = gsnap.lines;
        }
    }
    for (var nid in graph.groupDragStart) {
        graph.nodePositions[nid] = {
            x: graph.groupDragStart[nid].x + deltaX + adjX,
            y: graph.groupDragStart[nid].y + deltaY + adjY
        };
    }
    graph.elements.canvas.requestPaint();
}

function dragNode(graph, mouse) {
    var c = graph.toCanvas(mouse.x, mouse.y);
    var rawX = c.x - graph.dragOffsetX;
    var rawY = c.y - graph.dragOffsetY;
    if (graph.snapToGrid) {
        graph.nodePositions[graph.dragNodeId] = graph.gridPos({
            x: rawX,
            y: rawY
        });
        graph.activeSnapLines = [];
    } else if (mouse.modifiers & Qt.ShiftModifier) {
        var snap = graph.computeSnap(graph.dragNodeId, rawX, rawY, null);
        graph.nodePositions[graph.dragNodeId] = {
            x: snap.x,
            y: snap.y
        };
        graph.activeSnapLines = snap.lines;
    } else {
        graph.nodePositions[graph.dragNodeId] = {
            x: rawX,
            y: rawY
        };
        graph.activeSnapLines = [];
    }
    graph.updateInsertPreview(graph.dragNodeId);
    var draggedMeter = graph.findNodeData(graph.dragNodeId);
    graph.snapPreview = graph.isMeterNode(draggedMeter) ? graph.meterSnapCandidate(draggedMeter, mouse.x, mouse.y) : null;
    if (graph.snapPreview)
        graph.insertPreview = null;
    graph.elements.canvas.requestPaint();
}

function finishGroupDrag(graph) {
    graph.groupDragging = false;
    for (var gid in graph.selectedNodes) {
        if (graph.selectedNodes[gid]) {
            var gNode = graph.findNodeData(parseInt(gid));
            if (gNode) {
                graph.resolveNodeOverlap(gNode, graph.selectedNodes);
            }
        }
    }
    graph.recordMove("move", graph.groupDragStart);
    graph.persistLayout();
    graph.elements.canvas.requestPaint();
}

function dropMeterOnSnap(graph) {
    var sp = graph.snapPreview;
    graph.snapPreview = null;
    graph.insertPreview = null;
    if (graph.dragStartPos)
        graph.nodePositions[graph.dragNodeId] = {
            x: graph.dragStartPos.x,
            y: graph.dragStartPos.y
        };
    graph.snapMeter(graph.findNodeData(graph.dragNodeId), sp.side);
    graph.persistLayout();
    graph.elements.canvas.requestPaint();
}

function dropNode(graph) {
    var rewire = null;
    var linkUnder = graph.findLinkUnderNode(graph.dragNodeId);
    if (linkUnder >= 0) {
        var draggedNode = graph.findNodeData(graph.dragNodeId);
        if (draggedNode && draggedNode.type === "Plugin") {
            rewire = graph.insertRewireEntry(linkUnder, graph.dragNodeId);
            graph.controller.insert_node_on_link(linkUnder, graph.dragNodeId);
        }
    }
    graph.insertPreview = null;
    var droppedNode = graph.findNodeData(graph.dragNodeId);
    if (droppedNode) {
        graph.resolveNodeOverlap(droppedNode);
    }
    var moved = null;
    if (graph.dragStartPos) {
        var movedFrom = {};
        movedFrom[graph.dragNodeId] = graph.dragStartPos;
        moved = graph.moveEntry("move", movedFrom);
    }
    if (rewire && moved)
        graph.pushUndo({
            kind: "group",
            label: "insert node",
            parts: [moved, rewire]
        });
    else if (rewire)
        graph.pushUndo(rewire);
    else if (moved)
        graph.pushUndo(moved);
    graph.persistLayout();
    graph.elements.canvas.requestPaint();
}

function pressBlock(graph, cb, ctrlHeldWire) {
    var cbKey = graph.blockKey(cb);
    var cbSig = {
        ruleId: cb.ruleId,
        source: cb.source,
        target: cb.target
    };
    if (ctrlHeldWire) {
        var newSelBlocks = Object.assign({}, graph.selectedBlocks);
        if (newSelBlocks[cbKey])
            delete newSelBlocks[cbKey];
        else
            newSelBlocks[cbKey] = cbSig;
        graph.selectedBlocks = newSelBlocks;
        graph.selectedNodes = {};
    } else {
        var freshBlocks = {};
        freshBlocks[cbKey] = cbSig;
        graph.selectedBlocks = freshBlocks;
        graph.selectedLinks = {};
        graph.selectedNodes = {};
    }
    graph.elements.canvas.requestPaint();
}

function pressLink(graph, clickedLinkId, ctrlHeldWire) {
    var clickedLink = graph.findLinkData(clickedLinkId);
    if (ctrlHeldWire) {
        var newSelLinks = Object.assign({}, graph.selectedLinks);
        if (newSelLinks[clickedLinkId]) {
            delete newSelLinks[clickedLinkId];
        } else if (clickedLink) {
            newSelLinks[clickedLinkId] = graph.linkSig(clickedLink);
        }
        graph.selectedLinks = newSelLinks;
    } else {
        var freshSel = {};
        if (clickedLink)
            freshSel[clickedLinkId] = graph.linkSig(clickedLink);
        graph.selectedLinks = freshSel;
        graph.selectedNodes = {};
        graph.selectedBlocks = {};
    }
    graph.elements.canvas.requestPaint();
}

function pressEmptyCanvas(graph, mouse) {
    var boxShift = !!(mouse.modifiers & Qt.ShiftModifier);
    var dragSelects = graph.dragAction === "select";
    if (dragSelects === boxShift) {
        graph.grabPanning = true;
        graph.grabMoved = false;
        graph.updateCursor();
        return;
    }
    graph.selectAdditive = (boxShift && !dragSelects) || !!(mouse.modifiers & Qt.ControlModifier);
    if (graph.selectAdditive) {
        graph.selectBaseNodes = Object.assign({}, graph.selectedNodes);
        graph.selectBaseLinks = Object.assign({}, graph.selectedLinks);
    } else {
        graph.clearSelection();
    }
    graph.selectDragging = true;
    graph.selectStartX = mouse.x;
    graph.selectStartY = mouse.y;
    graph.selectEndX = mouse.x;
    graph.selectEndY = mouse.y;
}

function panWithSpace(graph, mouse) {
    if (graph.spacePanning) {
        graph.panX += mouse.x - graph.elements.mouseArea.lastX;
        graph.panY += mouse.y - graph.elements.mouseArea.lastY;
        graph.clampPan();
        graph.elements.canvas.requestPaint();
    } else {
        graph.spacePanning = true;
        graph.updateCursor();
    }
    graph.elements.mouseArea.lastX = mouse.x;
    graph.elements.mouseArea.lastY = mouse.y;
}

function panWithGrab(graph, mouse) {
    if (graph.grabPanning && !graph.grabMoved && (Math.abs(mouse.x - graph.elements.mouseArea.pressX) > 4 || Math.abs(mouse.y - graph.elements.mouseArea.pressY) > 4))
        graph.grabMoved = true;
    graph.panX += mouse.x - graph.elements.mouseArea.lastX;
    graph.panY += mouse.y - graph.elements.mouseArea.lastY;
    graph.clampPan();
    graph.elements.mouseArea.lastX = mouse.x;
    graph.elements.mouseArea.lastY = mouse.y;
    graph.elements.canvas.requestPaint();
}

function dragRubberBand(graph, mouse) {
    graph.selectEndX = mouse.x;
    graph.selectEndY = mouse.y;
    graph.elements.canvas.requestPaint();
}

function finishRubberBand(graph) {
    graph.selectDragging = false;
    var dx = Math.abs(graph.selectEndX - graph.selectStartX);
    var dy = Math.abs(graph.selectEndY - graph.selectStartY);
    if (dx > 5 || dy > 5) {
        var boxLinks = graph.findLinksInRect(graph.selectStartX, graph.selectStartY, graph.selectEndX, graph.selectEndY);
        var boxNodes = graph.findNodesInRect(graph.selectStartX, graph.selectStartY, graph.selectEndX, graph.selectEndY);
        if (graph.selectAdditive) {
            boxLinks = Object.assign({}, graph.selectBaseLinks, boxLinks);
            boxNodes = Object.assign({}, graph.selectBaseNodes, boxNodes);
        }
        graph.selectedLinks = boxLinks;
        graph.selectedNodes = boxNodes;
    }
    graph.selectAdditive = false;
    graph.elements.canvas.requestPaint();
}
